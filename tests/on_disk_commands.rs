// tests/on_disk_commands.rs
//
// Every command that takes a key, with the values of its keys on disk and with
// them in memory: the same reply, the same dataset after it, and the same on a
// replica. A command that meets a value on disk has it read back and runs
// again (`store::promote`), which holds only if it had changed nothing by then;
// this is the test of that.
//
// `DEBUG TIER DEMOTE` puts values on disk (debug builds only), in a store that
// keeps its records in memory and panics if one is released twice or never
// written.
#![cfg(debug_assertions)]
#![allow(clippy::disallowed_methods)]

mod common;

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, PartialOrd)]
enum Reply {
    Nil,
    Int(i64),
    Text(String),
    Error(String),
    List(Vec<Reply>),
}

struct Server {
    child: Child,
    conn: BufReader<TcpStream>,
    port: u16,
    _dir: tempfile::TempDir,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Server {
    fn start(more: &[&str]) -> Server {
        let dir = tempfile::tempdir().unwrap();
        let (child, port) = common::start_verified(|port| {
            Command::new(env!("CARGO_BIN_EXE_kividb"))
                .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
                .args(["--enable-debug-command", "yes", "--save", ""])
                .args(["--notify-keyspace-events", "EAmnoc"])
                .args(more)
                .current_dir(dir.path())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        });
        let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        Server {
            child,
            conn: BufReader::new(stream),
            port,
            _dir: dir,
        }
    }

    fn cmd(&mut self, args: &[&str]) -> Reply {
        let mut out = format!("*{}\r\n", args.len());
        for arg in args {
            out += &format!("${}\r\n{arg}\r\n", arg.len());
        }
        self.conn.get_mut().write_all(out.as_bytes()).unwrap();
        self.read(args)
    }

    fn read(&mut self, args: &[&str]) -> Reply {
        let mut line = String::new();
        self.conn
            .read_line(&mut line)
            .unwrap_or_else(|e| panic!("{args:?}: {e}"));
        assert!(!line.is_empty(), "{args:?}: the connection was closed");
        let (kind, rest) = line.trim_end().split_at(1);
        let number = || rest.parse::<i64>().unwrap();
        match kind {
            "+" => Reply::Text(rest.into()),
            "-" => Reply::Error(rest.into()),
            ":" => Reply::Int(number()),
            "$" if number() < 0 => Reply::Nil,
            "$" => {
                let mut bytes = vec![0; number() as usize + 2];
                self.conn.read_exact(&mut bytes).unwrap();
                bytes.truncate(bytes.len() - 2);
                Reply::Text(bytes.iter().map(|&b| b as char).collect())
            }
            "*" if number() < 0 => Reply::Nil,
            "*" => Reply::List((0..number()).map(|_| self.read(args)).collect()),
            other => panic!("{args:?}: a reply of type {other}"),
        }
    }

    fn line(&mut self, line: &str) -> Reply {
        self.cmd(&line.split_whitespace().collect::<Vec<_>>())
    }

    fn int(&mut self, line: &str) -> i64 {
        match self.line(line) {
            Reply::Int(n) => n,
            other => panic!("{line}: {other:?}"),
        }
    }

    fn keys(&mut self) -> Vec<String> {
        let Reply::List(keys) = self.line("KEYS *") else {
            panic!("KEYS")
        };
        let mut keys: Vec<String> = keys
            .into_iter()
            .map(|key| match key {
                Reply::Text(key) => key,
                other => panic!("a key: {other:?}"),
            })
            .collect();
        keys.sort();
        keys
    }

    /// Another connection to the same server.
    fn connect(port: u16) -> BufReader<TcpStream> {
        let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        BufReader::new(stream)
    }

    /// The events its commands announced, on `listening`, since the last call.
    fn events(&mut self, listening: &mut BufReader<TcpStream>) -> Vec<Reply> {
        self.line("PUBLISH __keyevent@0__:end end");
        std::mem::swap(&mut self.conn, listening);
        let mut events = Vec::new();
        loop {
            let Reply::List(message) = self.read(&["an event"]) else {
                panic!("not an event")
            };
            if message[2] == Reply::Text("__keyevent@0__:end".into()) {
                break;
            }
            events.push(Reply::List(message[2..].to_vec()));
        }
        std::mem::swap(&mut self.conn, listening);
        events
    }

    /// A connection that hears every event of the server.
    fn listen(&mut self) -> BufReader<TcpStream> {
        let mut listening = Self::connect(self.port);
        std::mem::swap(&mut self.conn, &mut listening);
        self.line("PSUBSCRIBE __keyevent@*__:*");
        std::mem::swap(&mut self.conn, &mut listening);
        listening
    }

    /// `keyspace_hits`, `keyspace_misses` and `total_error_replies`.
    fn counts(&mut self) -> [i64; 3] {
        let Reply::Text(stats) = self.line("INFO stats") else {
            panic!("INFO")
        };
        let of = |name: &str| {
            let line = stats.lines().find_map(|line| line.strip_prefix(name));
            line.unwrap().trim().parse::<i64>().unwrap()
        };
        [
            of("keyspace_hits:"),
            of("keyspace_misses:"),
            of("total_error_replies:"),
        ]
    }

    /// Each key of databases 0 and 1: its type, time to live and value.
    fn dataset(&mut self) -> Vec<(usize, String, [Reply; 3])> {
        let mut all = Vec::new();
        for db in [1, 0] {
            self.line(&format!("SELECT {db}"));
            for key in self.keys() {
                let of = [
                    self.cmd(&["TYPE", &key]),
                    self.cmd(&["PEXPIRETIME", &key]),
                    self.cmd(&["DEBUG", "DIGEST-VALUE", &key]),
                ];
                all.push((db, key, of));
            }
        }
        all
    }
}

/// `setup ; setup ... | command`. The keys are what the setup makes. A command
/// after `!` is to answer an error, any other is not.
const CASES: &str = "
SET a hello | GET a
SET a hello | SET a other
SET a hello | SET a other GET
SET a hello | SET a other XX KEEPTTL | no
SET a hello | SET a other NX | no
SET a hello | SET a other XX GET
SET a hello | SET a other IFEQ hello
SET a hello | GETSET a other
SET a hello | GETDEL a
SET a hello | GETEX a PXAT 9999999999999
SET a hello | GETRANGE a 1 3
SET a hello | SUBSTR a 1 3
SET a hello | SETRANGE a 2 XX
SET a hello | STRLEN a
SET a hello | APPEND a more
SET a hello | SETNX a other
SET a hello | SETEX a 1000000 other | t
SET a hello | PSETEX a 100000000 other | t
SET a hello | DELEX a
SET a hello | DELEX a IFEQ hello
SET a hello | DIGEST a
SET a hello ; SET b hallo | LCS a b
SET a 5 | INCR a
SET a 5 | DECR a
SET a 5 | INCRBY a 3
SET a 5 | DECRBY a 3
SET a 5 | INCRBYFLOAT a 1.5
SET a 5 | INCREX a
SET a 1 ; SET b 2 | MGET a b c
SET a 1 ; SET b 2 | MSET a 3 b 4 c 5
SET a 1 ; SET b 2 | MSETNX a 3 c 5
SET a 1 ; SET b 2 | MSETNX c 3 d 5
SET a 1 ; SET b 2 | MSETEX 2 a 3 b 4
SET a hello | ! LPUSH a x
SET a hello | ! HGET a x
SET a hello | ! INCR a
SET a hello | SETBIT a 7 1
SET a hello | GETBIT a 7
SET a hello | BITCOUNT a
SET a hello | BITPOS a 1
SET a hello | BITFIELD a SET u8 0 65 GET u8 8
SET a hello | BITFIELD_RO a GET u8 8
SET a hello ; SET b world | BITOP AND c a b
SET a hello ; SET b world | BITOP NOT a b
PFADD a x y z | PFADD a w
PFADD a x y z ; PFADD b w | PFCOUNT a b
PFADD a x y z ; PFADD b w | PFMERGE a b
SET a hello | TYPE a | no
SET a hello EXAT 9999999999 | TTL a | no t
SET a hello EXAT 9999999999 | PTTL a | no t
SET a hello EXAT 9999999999 | EXPIRETIME a | no
SET a hello EXAT 9999999999 | PEXPIRETIME a | no
SET a hello EXAT 9999999999 | PERSIST a | no
SET a hello | EXPIREAT a 9999999999 | no
SET a hello | PEXPIREAT a 9999999999999 | no
SET a hello | EXPIRE a 100000000 | no t
SET a hello | PEXPIRE a 100000000000 | no t
SET a hello | EXPIREAT a 1 | no
SET a hello ; SET b 1 | EXISTS a b c | no
SET a hello ; SET b 1 | TOUCH a b c | no
SET a hello ; SET b 1 | DEL a b c | no
SADD a 1 2 x ; SET b 1 | UNLINK a b c | no
SET a hello | RENAME a b | no
SET a hello EXAT 9999999999 ; SET b other | RENAME a b | no
SET a hello ; SET b other | RENAMENX a b | no
SET a hello | RENAMENX a b | no
SADD a 1 2 x ; HSET b f v | RENAME a b | no
SET a hello | RENAME a a | no
SET a hello EXAT 9999999999 | MOVE a 1 | no
SET a hello | COPY a b
SET a hello ; SET b other | COPY a b
SET a hello ; SET b other | COPY a b REPLACE
SET a hello | COPY a b DB 1
SET a hello ; HSET b f v | SWAPDB 0 1 | no
SET a hello | DUMP a
SET a hello | OBJECT ENCODING a
SET a 12 | OBJECT ENCODING a
SET a hello | OBJECT IDLETIME a | no
SET a hello | BLESS SET a NO-EVICT | no
SET a hello ; BLESS SET a NO-EVICT | BLESS GET a | no
SET a hello | RANDOMKEY | no
SET a hello ; SADD b 1 | SCAN 0 TYPE set COUNT 1000 | no
SET a hello ; SADD b 1 | KEYS * | no
SET a hello | DBSIZE | no
RPUSH a 3 1 2 | SORT a
RPUSH a 3 1 2 ; SET w1 9 ; SET w2 8 ; SET w3 7 | SORT a BY w* GET w* GET #
RPUSH a 3 1 2 ; SET b x | SORT a STORE b
RPUSH a 3 1 2 ; SET w1 9 ; SET w2 8 ; SET w3 7 | SORT a BY w* GET w* STORE a
RPUSH a 3 1 2 ; SET w1 9 ; SET w2 8 ; SET w3 7 ; SET b x | SORT a GET w* STORE b
RPUSH a 3 1 2 | SORT_RO a DESC
RPUSH a 1 2 3 | LPUSH a 0
RPUSH a 1 2 3 | RPUSH a 4 5
RPUSH a 1 2 3 | LPUSHX a 0
RPUSH a 1 2 3 | RPUSHX a 4
RPUSH a 1 2 3 | LPOP a
RPUSH a 1 2 3 | RPOP a 2
RPUSH a 1 2 3 | LPOP a 3
RPUSH a 1 2 3 | LLEN a
RPUSH a 1 2 3 | LRANGE a 0 -1
RPUSH a 1 2 3 | LINDEX a 1
RPUSH a 1 2 3 | LSET a 1 x
RPUSH a 1 2 3 | LINSERT a BEFORE 2 x
RPUSH a 1 2 3 2 | LREM a 0 2
RPUSH a 1 2 3 | LTRIM a 1 1
RPUSH a 1 2 3 | LPOS a 2
RPUSH a 1 2 3 ; RPUSH b 4 | LMOVE a b LEFT RIGHT
RPUSH a 1 2 3 | LMOVE a a LEFT RIGHT
RPUSH a 1 2 3 ; SET b x | ! LMOVE a b LEFT RIGHT
RPUSH a 1 2 3 ; RPUSH b 4 | RPOPLPUSH a b
RPUSH a 1 2 3 ; RPUSH b 4 | LMPOP 2 a b LEFT COUNT 2
RPUSH a 1 2 3 | BLPOP a 1
RPUSH a 1 2 3 | BRPOP a 1
RPUSH a 1 2 3 ; RPUSH b 4 | BLPOP c b a 1
RPUSH a 1 2 3 ; RPUSH b 4 | BLMOVE a b LEFT RIGHT 1
RPUSH a 1 2 3 ; RPUSH b 4 | BRPOPLPUSH a b 1
RPUSH a 1 2 3 ; RPUSH b 4 | BLMPOP 1 2 a b LEFT
HSET a f 1 g 2 | HGET a f
HSET a f 1 g 2 | HSET a f 3 h 4
HSET a f 1 g 2 | HMSET a f 3 h 4
HSET a f 1 g 2 | HSETNX a f 3
HSET a f 1 g 2 | HMGET a f g x
HSET a f 1 g 2 | HGETALL a
HSET a f 1 g 2 | HKEYS a
HSET a f 1 g 2 | HVALS a
HSET a f 1 g 2 | HLEN a
HSET a f 1 g 2 | HEXISTS a f
HSET a f 1 g 2 | HSTRLEN a f
HSET a f 1 g 2 | HDEL a f
HSET a f 1 | HDEL a f
HSET a f 1 g 2 | HINCRBY a f 5
HSET a f 1 g 2 | HINCRBYFLOAT a f 0.5
HSET a f 1 g 2 | HRANDFIELD a 10
HSET a f 1 g 2 | HSCAN a 0 COUNT 100
HSET a f 1 g 2 | HGETDEL a FIELDS 1 f
HSET a f 1 g 2 | HGETEX a PXAT 9999999999999 FIELDS 1 f
HSET a f 1 g 2 | HSETEX a PXAT 9999999999999 FIELDS 1 f 7
HSET a f 1 g 2 | HEXPIREAT a 9999999999 FIELDS 1 f
HSET a f 1 g 2 | HPEXPIREAT a 9999999999999 FIELDS 1 f
HSET a f 1 g 2 | HEXPIRE a 100000000 FIELDS 1 f | t
HSET a f 1 g 2 | HPEXPIRE a 100000000000 FIELDS 1 f | t
HSET a f 1 g 2 ; HPEXPIREAT a 9999999999999 FIELDS 1 f | HPERSIST a FIELDS 1 f
HSET a f 1 g 2 ; HPEXPIREAT a 9999999999999 FIELDS 1 f | HEXPIRETIME a FIELDS 2 f g
HSET a f 1 g 2 ; HPEXPIREAT a 9999999999999 FIELDS 1 f | HPEXPIRETIME a FIELDS 2 f g
HSET a f 1 g 2 ; HPEXPIREAT a 9999999999999 FIELDS 1 f | HTTL a FIELDS 1 g
HSET a f 1 g 2 ; HPEXPIREAT a 9999999999999 FIELDS 1 f | HPTTL a FIELDS 1 g
HSET a f 1 g 2 ; HPEXPIREAT a 9999999999999 FIELDS 1 f | HGETALL a
SADD a 1 2 3 | SADD a 4
SADD a x y z | SREM a x
SADD a x | SREM a x
SADD a x y z | SISMEMBER a x
SADD a x y z | SMISMEMBER a x q
SADD a x y z | SMEMBERS a
SADD a x y z | SCARD a
SADD a x y z | SPOP a 10
SADD a x y z | SRANDMEMBER a 10
SADD a x y z | SSCAN a 0 COUNT 100
SADD a x y z ; SADD b q | SMOVE a b x
SADD a x y z ; SADD b y q | SINTER a b
SADD a x y z ; SADD b y q | SINTERCARD 2 a b
SADD a x y z ; SADD b y q | SUNION a b
SADD a x y z ; SADD b y q | SUNIONCARD 2 a b
SADD a x y z ; SADD b y q | SDIFF a b
SADD a x y z ; SADD b y q | SDIFFCARD 2 a b
SADD a x y z ; SADD b y q ; SET c x | SINTERSTORE c a b
SADD a x y z ; SADD b y q ; SADD c 1 | SUNIONSTORE c a b
SADD a x y z ; SADD b y q | SDIFFSTORE a a b
SADD a x y z | SADDEX a PXAT 9999999999999 MEMBERS 1 w
SADD a x y z | SEXPIREAT a 9999999999 MEMBERS 1 x
SADD a x y z | SPEXPIREAT a 9999999999999 MEMBERS 1 x
SADD a x y z | SEXPIRE a 100000000 MEMBERS 1 x | t
SADD a x y z | SPEXPIRE a 100000000000 MEMBERS 1 x | t
SADD a x y z ; SPEXPIREAT a 9999999999999 MEMBERS 1 x | SPERSIST a MEMBERS 1 x
SADD a x y z ; SPEXPIREAT a 9999999999999 MEMBERS 1 x | SEXPIRETIME a MEMBERS 1 x
SADD a x y z ; SPEXPIREAT a 9999999999999 MEMBERS 1 x | SPEXPIRETIME a MEMBERS 1 x
SADD a x y z ; SPEXPIREAT a 9999999999999 MEMBERS 1 x | STTL a MEMBERS 1 y
SADD a x y z ; SPEXPIREAT a 9999999999999 MEMBERS 1 x | SPTTL a MEMBERS 1 y
ZADD a 1 x 2 y 3 z | ZADD a 5 x 6 w
ZADD a 1 x 2 y 3 z | ZREM a x
ZADD a 1 x 2 y 3 z | ZINCRBY a 5 x
ZADD a 1 x 2 y 3 z | ZSCORE a x
ZADD a 1 x 2 y 3 z | ZMSCORE a x q
ZADD a 1 x 2 y 3 z | ZCARD a
ZADD a 1 x 2 y 3 z | ZCOUNT a 1 2
ZADD a 0 x 0 y 0 z | ZLEXCOUNT a - +
ZADD a 1 x 2 y 3 z | ZRANK a y
ZADD a 1 x 2 y 3 z | ZREVRANK a y
ZADD a 1 x 2 y 3 z | ZRANGE a 0 -1 WITHSCORES
ZADD a 1 x 2 y 3 z | ZREVRANGE a 0 -1
ZADD a 1 x 2 y 3 z | ZRANGEBYSCORE a 1 2
ZADD a 1 x 2 y 3 z | ZREVRANGEBYSCORE a 2 1
ZADD a 0 x 0 y 0 z | ZRANGEBYLEX a - +
ZADD a 0 x 0 y 0 z | ZREVRANGEBYLEX a + -
ZADD a 1 x 2 y 3 z ; SET b q | ZRANGESTORE b a 0 1
ZADD a 1 x 2 y 3 z | ZREMRANGEBYRANK a 0 0
ZADD a 1 x 2 y 3 z | ZREMRANGEBYSCORE a 1 2
ZADD a 0 x 0 y 0 z | ZREMRANGEBYLEX a [x [y
ZADD a 1 x 2 y 3 z | ZPOPMIN a
ZADD a 1 x 2 y 3 z | ZPOPMAX a 2
ZADD a 1 x 2 y 3 z | BZPOPMIN a 1
ZADD a 1 x 2 y 3 z | BZPOPMAX a 1
ZADD a 1 x ; ZADD b 2 y | ZMPOP 2 a b MIN
ZADD a 1 x ; ZADD b 2 y | BZMPOP 1 2 a b MAX
ZADD a 1 x 2 y 3 z | ZRANDMEMBER a 10
ZADD a 1 x 2 y 3 z | ZSCAN a 0 COUNT 100
ZADD a 1 x 2 y ; ZADD b 3 y 4 z | ZINTER 2 a b WITHSCORES
ZADD a 1 x 2 y ; ZADD b 3 y 4 z | ZINTERCARD 2 a b
ZADD a 1 x 2 y ; ZADD b 3 y 4 z | ZUNION 2 a b WITHSCORES
ZADD a 1 x 2 y ; ZADD b 3 y 4 z | ZDIFF 2 a b WITHSCORES
ZADD a 1 x 2 y ; ZADD b 3 y 4 z ; SET c 1 | ZINTERSTORE c 2 a b
ZADD a 1 x 2 y ; ZADD b 3 y 4 z | ZUNIONSTORE a 2 a b
ZADD a 1 x 2 y ; ZADD b 3 y 4 z | ZDIFFSTORE c 2 a b
GEOADD a 13.36 38.11 p 15.08 37.50 c | GEOADD a 14 38 q
GEOADD a 13.36 38.11 p 15.08 37.50 c | GEODIST a p c
GEOADD a 13.36 38.11 p 15.08 37.50 c | GEOHASH a p
GEOADD a 13.36 38.11 p 15.08 37.50 c | GEOPOS a p
GEOADD a 13.36 38.11 p 15.08 37.50 c | GEORADIUS a 15 37 200 km ASC
GEOADD a 13.36 38.11 p 15.08 37.50 c | GEORADIUS_RO a 15 37 200 km ASC
GEOADD a 13.36 38.11 p 15.08 37.50 c | GEORADIUSBYMEMBER a p 200 km ASC
GEOADD a 13.36 38.11 p 15.08 37.50 c | GEORADIUSBYMEMBER_RO a p 200 km ASC
GEOADD a 13.36 38.11 p 15.08 37.50 c | GEOSEARCH a FROMMEMBER p BYRADIUS 200 km ASC
GEOADD a 13.36 38.11 p 15.08 37.50 c | GEOSEARCHSTORE b a FROMMEMBER p BYRADIUS 200 km
XADD a 1-1 f v | XADD a 2-1 f w
XADD a 1-1 f v ; XADD a 2-1 f w | XLEN a
XADD a 1-1 f v ; XADD a 2-1 f w | XRANGE a - +
XADD a 1-1 f v ; XADD a 2-1 f w | XREVRANGE a + -
XADD a 1-1 f v ; XADD a 2-1 f w | XREAD COUNT 5 STREAMS a 0
XADD a 1-1 f v ; XADD a 2-1 f w | XREAD BLOCK 3000 STREAMS a 1-1
XADD a 1-1 f v ; XADD a 2-1 f w | XDEL a 1-1
XADD a 1-1 f v ; XADD a 2-1 f w | XDELEX a IDS 1 1-1
XADD a 1-1 f v ; XADD a 2-1 f w | XTRIM a MAXLEN 1
XADD a 1-1 f v ; XADD a 2-1 f w | XSETID a 5-1
XADD a 1-1 f v ; XADD a 2-1 f w | XGROUP CREATE a g 0
XADD a 1-1 f v ; XGROUP CREATE a g 0 | XGROUP CREATECONSUMER a g c
XADD a 1-1 f v ; XGROUP CREATE a g 0 | XGROUP DESTROY a g
XADD a 1-1 f v ; XGROUP CREATE a g 0 | XREADGROUP GROUP g c COUNT 1 STREAMS a > | t
XADD a 1-1 f v ; XGROUP CREATE a g 0 ; XREADGROUP GROUP g c STREAMS a > | XACK a g 1-1 | t
XADD a 1-1 f v ; XGROUP CREATE a g 0 ; XREADGROUP GROUP g c STREAMS a > | XPENDING a g | t
XADD a 1-1 f v ; XGROUP CREATE a g 0 ; XREADGROUP GROUP g c STREAMS a > | XCLAIM a g d 0 1-1 | t
XADD a 1-1 f v ; XGROUP CREATE a g 0 ; XREADGROUP GROUP g c STREAMS a > | XAUTOCLAIM a g d 0 0 | t
XADD a 1-1 f v ; XGROUP CREATE a g 0 ; XREADGROUP GROUP g c STREAMS a > | XACKDEL a g IDS 1 1-1 | t
XADD a 1-1 f v ; XGROUP CREATE a g 0 | XINFO GROUPS a
XADD a 1-1 f v | XINFO STREAM a
JSON.SET a $ {\"x\":1,\"s\":\"q\",\"l\":[1,2],\"b\":true,\"o\":{\"k\":1}} | JSON.GET a
JSON.SET a $ {\"x\":1} | JSON.SET a $.x 2
JSON.SET a $ {\"x\":1} | JSON.DEL a $.x
JSON.SET a $ {\"x\":1} | JSON.FORGET a $.x
JSON.SET a $ {\"x\":1} | JSON.CLEAR a
JSON.SET a $ {\"x\":1} | JSON.MERGE a $ {\"y\":2}
JSON.SET a $ {\"x\":1} ; JSON.SET b $ {\"x\":2} | JSON.MGET a b $.x
JSON.SET a $ {\"x\":1} | JSON.MSET a $ {\"x\":3} b $ {\"x\":4}
JSON.SET a $ {\"x\":1} | JSON.NUMINCRBY a $.x 2
JSON.SET a $ {\"x\":2} | JSON.NUMMULTBY a $.x 2
JSON.SET a $ {\"o\":{\"k\":1}} | JSON.OBJKEYS a $.o
JSON.SET a $ {\"o\":{\"k\":1}} | JSON.OBJLEN a $.o
JSON.SET a $ {\"o\":{\"k\":1}} | JSON.RESP a
JSON.SET a $ {\"s\":\"q\"} | JSON.STRAPPEND a $.s \"z\"
JSON.SET a $ {\"s\":\"q\"} | JSON.STRLEN a $.s
JSON.SET a $ {\"b\":true} | JSON.TOGGLE a $.b
JSON.SET a $ {\"b\":true} | JSON.TYPE a $.b
JSON.SET a $ {\"l\":[1,2]} | JSON.ARRAPPEND a $.l 3
JSON.SET a $ {\"l\":[1,2]} | JSON.ARRINDEX a $.l 2
JSON.SET a $ {\"l\":[1,2]} | JSON.ARRINSERT a $.l 0 9
JSON.SET a $ {\"l\":[1,2]} | JSON.ARRLEN a $.l
JSON.SET a $ {\"l\":[1,2]} | JSON.ARRPOP a $.l
JSON.SET a $ {\"l\":[1,2]} | JSON.ARRTRIM a $.l 0 0
BF.ADD a x | BF.ADD a y
BF.ADD a x | BF.MADD a y z
BF.ADD a x | BF.EXISTS a x
BF.ADD a x | BF.MEXISTS a x y
BF.ADD a x | BF.INSERT a ITEMS y
BF.ADD a x | BF.CARD a
BF.ADD a x | BF.INFO a
BF.ADD a x | ! BF.RESERVE a 0.01 100
CF.ADD a x | CF.ADD a y
CF.ADD a x | CF.ADDNX a x
CF.ADD a x | CF.COUNT a x
CF.ADD a x | CF.DEL a x
CF.ADD a x | CF.EXISTS a x
CF.ADD a x | CF.MEXISTS a x y
CF.ADD a x | CF.INSERT a ITEMS y
CF.ADD a x | CF.INSERTNX a ITEMS y
CF.ADD a x | CF.INFO a
CF.ADD a x | CF.COMPACT a
CMS.INITBYDIM a 20 5 ; CMS.INCRBY a x 3 | CMS.INCRBY a x 4
CMS.INITBYDIM a 20 5 ; CMS.INCRBY a x 3 | CMS.QUERY a x
CMS.INITBYDIM a 20 5 ; CMS.INCRBY a x 3 | CMS.INFO a
CMS.INITBYDIM a 20 5 ; CMS.INCRBY a x 3 ; CMS.INITBYDIM b 20 5 | CMS.MERGE b 1 a
TOPK.RESERVE a 3 ; TOPK.ADD a x y x | TOPK.ADD a z
TOPK.RESERVE a 3 ; TOPK.ADD a x y x | TOPK.INCRBY a x 3
TOPK.RESERVE a 3 ; TOPK.ADD a x y x | TOPK.QUERY a x q
TOPK.RESERVE a 3 ; TOPK.ADD a x y x | TOPK.COUNT a x
TOPK.RESERVE a 3 ; TOPK.ADD a x y x | TOPK.LIST a
TOPK.RESERVE a 3 ; TOPK.ADD a x y x | TOPK.INFO a
TDIGEST.CREATE a ; TDIGEST.ADD a 1 2 3 | TDIGEST.ADD a 4
TDIGEST.CREATE a ; TDIGEST.ADD a 1 2 3 | TDIGEST.MIN a
TDIGEST.CREATE a ; TDIGEST.ADD a 1 2 3 | TDIGEST.MAX a
TDIGEST.CREATE a ; TDIGEST.ADD a 1 2 3 | TDIGEST.QUANTILE a 0.5
TDIGEST.CREATE a ; TDIGEST.ADD a 1 2 3 | TDIGEST.CDF a 2
TDIGEST.CREATE a ; TDIGEST.ADD a 1 2 3 | TDIGEST.RANK a 2
TDIGEST.CREATE a ; TDIGEST.ADD a 1 2 3 | TDIGEST.REVRANK a 2
TDIGEST.CREATE a ; TDIGEST.ADD a 1 2 3 | TDIGEST.BYRANK a 1
TDIGEST.CREATE a ; TDIGEST.ADD a 1 2 3 | TDIGEST.BYREVRANK a 1
TDIGEST.CREATE a ; TDIGEST.ADD a 1 2 3 | TDIGEST.TRIMMED_MEAN a 0 1
TDIGEST.CREATE a ; TDIGEST.ADD a 1 2 3 | TDIGEST.INFO a
TDIGEST.CREATE a ; TDIGEST.ADD a 1 2 3 | TDIGEST.RESET a
TDIGEST.CREATE a ; TDIGEST.ADD a 1 2 3 ; TDIGEST.CREATE b | TDIGEST.MERGE b 1 a
ARSET a 0 x y z | ARGET a 1
ARSET a 0 x y z | ARSET a 1 q
ARSET a 0 x y z | ARDEL a 1
ARSET a 0 x y z | ARLEN a
ARSET a 0 x y z | ARCOUNT a
ARSET a 0 x y z | ARGETRANGE a 0 2
ARSET a 0 x y z | ARMGET a 0 2
ARSET a 0 x y z | ARMSET a 0 q 2 r
ARSET a 0 x y z | ARDELRANGE a 0 1
ARSET a 0 x y z | ARGREP a - + EXACT y
ARSET a 0 x y z | ARINFO a FULL
ARSET a 0 x y z | ARINSERT a w
ARSET a 0 x y z | ARLASTITEMS a 2
ARSET a 0 x y z | ARNEXT a
ARSET a 0 1 2 3 | AROP a 0 2 SUM
ARSET a 0 x y z | ARRING a 3 w
ARSET a 0 x y z | ARSCAN a 0 2
ARSET a 0 x y z | ARSEEK a 9
BF.ADD a x | BF.DEBUG a
BF.ADD a x | BF.SCANDUMP a 0
BF.ADD a x | EVAL return(redis.call('BF.LOADCHUNK','b',1,redis.call('BF.SCANDUMP','a',0)[2])) 0
CF.ADD a x | CF.DEBUG a
CF.ADD a x | CF.SCANDUMP a 0
CF.ADD a x | EVAL return(redis.call('CF.LOADCHUNK','b',1,redis.call('CF.SCANDUMP','a',0)[2])) 0
CF.ADD a x | ! CF.RESERVE a 100
CMS.INITBYDIM a 20 5 | ! CMS.INITBYPROB a 0.1 0.1
SET a hello | BITRANGEINTARRAY a 0 -1
SET a hello | DEBUG OBJECT a
SET a hello | MEMORY USAGE a | no size
RPUSH a 1 2 3 | MEMORY USAGE a | no size
SET a hello ; SADD b x | EVAL return(redis.call('RESTORE','b',0,redis.call('DUMP','a'),'REPLACE')) 0
SET a hello | EVAL_RO return(redis.call('GET',KEYS[1])) 1 a
JSON.SET a $ {\"x\":1} | JSON.DEBUG MEMORY a
PFADD a x y z | PFDEBUG GETREG a
RPUSH a 1 2 3 ; RPUSH b 4 | LMOVEM a b LEFT RIGHT COUNT 2 OBO
RPUSH a 1 2 3 ; RPUSH b 4 | BLMOVEM a b LEFT RIGHT 1 COUNT 2 BULK
ZADD a 1 x 2 y ; ZADD b 3 z | ZMOVE a b MIN
ZADD a 1 x 2 y ; ZADD b 3 z | BZMOVE a b MAX 1
ZADD a 1 x 2 y ; ZADD b 3 z | ZMOVEMEMBER a b MEMBERS 1 x
HSET a z 1 ; HIMPORT PREPARE u f g | HIMPORT SET a u 1 2
XADD a 1-1 f v | XCFGSET a MAX-ENTRIES 5
XADD a 1-1 f v ; XGROUP CREATE a g 0 ; XREADGROUP GROUP g c STREAMS a > | XNACK a g FAIL IDS 1 1-1 | t
XADD a 1-1 f v | XIDMPRECORD a p1 r1 1-1
TS.CREATE a RETENTION 1000 DUPLICATE_POLICY max LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | TS.ADD a 1500 9
TS.CREATE a RETENTION 1000 DUPLICATE_POLICY max LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | TS.ADD a 900 3
TS.CREATE a RETENTION 1000 DUPLICATE_POLICY max LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | TS.ADD a 2500 9
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | TS.ALTER a RETENTION 50 LABELS k w
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | ! TS.CREATE a
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | TS.INCRBY a 4 TIMESTAMP 901
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | TS.DECRBY a 4 TIMESTAMP 900
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | TS.DEL a 2 900
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | TS.GET a
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | TS.INFO a | size
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 ; TS.CREATE b LABELS k v x b ; TS.MADD b 3 1 b 4 2 | TS.MADD a 950 1 b 950 2
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 ; TS.CREATE b LABELS k v x b ; TS.MADD b 3 1 b 4 2 | TS.MGET WITHLABELS FILTER k=v
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 ; TS.CREATE b LABELS k v x b ; TS.MADD b 3 1 b 4 2 | TS.MGET FILTER x!=q k=v
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 ; TS.CREATE b LABELS k v x b ; TS.MADD b 3 1 b 4 2 | TS.MRANGE - + FILTER k=v
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 ; TS.CREATE b LABELS k v x b ; TS.MADD b 3 1 b 4 2 | TS.MREVRANGE - + WITHLABELS FILTER x=b
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 ; TS.CREATE b LABELS k v x b ; TS.MADD b 3 1 b 4 2 | TS.NRANGE 2 a b - +
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 ; TS.CREATE b LABELS k v x b ; TS.MADD b 3 1 b 4 2 | TS.NREVRANGE 2 a b - +
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 ; TS.CREATE b LABELS k v x b ; TS.MADD b 3 1 b 4 2 | TS.QUERYINDEX k=v
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 ; TS.CREATE b LABELS k v x b ; TS.MADD b 3 1 b 4 2 | TS.QUERYLABELS VALUES x FILTER k=v
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | TS.RANGE a - + AGGREGATION avg 10
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | TS.REVRANGE a - +
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | TS.READ a 0
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 ; TS.CREATE b LABELS k v x b ; TS.MADD b 3 1 b 4 2 | TS.CREATERULE a b AGGREGATION sum 10
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | RENAME a c
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | COPY a c
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | MOVE a 1
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | DEL a
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | TYPE a
TS.CREATE a LABELS k v x a ; TS.MADD a 1 5 a 2 6 a 900 7 | DUMP a
SET a hello | EVAL return(redis.call('GET',KEYS[1])) 1 a
SET a hello | EVAL return(redis.call('GET','a')) 0
SET a 1 ; SADD b x | EVAL redis.call('INCR',KEYS[1]);return(redis.call('SCARD',KEYS[2])) 2 a b
SET a hello | EVAL return(redis.call('DEL',KEYS[1])) 1 a |
";

/// The commands that are not in [`CASES`], and why: a name, or the start of
/// one before a `*`.
const NOT_HERE: &[(&str, &str)] = &[
    ("TS.DELETERULE", "a series with rules does not go to disk"),
    ("V*", "vector sets do not go to disk"),
    ("FT.*", "an indexed document does not go to disk"),
    (
        "BF.LOADCHUNK CF.LOADCHUNK RESTORE",
        "through EVAL: binary arguments",
    ),
    ("EVALSHA EVALSHA_RO FCALL FCALL_RO", "scripts, as EVAL is"),
    ("MIGRATE WATCH", "have tests of their own below"),
    (
        "ACL ASKING AUTH BACKUP BGREWRITEAOF BGSAVE CLIENT CLUSTER COMMAND CONFIG DISCARD ECHO \
         EXEC FAILOVER FUNCTION HELLO HOTKEYS INFO LASTSAVE LATENCY LOLWUT MODULE MONITOR MULTI \
         PING PSUBSCRIBE PSYNC PUBLISH PUBSUB PUNSUBSCRIBE QUIT READONLY READWRITE REPLCONF \
         REPLICAOF RESET ROLE SAVE SCRIPT SELECT SHUTDOWN SLAVEOF SLOWLOG SPUBLISH SSUBSCRIBE \
         SUBSCRIBE SUNSUBSCRIBE SYNC TIME UNSUBSCRIBE UNWATCH WAIT WAITAOF PFSELFTEST FLUSHALL \
         FLUSHDB",
        "names no key",
    ),
];
/// Replies whose elements come in no order.
const UNORDERED: &[&str] = &[
    "SMEMBERS",
    "SUNION",
    "SINTER",
    "SDIFF",
    "SPOP",
    "SRANDMEMBER",
    "SSCAN",
    "HGETALL",
    "HKEYS",
    "HVALS",
    "HRANDFIELD",
    "HSCAN",
    "ZRANDMEMBER",
    "KEYS",
    "SCAN",
];

fn sorted(reply: Reply) -> Reply {
    match reply {
        Reply::List(items) => {
            let mut items: Vec<Reply> = items.into_iter().map(sorted).collect();
            items.sort_by(|a, b| a.partial_cmp(b).unwrap());
            Reply::List(items)
        }
        other => other,
    }
}

#[test]
fn every_command_answers_as_it_does_with_its_keys_in_memory() {
    // Keys' use is recorded where values go to disk, whatever the policy.
    let mut memory = Server::start(&["--key-access-tracking", "yes"]);
    let mut disk = Server::start(&[]);
    let mut replica = Server::start(&["--replicaof", "127.0.0.1", &disk.port.to_string()]);
    assert_eq!(disk.line("SET linked 1"), Reply::Text("OK".into()));
    for tries in 0.. {
        if replica.line("GET linked") == Reply::Text("1".into()) {
            break;
        }
        assert!(tries < 300, "the replica did not link");
        std::thread::sleep(Duration::from_millis(100));
    }

    let (mut heard_memory, mut heard_disk) = (memory.listen(), disk.listen());
    let mut wrong = Vec::new();
    let mut run = 0;
    let has_lua = cfg!(feature = "lua");
    let cases = CASES
        .lines()
        .filter(|line| !line.is_empty() && (has_lua || !line.contains("EVAL")));
    for case in cases {
        let mut parts = case.split(" | ");
        let setup: Vec<&str> = parts.next().unwrap().split(" ; ").collect();
        let command = parts.next().unwrap();
        // `no`: the value is not needed and stays on disk. `t`: times count
        // from now, and are compared by what else there is of them.
        let marks: Vec<&str> = parts.next().unwrap_or("").split(' ').collect();
        let (refused, command) = match command.strip_prefix("! ") {
            Some(command) => (true, command),
            None => (false, command),
        };
        // Once with every key on disk, then with each of them alone.
        let mut only: Option<usize> = None;
        loop {
            for server in [&mut memory, &mut disk] {
                server.line("SELECT 0");
                server.line("FLUSHALL");
                for line in &setup {
                    let reply = server.line(line);
                    if matches!(reply, Reply::Error(_)) {
                        wrong.push(format!("{line}: {reply:?}"));
                    }
                }
            }
            let keys = disk.keys();
            let going: Vec<&String> = match only {
                None => keys.iter().collect(),
                Some(at) => vec![&keys[at]],
            };
            for key in &going {
                let went = disk.cmd(&["DEBUG", "TIER", "DEMOTE", key]);
                assert_eq!(went, Reply::Int(1), "{case}: {key}");
            }
            let before = disk.int("DEBUG TIER PROMOTED");
            memory.events(&mut heard_memory);
            disk.events(&mut heard_disk);
            let counted = (memory.counts(), disk.counts());
            let mut wants = memory.line(command);
            let began = std::time::Instant::now();
            let mut gives = disk.line(command);
            let took = began.elapsed();
            let since = |now: [i64; 3], then: [i64; 3]| [0, 1, 2].map(|i| now[i] - then[i]);
            let looked = [
                since(memory.counts(), counted.0),
                since(disk.counts(), counted.1),
            ];
            let heard = [
                memory.events(&mut heard_memory),
                disk.events(&mut heard_disk),
            ];
            let promoted = disk.int("DEBUG TIER PROMOTED") - before;
            run += 1;
            let mut fault = |what: String| wrong.push(format!("{command} ({going:?}): {what}"));
            if matches!(wants, Reply::Error(_)) != refused {
                fault(format!("answers {wants:?} with its keys in memory"));
            }
            // None of them waits: what it needs is there.
            if took > Duration::from_millis(1500) {
                fault(format!("took {took:?}"));
            }
            if looked[1] != looked[0] {
                fault(format!(
                    "counted {:?} hits, misses and errors, not {:?}",
                    looked[1], looked[0]
                ));
            }
            let name = command.split(' ').next().unwrap();
            // Members come in no order from a set, and leave it so.
            if heard[1] != heard[0] {
                fault(format!("announced {:?}, not {:?}", heard[1], heard[0]));
            }
            if UNORDERED.contains(&name) {
                (wants, gives) = (sorted(wants), sorted(gives));
            }
            // The series come in no order; what is said of each does.
            if name == "TS.MGET" {
                for reply in [&mut wants, &mut gives] {
                    if let Reply::List(series) = reply {
                        series.sort_by(|a, b| a.partial_cmp(b).unwrap());
                    }
                }
            }
            let timed = marks.contains(&"t");
            let same = match (&wants, &gives) {
                (Reply::Int(a), Reply::Int(b)) if timed && name.ends_with("TTL") => {
                    (a - b).abs() < 5000
                }
                // `size`: what a key takes of memory, less with its value on
                // disk.
                (Reply::Int(a), Reply::Int(b)) if marks.contains(&"size") => *b > 0 && b <= a,
                // When it was last used, by a clock of seconds.
                (Reply::Int(a), Reply::Int(b)) if command.starts_with("OBJECT IDLETIME") => {
                    (a - b).abs() <= 1
                }
                (Reply::Text(a), Reply::Text(b)) if command.starts_with("DEBUG OBJECT") => {
                    // `lru:` and `lru_seconds_idle:`, and what comes before.
                    let parts = |text: &str| {
                        let (what, clocks) = text.split_once(" lru:").unwrap();
                        let (at, idle) = clocks.split_once(" lru_seconds_idle:").unwrap();
                        let number = |text: &str| text.parse::<i64>().unwrap();
                        (what.to_string(), number(at), number(idle))
                    };
                    let ((what, at, idle), (what_b, at_b, idle_b)) = (parts(a), parts(b));
                    // Seconds, and a disk may take a few over what was asked between.
                    what == what_b && (at - at_b).abs() <= 10 && (idle - idle_b).abs() <= 10
                }
                (a, b) => a == b,
            };
            if !same {
                fault(format!("{gives:?}, not {wants:?}"));
            }
            if marks.contains(&"no") && promoted != 0 {
                fault(format!("read {promoted} values back for nothing"));
            }
            disk.line("WAIT 1 2000");
            let datasets = [&mut memory, &mut disk, &mut replica].map(|server| {
                let mut all = server.dataset();
                if timed {
                    // A time that counts from now is another on each server:
                    // compared by whether there is one.
                    let set = |time: &Reply| Reply::Int((*time > Reply::Int(0)) as i64);
                    for (_, key, of) in &mut all {
                        of[1] = set(&of[1]);
                        // A stream's delivery times, and the deadlines of
                        // fields and members, are in the digest of the
                        // value: what else there is of it is asked for.
                        let asks: &[&str] = match name.as_bytes()[0] {
                            b'X' => &["XLEN", "XPENDING"],
                            b'H' => &["HLEN", "HPEXPIRETIME"],
                            b'S' if name.contains("EXPIRE") => &["SMEMBERS", "SPEXPIRETIME"],
                            _ => continue,
                        };
                        let answers = asks.iter().map(|ask| match *ask {
                            "XPENDING" => server.cmd(&[ask, key, "g"]),
                            "HPEXPIRETIME" => match server.cmd(&[ask, key, "FIELDS", "1", "f"]) {
                                Reply::List(times) => set(&times[0]),
                                other => other,
                            },
                            "SPEXPIRETIME" => match server.cmd(&[ask, key, "MEMBERS", "1", "x"]) {
                                Reply::List(times) => set(&times[0]),
                                other => other,
                            },
                            _ => sorted(server.cmd(&[ask, key])),
                        });
                        of[2] = Reply::List(answers.collect());
                    }
                }
                all
            });
            if datasets[1] != datasets[0] {
                fault(format!("left {:?}, not {:?}", datasets[1], datasets[0]));
            }
            if datasets[2] != datasets[0] {
                fault(format!(
                    "a replica has {:?}, not {:?}",
                    datasets[2], datasets[0]
                ));
            }
            only = Some(only.map_or(0, |at| at + 1));
            if keys.len() < 2 || only >= Some(keys.len()) {
                break;
            }
        }
    }
    disk.line("FLUSHALL");
    assert_eq!(
        disk.int("DEBUG TIER RECORDS"),
        0,
        "records outlive their keys"
    );
    assert!(
        wrong.is_empty(),
        "{} of {run} runs:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// A command made later is tried here too, or says why not.
#[test]
fn every_command_is_tried_or_says_why_not() {
    let tried: BTreeSet<&str> = CASES
        .lines()
        .flat_map(|line| line.split(" | ").take(2))
        .flat_map(|part| part.split(" ; "))
        .map(|command| command.trim_start_matches("! "))
        .filter_map(|command| command.split(' ').next())
        .collect();
    let excused = |name: &str| {
        NOT_HERE
            .iter()
            .flat_map(|(names, _)| names.split_whitespace())
            .any(|known| match known.strip_suffix('*') {
                Some(start) => name.starts_with(start),
                None => name == known,
            })
    };
    let Reply::List(commands) = Server::start(&[]).line("COMMAND LIST") else {
        panic!("COMMAND LIST")
    };
    let missing: Vec<String> = commands
        .into_iter()
        .map(|name| match name {
            Reply::Text(name) => name.to_ascii_uppercase(),
            other => panic!("{other:?}"),
        })
        // Not the subcommands: `ACL|LIST`.
        .filter(|name| !name.contains('|'))
        .filter(|name| !tried.contains(name.as_str()) && !excused(name))
        .collect();
    assert!(missing.is_empty(), "not tried: {}", missing.join(" "));
}

#[test]
fn migrate_sends_values_that_are_on_disk() {
    let mut from = Server::start(&[]);
    let mut to = Server::start(&[]);
    from.line("SET a hello");
    from.line("RPUSH b 1 2 3");
    from.line("SET c stays");
    assert_eq!(from.line("DEBUG TIER DEMOTE a b c"), Reply::Int(3));
    let port = to.port.to_string();
    let moved = from.cmd(&[
        "MIGRATE",
        "127.0.0.1",
        &port,
        "",
        "0",
        "5000",
        "KEYS",
        "a",
        "b",
    ]);
    assert_eq!(moved, Reply::Text("OK".into()));
    assert_eq!(from.keys(), ["c"]);
    assert_eq!(from.int("DEBUG TIER RECORDS"), 1);
    assert_eq!(to.line("GET a"), Reply::Text("hello".into()));
    let three = ["1", "2", "3"].map(|n| Reply::Text(n.into()));
    assert_eq!(to.line("LRANGE b 0 -1"), Reply::List(three.into()));
}

/// Reading a value back is no change of its key: a transaction that watched
/// it runs. And its commands meet values on disk as others do.
#[test]
fn a_transaction_reads_values_back_and_its_watch_holds() {
    let mut server = Server::start(&[]);
    server.line("SET a 5");
    server.line("RPUSH l 1 2");
    server.line("DEBUG TIER DEMOTE a");
    server.line("WATCH a l");
    assert_eq!(server.line("GET a"), Reply::Text("5".into()));
    server.line("DEBUG TIER DEMOTE a l");
    server.line("MULTI");
    for line in ["INCR a", "LPOP l", "GET a", "DEL l", "EXISTS l"] {
        assert_eq!(server.line(line), Reply::Text("QUEUED".into()));
    }
    let text = |s: &str| Reply::Text(s.into());
    assert_eq!(
        server.line("EXEC"),
        Reply::List(vec![
            Reply::Int(6),
            text("1"),
            text("6"),
            Reply::Int(1),
            Reply::Int(0)
        ])
    );
    assert_eq!(server.int("DEBUG TIER RECORDS"), 0);
}

/// A command that is run again is shown once.
#[test]
fn monitor_shows_a_command_once() {
    let mut server = Server::start(&[]);
    server.line("SET a hello");
    server.line("DEBUG TIER DEMOTE a");
    let mut watching = Server::connect(server.port);
    std::mem::swap(&mut server.conn, &mut watching);
    server.line("MONITOR");
    std::mem::swap(&mut server.conn, &mut watching);
    server.line("GET a");
    server.line("ECHO end");
    let mut shown = 0;
    loop {
        let mut line = String::new();
        watching.read_line(&mut line).unwrap();
        shown += line.contains("\"GET\"") as i32;
        if line.contains("\"ECHO\"") {
            break;
        }
    }
    assert_eq!(shown, 1);
}

/// Clients that wait for a key are served in the order they came, though the
/// value that serves them comes from disk.
#[test]
fn waiting_clients_keep_their_order() {
    let mut server = Server::start(&[]);
    server.line("RPUSH a 1");
    server.line("DEBUG TIER DEMOTE a");
    let mut waiting: Vec<BufReader<TcpStream>> = Vec::new();
    for n in 1..=3 {
        let mut conn = Server::connect(server.port);
        conn.get_mut().write_all(b"BLPOP b 0\r\n").unwrap();
        for tries in 0.. {
            let Reply::Text(info) = server.line("INFO clients") else {
                panic!("INFO")
            };
            if info.contains(&format!("blocked_clients:{n}\r")) {
                break;
            }
            assert!(tries < 200, "{info}");
            std::thread::sleep(Duration::from_millis(20));
        }
        waiting.push(conn);
    }
    server.line("RENAME a b");
    std::mem::swap(&mut server.conn, &mut waiting[0]);
    let first = server.read(&["BLPOP b 0"]);
    std::mem::swap(&mut server.conn, &mut waiting[0]);
    let text = |s: &str| Reply::Text(s.into());
    assert_eq!(first, Reply::List(vec![text("b"), text("1")]));
}

/// A hash on disk that a rename or a move puts under an index's prefix is
/// found by the index, and its replica has it.
#[test]
fn a_key_on_disk_renamed_into_an_index_is_found() {
    let mut server = Server::start(&[]);
    let mut replica = Server::start(&["--replicaof", "127.0.0.1", &server.port.to_string()]);
    let made = server.line("FT.CREATE i ON HASH PREFIX 1 doc: SCHEMA t TEXT");
    assert_eq!(made, Reply::Text("OK".into()));
    for (n, line) in ["RENAME x doc:1", "RENAMENX x doc:2"].iter().enumerate() {
        server.line("HSET x t hello");
        assert_eq!(server.line("DEBUG TIER DEMOTE x"), Reply::Int(1));
        let reply = server.line(line);
        assert!(!matches!(reply, Reply::Error(_)), "{line}: {reply:?}");
        let Reply::List(found) = server.line("FT.SEARCH i hello NOCONTENT") else {
            panic!("FT.SEARCH")
        };
        assert_eq!(found[0], Reply::Int(n as i64 + 1), "{line}");
    }
    for tries in 0.. {
        // An error while it loads the first sync.
        let keys = sorted(replica.line("KEYS *"));
        let both = ["doc:1", "doc:2"].map(|key| Reply::Text(key.into()));
        if keys == Reply::List(both.into()) {
            break;
        }
        assert!(tries < 300, "the replica has {keys:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// `SWAPDB` beside reads of values on disk: none finds a record of another
/// database.
#[test]
fn reads_beside_swapdb_find_their_records() {
    let mut server = Server::start(&[]);
    for db in [1, 0] {
        server.line(&format!("SELECT {db}"));
        server.line(&format!("SET a in{db}"));
    }
    server.line("SET elsewhere 1");
    server.line("DEBUG TIER DEMOTE elsewhere");
    let port = server.port;
    let until = std::time::Instant::now() + Duration::from_secs(3);
    std::thread::scope(|scope| {
        scope.spawn(move || {
            let mut conn = Server::connect(port);
            while std::time::Instant::now() < until {
                conn.get_mut().write_all(b"SWAPDB 0 1\r\n").unwrap();
                let mut line = String::new();
                conn.read_line(&mut line).unwrap();
                assert_eq!(line, "+OK\r\n");
            }
        });
        let mut reads = 0;
        while std::time::Instant::now() < until {
            server.line("DEBUG TIER DEMOTE a");
            let reply = server.line("GET a");
            let fine = ["in0", "in1"].map(|s| Reply::Text(s.into()));
            assert!(fine.contains(&reply), "{reply:?} after {reads} reads");
            reads += 1;
        }
    });
}
