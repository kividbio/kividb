# Scripts: how they are run, and `lua-parallel-scripts`

Scripts (`EVAL`, `EVALSHA`, `FCALL` and their `_RO` forms) need a build with
Lua: the `lua` and `full` variants.

## What a script may do

- **A script runs in a sandbox.** As in Redis, it has no `package`,
  `require`, `loadfile`, `dofile`, `loadstring`, `print`, `debug` or
  `string.dump`, and `load` takes source text only, not bytecode. (Before
  1.1.0, `package`, `require`, `loadfile`, `dofile`, `debug` and
  `string.dump` were reachable, and with them the host.)
- **`server` is `redis` (since 1.3.1).** Scripts written for Valkey say
  `server.call`, `server.pcall`, `server.sha1hex`, `server.error_reply`,
  `server.status_reply`, `server.log` (with `server.LOG_*`),
  `server.setresp`, `server.set_repl` (with `server.REPL_*`),
  `server.acl_check_cmd` and, in a library's code, `server.register_function`.
  All of these are the functions of `redis`: `server` is the same table
  (`server == redis` is true), in `EVAL`, in a library while it loads and in
  its functions, in every thread's VM and after `SCRIPT FLUSH` and
  `FUNCTION FLUSH`; it is read-only as `redis` is, and the errors and the
  ACL checks are the same. A script or function that names `server` as a
  local or a parameter of its own (`local server = ...`) has that one. The
  constants are Redis's: `server.REDIS_VERSION` is what `redis.REDIS_VERSION`
  is, and Valkey's `server.SERVER_NAME`, `server.VALKEY_VERSION` and
  `server.VALKEY_VERSION_NUM` are not there (`nil`), because this is not
  Valkey. `redis.breakpoint` and `redis.debug`, which Valkey has under both
  names, are not there under either.
- **The libraries and the globals are read-only (since 1.3.1), as in Redis
  7 and later.** A script or a function cannot assign to a global or to a
  field of `string`, `table`, `math`, `os`, `redis` (`server`), `cjson`, `cmsgpack`,
  `bit` or `struct`, nor change one with `rawset`, `setmetatable`, the
  `table` functions, `load` or through `getmetatable`: the answer is
  `Attempt to modify a readonly table`, and nothing is changed. Keep your
  own helpers in locals or in a table of your own; `local format =
  string.format` works as ever. Two things differ from Redis, because the
  read-only tables are made with metatables (Lua 5.4 has none of its own):
  `next(_G)` and `next(string)` find nothing (`pairs` lists them), and `#`
  of a library table is 0. `struct` and `bit` are made when a script first
  uses one: until then `pairs` lists nothing in them.
- **What a script changes with `collectgarbage` ends with the script (since
  1.3.1).** `collectgarbage('stop')`, `setpause`, `setstepmul`,
  `incremental` and `generational` hold until the script ends, and return
  what Lua 5.4's return.
- **A command a script runs is checked against the user's ACL**: `redis.call`
  (or `server.call`) of a command or key the user may not use fails, as it would if the user
  had sent it.
- **A script that runs longer than `lua-time-limit`** (default 5000 ms; also
  `busy-reply-threshold`) is not stopped, but every other client is told
  `BUSY` until it ends, whether it runs alone or beside others (below). A
  command, script or `EXEC` waiting for it is then told `BUSY` too.
  `SCRIPT KILL` (or `FUNCTION KILL`) stops it if it has not written
  anything; if it has, `SCRIPT KILL` answers `UNKILLABLE`, other clients
  are told `BUSY` until it ends, and `SHUTDOWN NOSAVE` stops it. With
  `--io-model uring` a worker running a long script reads its connections
  when the script ends.
- **On a cluster, a script's commands use keys of its own slot**, the slot
  of its first key in `KEYS` (or of the first key it uses, with none),
  that this node serves, as in Redis: a command on keys of another slot
  fails with `ERR Script attempted to access keys that do not hash to the
  same slot`, unless the script has the flag `allow-cross-slot-keys`.
- **While its slot is being moved, a script's command on a key it did not
  declare is routed as a client's command would be.** With the slot
  `MIGRATING` away from this node or `IMPORTING` into it (`CLUSTER
  SETSLOT`), a command that a client would be sent elsewhere for (`-ASK`,
  `-MOVED`) or asked to retry (`-TRYAGAIN`) fails in the script with
  `ERR Script attempted to access a non local key in a cluster node`, as
  in Redis: on the node migrating the slot, a key that has left already,
  or that does not exist; on the node importing it (the script sent with
  `ASKING`), a command over several keys of which some have not arrived
  yet. A write to an undeclared key that a `MIGRATE` is moving at that
  moment fails with `TRYAGAIN a key of the script's command is being
  migrated`. The keys in `KEYS` are not affected: they were routed with
  the script, and the script may read, delete and make them again while
  the slot moves. A script that fails part way has run the commands
  before the one that failed, and their writes stay, as in Redis: declare
  every key a script uses in `KEYS` and it never fails this way.

## Lua 5.4, and how it differs from Redis's Lua 5.1

KiviDB runs scripts and function libraries on **Lua 5.4** (`_VERSION` is
`Lua 5.4`). Redis runs them on Lua 5.1. Most scripts written for Redis run
unchanged, BullMQ's and Sidekiq's among them, and KiviDB makes the places
where numbers leave a script behave as Redis's do:

- **`string.format` takes numbers with a fraction for `%d %i %o %u %x %X
  %c`** and cuts them toward zero, as Lua 5.1 does:
  `string.format('%d%03d', t[1], t[2] / 1000)` gives `1731571200123`, and
  `string.format('%d', 1.5)` gives `1`. Lua 5.4 on its own fails with
  "number has no integer representation". A number out of the integer range
  gives what Redis gives (`string.format('%d', 2^63)` and `1e20` are
  `-9223372036854775808`, as Redis gives on x86-64). (Since 1.3.0.)
- **A number passed to `redis.call`** is written as Redis writes it: `10 / 2`
  as `5`, `1e20` as `1e+20`, `2^63` as `9223372036854776000`.
- **A number returned from a script** is cut toward zero to an integer
  reply; one out of the integer range (`1e30`, `math.huge`) is
  `-9223372036854775808`, as Redis gives on x86-64.
- **A vararg function has the implicit `arg` of Lua 5.1** (Redis builds its
  Lua with `LUA_COMPAT_VARARG`): `function f(...) return #arg end` gives
  the number of extra arguments, and `arg.n` is the count, nils included.
  As in Lua 5.1, the function has `arg` only if its text says `arg`, it is
  `nil` in a function whose body uses `...` itself, and in a function that is
  not vararg (or the script's own body) there is no `arg`: the global is
  refused. KiviDB adds it when the script is compiled, to the start of the
  function, on the same line, so error line numbers do not move; a script
  that does not say `arg` in a vararg function is compiled as it was written,
  and nothing is added to what a call does. (Since 1.3.0.)
- **`cjson.encode`** writes floats with 14 significant digits, and `10 / 2`
  as `5`; **`cmsgpack.pack`** writes a number with an integer value as an
  integer, and a float that a 32-bit float holds exactly as one.

- **A `for` loop that starts at a string, or steps by one, counts in
  integers**, as in Redis: `for c = redis.call('HGET', k, f), 1, -1 do` gives
  `'lock:' .. c` as `lock:2`, `lock:1`. The first value and the step are
  written `(...)+0` when the script is compiled, on the same line, unless they
  are plain numbers; the error for a value that is no number is that of an
  addition.

- **`tonumber` of a string at the very end of the 64-bit range is a double**, as
  in Redis: `tonumber('9223372036854775807')` is 2^63, the score a sorted set
  keeps for it, so comparing it with one it read works. Every other integer
  is exact.

- **The Lua 5.1 library functions are there (since 1.3.0):** `table.getn`,
  `table.setn` (which raises `'setn' is obsolete`, as it does in Redis),
  `table.maxn`, `table.foreach`, `table.foreachi`, `math.mod` (C's `fmod`),
  `string.gfind` (`string.gmatch`) and `gcinfo()`. They are in `EVAL`,
  `EVALSHA`, `EVAL_RO` and function libraries. Scripts written for Redis
  2.x and 3.x use them, as hibiken/asynq's do (`table.getn(ids)`). A result
  with an integer value is an integer, as in Redis (`'n=' .. table.maxn(t)`
  is `n=3`). Where they differ from Redis: the error of a bad argument names
  the function (called through `pcall`, Redis names it `'?'`),
  `string.gfind` treats empty matches as Lua 5.4's `string.gmatch` does
  (`'%a*'` over `'abc'` matches once here, twice on Redis), and `gcinfo()`
  counts the memory of the Lua 5.4 VM. They are made the first time a script
  names one (`type(table.getn)` is `function` at once), so `pairs(table)`,
  `pairs(math)` and `pairs(string)` do not list them before that.

What is still Lua 5.4, with the way to write it so that it works on both:

| On KiviDB (Lua 5.4) | On Redis (Lua 5.1) | Works on both |
|---|---|---|
| `/` always gives a float, and a float with an integer value is written with `.0`: `tostring(10 / 2)` is `"5.0"`, so is `'k:' .. 10 / 2`, and a key built that way is a different key | `"5"` | `math.floor(10 / 2)`, or `string.format('%d', n / 2)`, before turning the number into a string |
| Numbers are integers or floats (`math.type`); integers are 64-bit and exact past 2^53: `return 9007199254740993` gives `9007199254740993` | doubles only: `9007199254740992` | keep integers within 2^53 |
| `string.rep`, `string.sub`, `string.char` and other functions that take a position or a count fail on a number with a fraction | cut it toward zero | `math.floor(n)` |
| `//`, `&`, `\|`, `~`, `<<`, `>>`, `goto` and `<const>` are accepted, and `goto` is a keyword | syntax errors | leave them out of scripts that must also run on Redis |
| `unpack` and `table.unpack` are both there, as are `table.pack`, `math.tointeger`, `string.pack` and `utf8` | `unpack` only | `unpack` |
| `load` takes source text | `load` takes a function | |
| `string.format('%s', 10 / 2)` is `"5.0"` | `"5"` | `string.format('%d', n)` for a number you want written without a fraction |
| `string.format('%q', 1.5)` writes the float in hexadecimal (`0x1.8p+0`) | `"1.5"` | `string.format('%q', tostring(x))`, or `%s` |
| `%05s`, `%#s` and `%+s` (flags other than `-` on `%s`) are errors | taken | leave the flag out |
| `bit` returns unsigned 32-bit numbers (`bit.bnot(0)` is `4294967295`) and `bit.tohex` writes capitals | signed (`-1`), lower case | `bit.tobit(x)` on what you compare, `string.lower(bit.tohex(x))` |

Moving scripts to Lua 5.1 entirely, so that these go too, is tracked
separately.

## Errors a script raises

A script's error reply reads as Redis's does (since 1.3.0):

- What a script raises with `error` is replied with the code `ERR`, the place
  the error was raised and the script's name: `error('MYERR bad')` on line 1
  replies `-ERR user_script:1: MYERR bad script: <sha>, on @user_script:1.`
  and `error('MYERR bad', 0)` replies `-ERR MYERR bad script: <sha>, on
  @user_script:1.`. A client that reads the code of such a reply reads `ERR`.
  `redis.error_reply` and `error({err = ...})` keep the code they give.
- What a command refuses inside a script (`redis.call('incr', 'k')` on a
  text) is replied in the command's own words, without the `script: <sha>,
  on @user_script:N.` that Redis puts after them. The code and the words
  before that are Redis's.
- `error` of a value that is not a string (`nil`, a boolean, none) replies
  `ERR nil`, `ERR true`, `ERR false` with no place of its own, then the
  script's name and the line it was raised on. A number is written as Lua
  5.1 writes it (`%.14g`): `error(10/2)` is `user_script:2: 5`.
- A function library's lines are counted from its `#!lua` line, under the
  name `user_function`: a `FUNCTION LOAD` error says `user_function:4:`.
- A script's error is counted once in `errorstat_ERR` and
  `total_error_replies`, a runtime error such as arithmetic on a nil value
  included.

## What a script is to everybody else

One step. No client sees a script half done: not a key it has written and
not yet finished with, not one command of it without the next. That holds
with or without the setting below.

## With `lua-parallel-scripts no`

```
lua-parallel-scripts no           # in the configuration file
--lua-parallel-scripts no         # on the command line (`false` too)
CONFIG SET lua-parallel-scripts no
```

One script runs at a time for the whole server, and no other command runs
while it does. This is what Redis does, and for the same reason: a script
may touch any key, so nothing can be allowed beside it.

On one core that costs nothing. On many it means that a server doing mostly
scripts — a job queue is nearly all scripts — uses one core however many it
has.

Up to 1.0.5 this was the only way. Switch the setting off if a script that
declares keys of one hash tag also touches a key outside it: see "What to
know" below.

In a build with Lua a command from a client takes the lock of each tagged
key it names whatever the value, `no` included: a script that started under
another value before a `CONFIG SET` may still be running, and finds the
keys it holds locked all the same. On a key without a tag that costs a
command one load more; on a tagged key, the lock.

## With `lua-parallel-scripts tags`

```
lua-parallel-scripts tags         # in the configuration file
--lua-parallel-scripts tags       # on the command line
CONFIG SET lua-parallel-scripts tags
```

A script whose `KEYS` all carry a hash tag runs beside others under its
tags' locks, as with `yes` below. Every other script runs alone, a script
that keeps to keys without a tag among them, and keys without a tag are
never locked. This is how 1.2.2 runs scripts. It is for a server whose
commands on keys without a tag should not pay for those keys' locks (see
"What `yes` costs other commands" below) and whose scripts on such keys are
few.

## With `lua-parallel-scripts yes` (the default)

Scripts are sorted by the **hash tag** of their keys: the part of a key
between the first `{` and the next `}`, as in `{orders}:waiting`.

- **A script whose `KEYS` all carry a hash tag is held to those tags.**
  That is one tag (`{orders}:waiting {orders}:active`) or several
  (`{api_key:k1}:window {team:t1}:window`). Every key it touches, declared
  or not, must carry one of them; a key built from a declared one that
  keeps its tag (`KEYS[1] .. ':log'`) does. A `redis.call` on any other key
  fails:

  ```
  ERR Script attempted to access the key 'other', which is outside the hash tag 'orders' of its KEYS (lua-parallel-scripts)
  ERR Script attempted to access the key 'other', which is outside the hash tags 'api_key:k1', 'team:t1' of its KEYS (lua-parallel-scripts)
  ```

  (The first key's tag comes first, the others in byte order.)

  So does a command that looks at keys it does not name (`KEYS`, `SCAN`,
  `DBSIZE`, `RANDOMKEY`, `FLUSHALL`, `FLUSHDB`, `SWAPDB`), with its own
  message:

  ```
  ERR Script attempted to run 'keys', which looks at keys it does not name, while running under the hash tag 'orders' of its KEYS (lua-parallel-scripts)
  ```

  A script that runs beside others (see below) gets the same message from
  the other commands that read or change keys they do not name: `INFO`
  with no section or with `keyspace`, `default`, `all` or `everything`,
  `MEMORY STATS`/`DOCTOR`, the searches of an index (`FT.SEARCH`,
  `FT.AGGREGATE`, `FT.HYBRID`, `FT.CURSOR`, `FT.PROFILE`, `FT.INFO`,
  `FT.TAGVALS`, `FT.SPELLCHECK`), the label queries of time series
  (`TS.MGET`, `TS.MRANGE`, `TS.MREVRANGE`, `TS.QUERYINDEX`,
  `TS.QUERYLABELS`), `CLUSTER COUNTKEYSINSLOT`/`GETKEYSINSLOT`/`SLOT-STATS`,
  `FT.DROPINDEX … DD` and `DEBUG POPULATE`. A script that runs alone may
  call them. (`SORT` by a pattern within the script's own tag is allowed:
  it reads only keys the script holds.)

  This is the rule a Redis Cluster applies to a key in another slot, and
  it applies from a script's first run, inside a transaction or not.

- **A script running beside others may not be the first to leave database
  0.** Until something on the server has selected a database other than 0,
  a `SELECT` of another database from a script that is running beside
  others (see below) fails:

  ```
  ERR Script attempted to SELECT 3, the first database other than 0 selected on this server, while running beside other scripts under the hash tag 'orders' of its KEYS (lua-parallel-scripts)
  ```

  A script's first run is always alone, so this only reaches a script that
  selects another database only sometimes, after it has started running
  beside others. Once any client or script has selected a database other
  than 0, scripts may select any database. To avoid it, send `SELECT N`
  once from a client at start-up, or use `lua-parallel-scripts no`.

- **A script running beside others may not `MIGRATE`.** A `MIGRATE` holds
  back writes to the keys it moves until they have left, and a script that
  runs beside others cannot take that hold. It fails instead:

  ```
  ERR Script attempted to run 'migrate' while running beside other scripts under the hash tag 'orders' of its KEYS (lua-parallel-scripts)
  ```

  A script that runs alone (its first run, or one whose `KEYS` carry no
  hash tag) may `MIGRATE`, as before.

  These three are the only things a script may do without the setting that
  it may not do with it.

- **Such scripts run beside each other.** Two scripts that share no tag
  run at the same time, on different cores. Two that share a tag run one
  after the other. A script of several tags holds all of them for the whole
  of its run, so a script of `{a}` and `{b}` waits for one on `{a}` and for
  one on `{b}`, and runs beside one on `{c}`. A script starts running this
  way once the server has seen it to be quick (under a millisecond in the
  VM); its first run, and any script that turns out slow (over five
  milliseconds), runs alone as before.

- **A command that waits for a script on its tag does not hold up its
  thread.** Its connection waits, and the thread it is served by goes on
  serving its other connections, whatever keys they use; what the client
  pipelined behind the command waits with it, and the replies before it
  are sent first. The command runs as soon as the script lets go of the
  tag, in line with the other commands and scripts of that tag in the
  order they came, so a stream of scripts on a tag cannot keep a command
  out, nor the reverse. A command naming keys of several tags holds the
  lock of none of them while it waits, and waits in line only on the tags
  a script is on: scripts on its other tags go on meanwhile. (Should a
  script have come to one of those once it is its turn, it waits for that
  tag too, holding nothing.) The replica's applier and the AOF's replay wait
  in place, as before; the only script they can meet running beside others
  is a read-only one of a replica's client, which the applier waits for.

- **An `EXEC` waits for the scripts running beside others without holding
  up its thread.** It takes the command gate alone, so it runs after every
  script running beside others, whatever their tags. When it finds one
  running, its connection waits asleep until none is, as above: the
  replies before it are sent, what the client pipelined behind it waits
  behind it, and the thread serves its other connections. Scripts that
  come while it waits wait for it, so a stream of them cannot keep it out
  (a script that sees more than three `EXEC`s start to wait goes ahead,
  and the `EXEC`s wait for it too; not while an `EXEC` or a script that
  runs alone has waited 5 ms or longer). The transaction then runs whole, alone,
  as before: its `WATCH`es are checked inside the gate, a `CLIENT PAUSE`
  or slot handoff that came meanwhile holds or refuses it whole, and if
  its client goes while it waits, nothing of it runs. While an `EXEC`
  waits for a running script, tagged scripts on other tags that arrive are
  held too (released once more than three `EXEC`s have started waiting),
  so a very long script delays them for its duration.

- **A script that runs alone waits asleep for the scripts running beside
  others.** It takes the command gate alone, so it runs after every script
  running beside others. When one of them still holds the gate after a
  millisecond, it lets go of what it took of the gate, and its connection
  waits asleep, as an `EXEC`'s does, until none runs; scripts that come
  meanwhile wait for it as for an `EXEC`. It then runs whole, alone. A
  function (`FCALL`) waits the same way. Commands that take the gate alone,
  such as `FLUSHALL` and `DBSIZE`, wait on their thread for running scripts
  for at most `lua-time-limit`, and are then answered `BUSY`.

- **A script whose `KEYS` all lack a tag, and that keeps to them, runs
  beside others under its keys' locks**: see "Scripts that keep to their
  keys" below.

- **Every other script is as before.** A script with no keys, or with a key
  that has no tag (other than those just named), runs alone and may touch
  what it likes. So do functions (`FCALL`), and scripts inside
  `MULTI`/`EXEC`.

- **Scripts that run alone and come while one is running are run right
  after it, on the same thread.** Once a script has been seen to be quick,
  the thread that runs it also runs the quick scripts that came meanwhile,
  one after another, in a run: the other commands are let in again once
  200 microseconds have passed since they were held back and the script
  then running has finished (a run is as long as its last script makes
  it), or once no script is left. Every other command waits once for a
  run, not once for each script in it, and each script is still alone: no
  command runs beside it or between two of them. The first script of a run
  makes its own checks (its routing, ACL, `BUSY`) before it holds the
  others back, as any script does; the scripts after it in the run make
  theirs with the others held back already, and a script that has to wait
  (for a slot handoff, or for a `MIGRATE` of its key) lets them in while
  it waits; a queued script that has to wait so is left to the
  script-runner thread, not run by a thread that serves other connections.
  A server with many such scripts beside plain commands (a lock's
  compare-and-delete, a rate limiter with no hash tag) answers the plain
  commands about as fast as with no scripts at all. The script-runner
  thread runs the ones left over when no script is running.

- **A command from a client waits for a script on its tag.** `GET
  {orders}:waiting` sent while a script on `orders` is running is answered
  when the script has finished; so is a command naming a key of any of the
  tags of a script of several. A key without a tag is waited for only while
  a script that keeps to its keys holds it (see "Scripts that keep to
  their keys").
  `MULTI`/`EXEC`, `DBSIZE`, `RANDOMKEY`, `FLUSHALL`, `FLUSHDB` and `SWAPDB`
  wait for every running script, and hold back every other command while
  they run; so do `FT.DROPINDEX … DD` and `DEBUG POPULATE`.

- **A command that reads keys it does not name waits for the scripts
  running beside others, and only for them.** `KEYS`, `SCAN`, `INFO` (with
  no section, or `keyspace`, `default`, `all` or `everything`),
  `MEMORY STATS`/`DOCTOR`, the searches of an index (`FT.SEARCH`,
  `FT.AGGREGATE`, `FT.HYBRID`, `FT.CURSOR`, `FT.PROFILE`, `FT.INFO`,
  `FT.TAGVALS`, `FT.SPELLCHECK`), `SORT` by a `BY` or `GET` pattern, the
  label queries of time series (`TS.MGET`, `TS.MRANGE`, `TS.MREVRANGE`,
  `TS.QUERYINDEX`, `TS.QUERYLABELS`) and `CLUSTER COUNTKEYSINSLOT`/
  `GETKEYSINSLOT`/`SLOT-STATS` wait for
  every script that is running beside others, and keep new ones from
  starting until they are done; they run beside every other command, and
  beside each other, as with `lua-parallel-scripts no`. So a reply of
  `KEYS`, or one page of `SCAN`, finds each script's keys as they were
  before it or as they are after it, never part-way through, as in Redis,
  where a script is one step. (Across the pages of a `SCAN`, a key a script
  made or removed meanwhile may or may not be returned, as in Redis.) A
  `KEYS` over millions of keys holds those scripts back for as long as it
  runs, and nothing else: a script waits for it asleep, as it waits for a
  script on its tag, and the thread it would run on goes on serving its
  other connections. A script that finds walk after walk under way (a loop
  of `SCAN`s, each starting before the last has ended) stops waiting
  asleep after three and holds the walks after it back, so it is not kept
  out. A script waits in place, holding its thread, when a walk started
  first or after three walks have started: a long `FT.AGGREGATE` with no
  timeout can therefore hold that thread for its whole run. A node that
  coordinates a search across a cluster holds these locks for its own part
  of the search, and not while it waits for the other masters.

### Using it

Give everything one script works on the same tag. For a job queue that is
one tag per queue; BullMQ takes it as the queue's prefix:

```js
new Queue("orders", { prefix: "{orders}" })
```

Queues with different tags then run on different cores.

A script that works on keys of several tags — a rate limiter that checks a
key's limit and its team's in one call — runs beside others too, as long
as every key it declares carries a tag:

```
EVALSHA <sha> 4 {api_key:k1}:window {api_key:k1}:requests {team:t1}:window {team:t1}:requests 1700000000 60
```

On a cluster, keys of several tags must still hash to one slot, as for
any command: tags of different slots are refused with `CROSSSLOT` first.

Several tags are locked in one fixed order (the order of the lock table,
as a client's command naming keys of several tags locks them), so two
scripts, or a script and a command, that need the same tags never wait for
each other in a cycle. Each tag is held for the whole script, and a
script's writes reach replicas and the AOF as one group while it holds
them: replicas and a replay of the AOF apply scripts in an order the
master could have run them one after another.

### Scripts that keep to their keys

With `lua-parallel-scripts yes` (the default), a script whose `KEYS` all
lack a hash tag runs beside others too, held to its keys as a tagged script
is held to its tags, when it is sent by `EVAL`
or `EVALSHA` (not their `_RO` forms) and its source shows that it keeps to
them. That is read from the script's text before it runs (once per thread
and script), and holds when:

- every `redis.call(...)` and `redis.pcall(...)` names its command with a
  string literal (`"GET"`, `'del'`), of the commands below, and gives each
  argument that command takes as a key written exactly as `KEYS[1]`,
  `KEYS[2]`, ...; `server.call(...)` and `server.pcall(...)` are read the
  same way, and a script that mixes the two is read as one;
- `redis` and `server` are used only for their functions (`redis.call`,
  `redis.sha1hex`, `server.log`, ...), never as a value or assigned to
  (`local s = server` and a local called `server` run alone);
- `KEYS` is used only as `KEYS[<number>]`, where it is read: never assigned,
  passed on (`unpack(KEYS)`), counted (`#KEYS`), iterated or shadowed;
- nothing that reaches the globals or functions another way is named:
  `_G`, `_ENV`, `getfenv`, `setfenv`, `loadstring`, `load`, `dofile`,
  `loadfile`, `rawset`, `rawget`, `setmetatable`, `getmetatable`, `debug`,
  `require`, `module`, `package`.

The commands, with their key the first argument: `GET`, `SET`, `SETNX`,
`SETEX`, `PSETEX`, `GETSET`, `GETDEL`, `GETEX`, `INCR`, `INCRBY`, `DECR`,
`DECRBY`, `INCRBYFLOAT`, `APPEND`, `STRLEN`, `GETRANGE`, `SETRANGE`, `TTL`,
`PTTL`, `EXPIRE`, `PEXPIRE`, `EXPIREAT`, `PEXPIREAT`, `EXPIRETIME`,
`PEXPIRETIME`, `PERSIST`, `TYPE`, `HGET`, `HSET`, `HSETNX`, `HMSET`, `HMGET`,
`HDEL`, `HEXISTS`, `HINCRBY`, `HINCRBYFLOAT`, `HGETALL`, `HKEYS`, `HVALS`,
`HLEN`, `HSTRLEN`, `LPUSH`, `RPUSH`, `LPUSHX`, `RPUSHX`, `LPOP`, `RPOP`,
`LLEN`, `LRANGE`, `LINDEX`, `LSET`, `LREM`, `LTRIM`, `LINSERT`, `LPOS`,
`SADD`, `SREM`, `SISMEMBER`, `SMISMEMBER`, `SMEMBERS`, `SCARD`, `SPOP`,
`SRANDMEMBER`, `ZADD`, `ZREM`, `ZSCORE`, `ZMSCORE`, `ZINCRBY`, `ZCARD`,
`ZCOUNT`, `ZRANGE`, `ZRANGEBYSCORE`, `ZREVRANGE`, `ZREVRANGEBYSCORE`,
`ZRANK`, `ZREVRANK`, `ZREMRANGEBYSCORE`, `ZREMRANGEBYRANK`, `ZPOPMIN`,
`ZPOPMAX`; and with every argument a key: `DEL`, `UNLINK`, `EXISTS`, `MGET`,
`TOUCH`.

A lock's release, as yii2-redis and many other clients send it, is such a
script:

```
EVAL "if redis.call(\"GET\",KEYS[1])==ARGV[1] then return redis.call(\"DEL\",KEYS[1]) else return 0 end" 1 <lock> <token>
```

A script that does anything else runs alone, exactly as before, and may
touch what it likes: one that builds a key (`KEYS[1] .. ':log'`), keeps one
in a local (`local key = KEYS[1]`), loops over `KEYS`, or names its command
with a variable. BullMQ's and Sidekiq's scripts are of that kind. Nothing a
script may do changes: the text is read only to decide where the script
runs, before it starts, never part-way through.

Such a script's keys are locked as tags are: each key stands for its own
tag. A command from a client on one of them waits for the script, as a
command on a script's tag does, and a script of the same key waits for it.
These locks are taken shared by everything but such a script: commands and
active expiry wait for a script on the key, not for each other. Eviction
and active expiry leave a key a script holds until the script is done;
eviction never leaves a key because a client's command is at it.

So that a command on a key without a tag finds it locked when it needs to,
commands lock keys without a tag too from the first run of such a script on:
every key a command names, tagged or not, wherever it comes among them
(`MGET a b {t}:c` locks `a`, `b` and the tag `t`). That run is alone, and it
switches the locks on with every other command held back; a command asks
whether to lock its keys only once it is in the command gate, so every
command after the switch finds it made. Until then a command on a key
without a tag makes one load more. Once no such script has run for a
minute, or once `lua-parallel-scripts` is set to `tags` or `no`, the locks
are let go of again, at a moment the command gate can be held alone and no
such script is running beside others: scripts on tagged keys running
beside others do not hold that back. A thread looks for that moment every
15 seconds. It gives up on the gate after a few milliseconds (2 ms of
trying, then at most the wait it is in and a last count of the gate's
slots: under 5 ms in all), and does not try while clients are paused
(`CLIENT PAUSE`) or a slot handoff holds writes, so it holds other commands
back for no longer than that. After a switch from `yes` to `tags` or `no`
made while such a script is running, the locks are let go of at that
thread's next look, or at the next script that runs alone. `INFO stats`
says whether the locks are taken (`untagged_key_locks:1`), how many times
they were switched on (`untagged_key_locks_on`) and off
(`untagged_key_locks_off`), and how many looks gave up on a busy gate
(`untagged_key_locks_off_later`; a look left out for a pause is not
counted).

#### What `yes` costs other commands

While keys without a tag are locked, a command on such keys takes their
locks, shared, as a command on a tagged key takes its tag's; with them not
locked it makes one load more, and counts within a few instructions of what
it did before #1049 (`scripts/perf/run.sh`). Measured on 2026-11-26 on the
machine of the table below (the server pinned to 4 vCPUs, `--threads 4`;
redis-benchmark on the other 4: 48 connections, pipelines of 16, random keys
of 100,000; commands a second by the server's own count over 6 s, the
median of 3 rounds with the servers in turn):

| commands a second | `GET` | `SET` | `MGET` of 10 | `MGET` of 100 | `MSET` of 10 |
|---|---:|---:|---:|---:|---:|
| before #1049 | 3.44M | 2.83M | 969k | 105k | 609k |
| `yes`, keys without a tag not locked | 3.36M | 2.81M | 973k | 105k | 611k |
| `yes`, keys without a tag locked | 3.09M | 2.67M | 900k | 107k | 588k |
| `tags` | 3.32M | 2.78M | 967k | 103k | 607k |

So the locks cost a pipelined `GET` about a tenth, a `SET` or an `MGET` of 10
6 to 7 %, for as long as they are on: from a script that keeps to its keys
until a minute after the last one. A server where such scripts never run,
or that runs with `tags`, never pays it.

In a build with Lua a command takes the lock of each tagged key it names
whatever `lua-parallel-scripts` says. The setting decides whether a script
may run beside others; a script that started by the setting before a
`CONFIG SET` finds the tags it holds locked all the same.

Measured on 2026-11-26 on an Azure `Standard_D8s_v5` (Intel Xeon Platinum
8370C; the server pinned to 4 vCPUs with `taskset`, `--threads 4`; Redis
8.12 and Valkey 8.1 with `--io-threads 4`; the load on the other 4): yii2-redis's
`Mutex` cycle, `SET <lock> <token> NX PX 30000` and then the release above
by `EVAL` with the script's text every time, 32 connections each on a lock
of its own, one command at a time per connection, 10 s, three runs each,
the servers in turn (median):

| | ops/s | `EVAL` p50 / p99 (µs) | `SET` p50 / p99 (µs) |
|---|---:|---:|---:|
| releases beside others (#1049) | 299,600 | 101 / 260 | 96 / 254 |
| releases alone (before #1049) | 163,700 | 198 / 421 | 180 / 386 |
| Redis 8.12 | 212,400 | 146 / 281 | 141 / 277 |
| Valkey 8.1 | 235,400 | 129 / 280 | 131 / 282 |

Run alone, each release held the other commands back around it, and the
four worker threads were 70 to 76 % busy; beside each other, they were at
99 %.

### Scripts on one key

Scripts that run beside others on the same key, or the same hash tag, run
one at a time, as on every engine. A script that finds another one
running on its key (or tag) is queued for the key, and the thread running
that script runs the queued ones after it, one after another in the order
they were queued, each as its own connection would have run it, and sends
each its reply. A command, or a script of several keys or tags, that
waits for the key goes before the scripts queued for it. A queued script
handed back without running (a slot handoff or a move of its key under
way, or `lua-parallel-scripts` switched since it was queued) is dispatched
again by its connection, and queues again behind the scripts queued
meanwhile if it finds the key's turn held. The thread that sent a script does not wait for the key on its own;
nothing is woken between two scripts on the key. A lock-release script
(`GET` then `DEL`) sent by many clients on one lock, or a queue's enqueue
script on one `{queue}` tag, runs at the rate one thread runs scripts.

The thread runs the queued scripts for 200 µs at most, as a run of scripts
that run alone does, its own connections waiting meanwhile. It stops
sooner, and hands the key's turn to the next queued script, which then
runs on its own connection's thread, when a command or a script of several
keys or tags waits for the key, when a walk of the keyspace (`KEYS`,
`SCAN`) or an `EXEC` waits for the scripts running beside others, and while
a slot handoff or a `MIGRATE` of keys is under way. A script of several
keys or tags waits for each of them on its connection. Queued
scripts are answered `BUSY` once a script has run longer than
`lua-time-limit`, as every other client's command is. `INFO stats` counts
the scripts run by the thread holding their key's turn
(`scripts_run_by_turn_holder`): with many clients on one key, nearly all of
them.

Measured on 2026-12-10 on an Azure `Standard_D8s_v5` (the server pinned to
CPUs 0-3 with `taskset`; Redis 8.10.2 with `--io-threads` of the same
number; the load on CPUs 4-7): the compare-and-delete release by `EVAL` and
by `EVALSHA` from 32 connections on one key (`redis-benchmark --threads 3`,
calls a second by the server's own count over 3 s), and an asynq-like
enqueue (`EXISTS`, `HSET`, `LPUSH` on keys of the tag `{default}`) and an
`INCRBY` + `EXPIRE` script on 100,000 keys, without and with a hash tag,
from 32 connections one call at a time (suite 63's
`lib/script_load.c`). Median of 3 rounds, the servers in turn:

| calls a second | master before #1167 | with #1167 | Redis 8.10.2 |
|---|---:|---:|---:|
| one key, `EVAL`, `--threads 4` | 162.6k | 187.9k | 212.3k |
| one key, `EVALSHA`, `--threads 4` | 166.7k | 193.6k | 222.6k |
| asynq enqueue, one tag, `--threads 4` | 99.8k | 107.7k | 132.9k |
| a key each, no tag, `--threads 4` | 231.3k | 230.5k | 185.4k |
| a key each, a tag each, `--threads 4` | 235.9k | 233.4k | 186.5k |
| one key, `EVAL`, `--threads 2` | 188.2k | 204.9k | 129.4k |
| one key, `EVALSHA`, `--threads 2` | 192.1k | 212.5k | 137.1k |
| asynq enqueue, one tag, `--threads 2` | 131.4k | 135.5k | 89.1k |

On one key with 4 threads on these 4 vCPUs the server is short of CPU:
each call still costs more CPU than one of Redis's, which runs every script
on its main thread and leaves the I/O to the others. With 2 threads it is
ahead of Redis. Suite 63 of `benchmarks/1.3.0`
keeps these rows.

### Connections of a busy tag

On io_uring each connection is served by one worker thread, the one with the
fewest connections when it was accepted. Scripts on one hash tag (or one
key) run one at a time whatever threads their connections are on, so with
those connections on several threads the tag's values go from one CPU's
cache to another's, and most replies are handed from the thread that ran the
script to the connection's own. And which connections will be busy is not known
when they are accepted: two busy queues can be on one thread while another
has nothing to do. Scripts that run alone run one at a time all together:
here they are as the scripts of one tag.

So, with `lua-connection-affinity yes` (the default), a tag whose scripts
take a tenth of a CPU or more is given a thread. If several connections send
them, that is the one with the fewest such tags, and the connections move
there. If one does, as with one BullMQ worker process for each queue, it is
the thread the connection is on.

And the busy tags are kept spread over the threads: when a thread with two or
more has little time left (it is busy for three quarters of it or more) and
another has a good deal less to do, or two busy tags fewer, for half a second,
one of them goes there with its connections. So eight busy queues end up two
on each of four threads, wherever their connections were accepted. A tag that
has gone from one thread to another stays for ten seconds at least, and twice
as long each time after.

A connection moves when

- its last 64 scripts were all on that tag, took 8 µs or more on average,
  and it sent little else meanwhile;
- each read of its socket brought two scripts or more, on average, or
  scripts that took 45 µs or more together;
- nothing of it is under way: every request that has arrived has been
  answered (a part of one that has not goes along); and
- it is in no transaction, watches no key, has no subscription, is not in
  `MONITOR`, has `CLIENT TRACKING` off and replies on.

BullMQ sends its scripts so: a worker with some concurrency, or a producer
that adds many jobs, has many under way on one connection. A connection that
sends a short script only when the one before it is answered stays where it
is: one thread would do the reads and writes of all of them one after the
other, and that takes longer than handing short scripts between threads does.
So does one that runs scripts of several tags in turn, or scripts shorter than
8 µs, or mostly plain commands.

A connection that has moved keeps everything else: its id, name, user,
database, protocol, flags and counters. It moves to another thread once in ten
seconds at most, and back from it once: when its last 512 scripts were short
and nearly all sent one at a time (unless it is the only one of its tag), or
when its tag is left to several threads.
Connections over TLS do not move. In a build without Lua, and on Tokio
(`--io-model tokio`), the setting does nothing.

A thread that spends two fifths of its time or more on other connections is
given no tag. A tag's connections go back to the threads they came from when
its thread has no time left and several would serve it better: when its
requests and replies are long to read and to write (11 µs a script or more,
as those of 30 KB are), or when other connections take every thread. The tag
is then left alone for ten seconds, and twice as long each time after. When
other connections come to crowd its thread and another has nothing to do, it
is given that one.

**What it costs beside plain commands.** Connections of plain commands on the
same thread as a busy tag wait for its scripts, and connections that were
accepted while a tag was on one thread are not moved when it leaves. On a
server that is kept busy by both, plain commands can be a few percent slower
with it. `lua-connection-affinity no`, in the configuration file, on the
command line or with `CONFIG SET`, leaves every connection on the thread that
accepted it: each one that has moved goes back when it has run its next
script. `INFO stats` counts the moves (`scripts_connections_moved`): where it
stays 0, the setting changes nothing.

### What to know

- A script that declares tagged keys and also uses a key outside their
  tags — a global counter, a lock under another name — will fail where it
  used to work. Either give that key one of the tags (or declare it), or
  declare a key without a tag so that the script runs alone. Up to 1.2.2 a
  script whose `KEYS` carried two different tags was not held to them; it
  is now.
- A key name a script builds while it runs is checked when the script uses
  it, not read from the script's text. One that keeps a tag of the
  script's `KEYS` is allowed (LiteLLM's limiter builds `<prefix>:requests`
  from its window key `{api_key:k1}:window`, and runs beside others). One
  that carries none of them is refused at that call, every time, by
  design: it is the cluster's rule for a key of another slot, and there is
  no setting that lets such a script run beside others. Declare that key
  in `KEYS`, give it one of the tags, or let the script run alone (a key
  without a tag in `KEYS`, or `lua-parallel-scripts no`).
- `SCRIPT KILL` stops every running script that has not yet written, not
  one of them: with several running there is no saying which was meant.
  It answers `UNKILLABLE` when every script running has written.
- Each thread that runs scripts this way keeps a Lua VM of its own. Scripts
  cannot leave anything behind in a VM, so this is not something a script
  can observe.
- Two tags can land on the same lock. They then wait for each other when
  they need not; nothing else follows from it.

### Seeing how scripts run

`INFO stats` counts every script run (`EVAL`, `EVALSHA`, their `_RO`
forms, `FCALL`, `FCALL_RO`) from a client, once, by how it was run, so
that a server running its scripts one at a time shows it without
`top -H`:

| Field | Counts a script that |
|---|---|
| `scripts_run_beside_others` | ran beside other commands, under its tags' locks (or its keys', for a script that keeps to its keys) |
| `scripts_run_alone_parallel_off` | ran alone because `lua-parallel-scripts` is `no` |
| `scripts_run_alone_in_transaction` | ran alone inside `MULTI`/`EXEC` |
| `scripts_run_alone_function` | ran alone because it is a function |
| `scripts_run_alone_no_keys` | ran alone because it has no `KEYS` |
| `scripts_run_alone_no_tag` | ran alone because a key of its `KEYS` has no hash tag, and it is not a script that keeps to its keys (or it is the run that switches on the locks of keys without a tag) |
| `scripts_run_alone_not_quick` | ran alone because it has not (or not yet) been seen to be quick |
| `scripts_handed_to_runner` | (alone, and quick) came while another script was running, and was run by the thread running that one, or by the script-runner thread |
| `scripts_offloaded_to_pool` | (not yet seen to be quick, or seen to be slow) was run on a thread of the blocking pool |
| `scripts_run_by_turn_holder` | (beside others, on one key or one tag) was queued for its key's turn and run by the thread holding it (see "Scripts on one key") |
| `scripts_connections_moved` | (not a script: a connection) was moved to the thread that serves its scripts' hash tag, or back (see "Connections of a busy tag") |
| `scripts_in_alone_runs` | (alone, and quick) took the gate in a run of such scripts, the other commands held back once for the run: counted per take, so a script sent back to wait (a slot handoff, a `MIGRATE` of its key) and run again counts twice |

`scripts_alone_runs` counts the runs: the times the other commands were
held back for one. `scripts_in_alone_runs` over `scripts_alone_runs` is how
many takes a run held, on average; a script alone in its run is a run of
one.

A script that runs alone is counted under the first reason in the table
that applies. The `scripts_run_*` counts, `scripts_run_by_turn_holder`
aside (a second view of `scripts_run_beside_others`), add up to the script calls that
reached the point of running: a script refused there (`BUSY`, `NOSCRIPT`,
`OOM`), or held back by a `CLIENT PAUSE` that started as it arrived and
then run, is counted each time it got that far. `scripts_handed_to_runner`
and `scripts_offloaded_to_pool` are a second view of the scripts counted as
run alone (a script in one of them is also in a `scripts_run_alone_*`
field): handed to the runner is a quick script that runs alone and came
while another script was running, run after it by the same thread or by the
script-runner thread; offloaded to the pool is one not yet
known to be quick, or demoted as slow.
Scripts applied by a replica from its master, or replayed from the AOF,
are not counted. `CONFIG RESETSTAT` sets them all to 0. A build without
Lua has none of these fields.
