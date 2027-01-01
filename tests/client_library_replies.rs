#![allow(clippy::disallowed_methods)]
// What client libraries (Redisson among them) rely on, byte for byte as Redis
// 8.12.2 answers it, on both I/O models.

mod common;

use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::process::{Child, Command};

struct Server(Child, u16);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn servers() -> Vec<Server> {
    let models: &[&str] = if cfg!(target_os = "linux") {
        &["tokio", "uring"]
    } else {
        &["tokio"]
    };
    let start = |model: &&str| {
        let (child, port) = common::start_verified(|port| {
            Command::new(env!("CARGO_BIN_EXE_kividb"))
                .current_dir(tempfile::tempdir().unwrap().keep())
                .args(["--port", &port.to_string(), "--io-model", model])
                .spawn()
                .unwrap()
        });
        Server(child, port)
    };
    models.iter().map(start).collect()
}

fn sent(out: &mut Vec<u8>, args: &[&str]) {
    write!(out, "*{}\r\n", args.len()).unwrap();
    for arg in args {
        write!(out, "${}\r\n{arg}\r\n", arg.len()).unwrap();
    }
}

/// All that comes back for the commands, sent at once: words parted by spaces,
/// commands by `|`.
fn answers(port: u16, commands: &str) -> String {
    let mut out = Vec::new();
    for command in commands.split('|') {
        let command = command.replace("client/reply", "client|reply");
        sent(&mut out, &command.split(' ').collect::<Vec<_>>());
    }
    exchange(port, &out)
}

fn exchange(port: u16, out: &[u8]) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.write_all(out).unwrap();
    stream.shutdown(Shutdown::Write).unwrap();
    let mut back = String::new();
    stream.read_to_string(&mut back).unwrap();
    back.replace("\r\n", " ").trim_end().to_string()
}

/// In a transaction it is queued as any command, and works from where `EXEC`
/// runs it.
#[test]
fn client_reply_in_a_transaction() {
    for Server(_, port) in &servers() {
        for (commands, expected) in [
            (
                "MULTI|CLIENT REPLY OFF|SET a 1|CLIENT REPLY ON|EXEC|PING",
                "+OK +QUEUED +QUEUED +QUEUED *3 +OK +PONG",
            ),
            (
                "MULTI|SET a 1|CLIENT REPLY OFF|EXEC|CLIENT REPLY ON|PING",
                "+OK +QUEUED +QUEUED *2 +OK +OK +PONG",
            ),
            (
                "CLIENT REPLY OFF|MULTI|SET a 1|EXEC|CLIENT REPLY ON|PING",
                "+OK +PONG",
            ),
            (
                "CLIENT REPLY OFF|MULTI|CLIENT REPLY ON|SET a 1|EXEC|PING",
                "+OK +OK +PONG",
            ),
            (
                "MULTI|SET a 1|CLIENT REPLY SKIP|GET a|EXEC|PING|PING",
                "+OK +QUEUED +QUEUED +QUEUED *3 +OK $1 1 +PONG",
            ),
            (
                "CLIENT REPLY SKIP|MULTI|SET a 1|EXEC|PING",
                "+QUEUED *1 +OK +PONG",
            ),
            (
                "MULTI|CLIENT REPLY OFF|DISCARD|PING",
                "+OK +QUEUED +OK +PONG",
            ),
            (
                "MULTI|CLIENT REPLY OFF|NOPE|EXEC|PING",
                "+OK +QUEUED -ERR unknown command 'NOPE', with args beginning with:  -EXECABORT Transaction discarded because of previous errors. +PONG",
            ),
            // One that is discarded leaves nothing to the next.
            (
                "MULTI|CLIENT REPLY OFF|DISCARD|MULTI|SET a 1|EXEC|PING",
                "+OK +QUEUED +OK +OK +QUEUED *1 +OK +PONG",
            ),
            (
                "WATCH w|SET w 1|MULTI|CLIENT REPLY OFF|EXEC|PING",
                "+OK +OK +OK +QUEUED *-1 +PONG",
            ),
            ("CLIENT REPLY SKIP|CLIENT REPLY SKIP|PING|PING", "+PONG"),
            (
                "CLIENT REPLY OFF|CLIENT REPLY SKIP|PING|CLIENT REPLY ON",
                "+OK",
            ),
            (
                "CLIENT REPLY OFF|CLIENT REPLY BAD|PING|CLIENT REPLY ON",
                "+OK",
            ),
            ("CLIENT REPLY OFF|RESET|PING", "+RESET +PONG"),
            (
                "CLIENT REPLY OFF|MULTI|CLIENT REPLY ON|RESET|PING",
                "+RESET +PONG",
            ),
            // Refused, it asks for nothing.
            (
                "ACL SETUSER nr on >p ~* &* +@all -client/reply|AUTH nr p|CLIENT REPLY OFF|PING",
                "+OK +OK -NOPERM +PONG",
            ),
            (
                "AUTH nr p|MULTI|CLIENT REPLY OFF|PING|EXEC|PING",
                "+OK +OK -NOPERM +QUEUED -EXECABORT Transaction discarded because of previous errors. +PONG",
            ),
            (
                "CLIENT REPLY OFF|AUTH nr p|CLIENT REPLY ON|PING|AUTH default x|RESET|PING",
                "+RESET +PONG",
            ),
            // Messages are sent, and what is said of them is not.
            (
                "CLIENT REPLY OFF|MULTI|SUBSCRIBE a|EXEC",
                "*3 $9 subscribe $1 a :1",
            ),
            (
                "CLIENT REPLY OFF|SUBSCRIBE|SUBSCRIBE a",
                "*3 $9 subscribe $1 a :1",
            ),
            // A command with more than one reply, and messages.
            (
                "HELLO 3|MULTI|SUBSCRIBE c d|CLIENT REPLY OFF|LPUSH l x|SUBSCRIBE e|CLIENT REPLY ON|EXEC|PING",
                "+OK +QUEUED +QUEUED +QUEUED +QUEUED +QUEUED *5 >3 $9 subscribe $1 c :1 >3 $9 subscribe $1 d :2 >3 $9 subscribe $1 e :3 +OK +PONG",
            ),
            (
                "DEL l|RPUSH l a b|MULTI|LRANGE l 0 -1|CLIENT REPLY OFF|LRANGE l 0 -1|CLIENT REPLY ON|GET none|EXEC",
                ":0 :2 +OK +QUEUED +QUEUED +QUEUED +QUEUED +QUEUED *5 *2 $1 a $1 b +OK $-1",
            ),
        ] {
            answers(*port, "DEL l w a");
            let mut got = answers(*port, commands);
            if let Some(at) = got
                .find("+OK +QUEUED")
                .filter(|_| commands.starts_with("HELLO"))
            {
                got.drain(..at);
            }
            // Which command, and which user, is another test's.
            while let Some(at) = got.find("-NOPERM User") {
                let end = at + got[at..].find("command").unwrap() + "command".len();
                got.replace_range(at..end, "-NOPERM");
            }
            assert_eq!(got, expected, "{commands}");
        }
    }
}

#[test]
fn sort_by_a_pattern_orders_as_redis() {
    for Server(_, port) in &servers() {
        let data = "FLUSHALL|RPUSH l 1 2 3|MSET t1 12 t2 3 t3 1 w1 b w2 a w3 nan n1 5 n2 5 n3 5 xb 2 xc 1 o1 obj1 o2 obj2|RPUSH s b a c B|RPUSH q 1.0 1 01 0|SADD u b a c|ZADD z 1 b 2 a 3 c|RPUSH hex 0x10 9 0x1p3|RPUSH far 1 1e400|RPUSH small 1 1e-400";
        answers(*port, data);
        for (command, expected) in [
            ("SORT l BY t* ALPHA", "3 1 2"),
            ("SORT l BY t* ALPHA DESC", "2 1 3"),
            ("SORT l BY t* ALPHA DESC LIMIT 1 2", "1 3"),
            ("SORT l BY t* ALPHA DESC GET o*", "obj2 obj1 nil"),
            ("SORT l BY t*", "3 2 1"),
            ("SORT l BY t* DESC", "1 2 3"),
            ("SORT l BY w* ALPHA", "2 1 3"),
            ("SORT l BY n*", "1 2 3"),
            ("SORT l BY n* DESC", "3 2 1"),
            ("SORT l BY zz* DESC", "3 2 1"),
            ("SORT l BY zz* ALPHA DESC", "1 2 3"),
            ("SORT s BY zz*", "B a b c"),
            ("SORT s BY x*", "B a c b"),
            ("SORT s BY x* ALPHA DESC", "b c a B"),
            ("SORT s ALPHA", "B a b c"),
            ("SORT q", "0 01 1 1.0"),
            ("SORT s BY const", "b a c B"),
            ("SORT s BY const DESC", "B c a b"),
            ("SORT s BY nosort DESC LIMIT 1 2", "c a"),
            ("SORT z BY const", "b a c"),
            ("SORT hex", "0x1p3 9 0x10"),
            ("SORT z BY const DESC", "c a b"),
            ("SORT q DESC", "1.0 1 01 0"),
        ] {
            let got = answers(*port, command);
            let got: Vec<_> = got
                .split(' ')
                .filter(|word| !word.starts_with('*') && (*word == "$-1" || !word.starts_with('$')))
                .map(|word| if word == "$-1" { "nil" } else { word })
                .collect();
            assert_eq!(got.join(" "), expected, "{command}");
        }
        for (command, stored) in [
            ("SORT u BY nosort STORE d", "*3 $1 a $1 b $1 c"),
            ("SORT u BY const DESC STORE d", "*3 $1 c $1 b $1 a"),
            ("SORT s BY const STORE d", "*4 $1 b $1 a $1 c $1 B"),
        ] {
            let got = answers(*port, &format!("{command}|LRANGE d 0 -1"));
            assert_eq!(got.split_once(' ').unwrap().1, stored, "{command}");
        }
        for command in ["SORT l BY w*", "SORT s", "SORT far", "SORT small"] {
            assert_eq!(
                answers(*port, command),
                "-ERR One or more scores can't be converted into double",
                "{command}"
            );
        }
    }
}

/// 1.3.0 and earlier wrote a `SORT … STORE` to the log as it was given. What they
/// stored by it is what a start from that log has.
#[test]
fn a_sort_in_a_log_of_an_earlier_version_stores_what_it_stored() {
    let dir = tempfile::tempdir().unwrap().keep();
    let mut log = Vec::new();
    for record in [
        "RPUSH one abc",
        "SORT one STORE single",
        "RPUSH l 1 2 3",
        "MSET w1 n/a w2 5 w3 -1",
        "SORT l BY w* STORE weighed",
        "SORT l BY w* ALPHA DESC STORE turned",
        "RPUSH c c a b",
        "SORT c BY const STORE const",
        "SORT c BY nosort DESC STORE kept",
    ] {
        sent(&mut log, &record.split(' ').collect::<Vec<_>>());
    }
    std::fs::write(dir.join("appendonly.aof"), log).unwrap();
    let (child, port) = common::start_verified(|port| {
        Command::new(env!("CARGO_BIN_EXE_kividb"))
            .current_dir(&dir)
            .args(["--port", &port.to_string(), "--aof"])
            .spawn()
            .unwrap()
    });
    let _server = Server(child, port);
    for (key, stored) in [
        ("single", "*1 $3 abc"),
        ("weighed", "*3 $1 3 $1 1 $1 2"),
        ("turned", "*3 $1 2 $1 1 $1 3"),
        ("const", "*3 $1 a $1 b $1 c"),
        ("kept", "*3 $1 c $1 a $1 b"),
    ] {
        assert_eq!(
            answers(port, &format!("LRANGE {key} 0 -1")),
            stored,
            "{key}"
        );
    }
}

/// `EXEC` runs a queued subscription by the rules of the user the connection is
/// then, as it runs the others.
#[test]
fn a_subscription_in_a_transaction_is_its_users() {
    for Server(_, port) in &servers() {
        answers(
            *port,
            "ACL SETUSER few on >p ~* +@all resetchannels &mine:*|ACL SETUSER turned on >p ~* &* +@all",
        );
        for (commands, expected) in [
            (
                "MULTI|AUTH few p|SUBSCRIBE other|EXEC",
                "+OK +QUEUED +QUEUED *2 +OK -NOPERM",
            ),
            (
                "MULTI|AUTH few p|PSUBSCRIBE mine:*|EXEC",
                "+OK +QUEUED +QUEUED *2 +OK *3 $10 psubscribe $6 mine:* :1",
            ),
            (
                "MULTI|AUTH few p|PSUBSCRIBE *|EXEC",
                "+OK +QUEUED +QUEUED *2 +OK -NOPERM",
            ),
            (
                "MULTI|AUTH few p|SSUBSCRIBE other|EXEC",
                "+OK +QUEUED +QUEUED *2 +OK -NOPERM",
            ),
            (
                "MULTI|AUTH few p|SUBSCRIBE mine:a other|EXEC|PING",
                "+OK +QUEUED +QUEUED *2 +OK -NOPERM +PONG",
            ),
            (
                "AUTH turned p|MULTI|ACL SETUSER turned resetchannels|SUBSCRIBE other|EXEC",
                "+OK +OK +QUEUED +QUEUED *2 +OK -NOPERM",
            ),
        ] {
            let mut got = answers(*port, commands);
            if let Some(at) = got.find("-NOPERM") {
                let end = got[at..]
                    .find("channel")
                    .map_or(got.len(), |found| at + found);
                let rest = got[end..].find(" +PONG").map_or("", |_| " +PONG");
                got = format!("{}-NOPERM{rest}", &got[..at]);
            }
            assert_eq!(got, expected, "{commands}");
        }
        let log = answers(*port, "ACL LOG");
        assert!(
            log.contains("$7 channel") && log.contains("$5 multi"),
            "{log}"
        );
    }
}

/// A scan with each page deleted before the next is asked for.
#[test]
fn a_scan_that_deletes_what_it_returns_finds_everything() {
    for Server(_, port) in &servers() {
        for (add, scan, remove) in [
            ("HSET", "HSCAN", "HDEL"),
            ("SADD", "SSCAN", "SREM"),
            ("ZADD", "ZSCAN", "ZREM"),
        ] {
            let mut out = Vec::new();
            for i in 0..10_000 {
                let member = i.to_string();
                match add {
                    "HSET" => sent(&mut out, &[add, "k", &member, "v"]),
                    "SADD" => sent(&mut out, &[add, "k", &member]),
                    _ => sent(&mut out, &[add, "k", "1", &member]),
                }
            }
            exchange(*port, &out);
            let (mut cursor, mut seen) = ("0".to_string(), 0);
            loop {
                let page = answers(*port, &format!("{scan} k {cursor}"));
                let mut words = page.split(' ').filter(|word| !word.starts_with(['*', '$']));
                cursor = words.next().unwrap().to_string();
                let step = if add == "SADD" { 1 } else { 2 };
                let members: Vec<_> = words.step_by(step).collect();
                seen += members.len();
                if !members.is_empty() {
                    answers(*port, &format!("{remove} k {}", members.join(" ")));
                }
                if cursor == "0" {
                    break;
                }
            }
            assert_eq!(seen, 10_000, "{scan}");
            assert_eq!(answers(*port, "EXISTS k"), ":0", "{scan}");
        }
    }
}

#[cfg(feature = "lua")]
#[test]
fn library_functions_of_scripts() {
    for Server(_, port) in &servers() {
        for (script, expected) in [
            (
                "{struct.unpack('dLc0', struct.pack('dLc0', 2, 3, 'abc'))}",
                "*3 :2 $3 abc :20",
            ),
            (
                "{struct.unpack('Bc0Lc0', struct.pack('Bc0Lc0', 2, 'ab', 3, 'xyz'))}",
                "*3 $2 ab $3 xyz :15",
            ),
            (
                "{struct.unpack('Bc0I', struct.pack('Bc0I', 2, 'ab', 7))}",
                "*3 $2 ab :7 :8",
            ),
            ("{struct.unpack('c1c0', '2abc')}", "*2 $2 ab :4"),
            (
                "{struct.unpack('dc0', struct.pack('d', 1.7) .. 'abc')}",
                "*2 $1 a :10",
            ),
            ("{struct.unpack('Bc0', string.char(0) .. 'a')}", "*2 $0  :2"),
            ("tostring(math.min('5', 3))", "$1 3"),
            ("tostring(math.max('5', 3))", "$1 5"),
            ("tostring(math.max('10', '9'))", "$2 10"),
            ("tostring(math.min('0x10', 20))", "$2 16"),
            ("tostring(math.min(' 7 ', 9))", "$1 7"),
            ("tostring(math.max(1, 2, '3', 4))", "$1 4"),
            ("tostring(math.min(2, '1.5'))", "$3 1.5"),
            ("math.min(3, 1, 2)", ":1"),
            // A loop from a string, or by one, counts in integers: its keys are Redis's.
            (
                "(function() local keys = '' for c = ARGV[1], 5, '-1' do keys = keys .. 'k:' .. c .. ' ' end return keys end)()",
                "$12 k:7 k:6 k:5",
            ),
            (
                "(function() redis.call('SET', 'n', 2) local keys = '' for c = redis.call('GET', 'n'), 1, -1 do keys = keys .. c end return keys end)()",
                "$2 21",
            ),
            (
                "(function() local a, n = '1', 0 for i = a -- x\r, 3 do\n while n < 1 do n = n + 1 end n = n + 1 end return n end)()",
                ":4",
            ),
            (
                "tostring(math.max('0xffffffffffffffff', 1))",
                "$18 1.844674407371e+19",
            ),
            ("tostring(math.max('inf', 1))", "$3 inf"),
            ("math.max('9007199254740993', 1) - 9007199254740992", ":1"),
            (
                "#redis.call('SORT', 'sorted', 'BY', 'const', 'DESC', 'LIMIT', 0, 2)",
                ":2",
            ),
            (
                "table.concat(redis.call('SORT', 'sorted', 'BY', 'const', 'DESC'), ' ')",
                "$5 c b a",
            ),
            (
                "table.concat(redis.call('SORT', 'sorted', 'BY', 'nosort'), ' ')",
                "$5 a b c",
            ),
            ("math.max(redis.call('INCR', 'n'), ARGV[1])", ":7"),
        ] {
            answers(*port, "DEL n sorted|SADD sorted b c a");
            let mut out = Vec::new();
            sent(&mut out, &["EVAL", &format!("return {script}"), "0", "7"]);
            assert_eq!(exchange(*port, &out), expected.trim_end(), "{script}");
        }
        for (script, expected) in [
            (
                "struct.unpack('bc0', string.char(255) .. 'a')",
                "bad argument #2 to 'unpack' (data string too short)",
            ),
            (
                "struct.unpack('<Lc0', '\\255\\255\\255\\255\\255\\255\\255\\127abc')",
                "data string too short",
            ),
            (
                "struct.unpack('Lc0', struct.pack('L', 9))",
                "bad argument #2 to 'unpack' (data string too short)",
            ),
            (
                "struct.unpack('dLc0c0', struct.pack('dLc0c0', 1, 2, 'ab', 'cd'))",
                "needs a previous size",
            ),
            ("struct.unpack('c0', '3')", "needs a previous size"),
            (
                "math.min('abc', 3)",
                "bad argument #1 to 'min' (number expected, got string)",
            ),
            (
                "math.min()",
                "bad argument #1 to 'min' (number expected, got no value)",
            ),
            (
                "math.max(1, {})",
                "bad argument #2 to 'max' (number expected, got table)",
            ),
            (
                "math.max(1, nil)",
                "bad argument #2 to 'max' (number expected, got nil)",
            ),
        ] {
            let mut out = Vec::new();
            sent(&mut out, &["EVAL", &format!("return {script}"), "0"]);
            let got = exchange(*port, &out);
            assert!(
                got.starts_with("-ERR user_script:1: ") && got.contains(expected),
                "{script}: {got}"
            );
        }
    }
}
