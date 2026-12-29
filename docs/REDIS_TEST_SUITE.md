# Redis's test suite against KiviDB

Redis ships its own test suite (`tests/unit/**` in its source tree, driven by
`./runtest`). CI runs it against every build of KiviDB as the
`redis-compat` job. This document is about how that job runs the suite, what 1.3.0 passes,
and what still fails.

## How the suite is run

One `./runtest` against one server cannot be read as a number for the whole
suite. `--timeout` is not a limit on a test: it is how long the runner waits
without *any* test finishing before it gives up on the whole run, and the
HyperLogLog fuzz tests take about 45 seconds of client-side Tcl each, so a
run with `--timeout 30` ends there, having run 11 of the suite's units. With
one server for the whole run, a test that fails half-way also leaves its state
behind (a `maxmemory` that was not reset, a client still blocked, a paused
server), and the units after it fail for that reason and not their own.

`scripts/redis_compat.sh` therefore runs the suite **one unit at a time, each
against a server started empty**, with a no-progress limit of five minutes
and a limit of fifteen on a unit as a whole. A unit that does not finish
costs itself. The script prints a line per unit, writes the table to the job's
summary page, and keeps every unit's log as an artifact.

It is a gate on what fails. `scripts/redis_compat_known_failures.txt` lists
the tests KiviDB is known to fail, by unit and name. A unit with any other
failure, or that ends early (an exception, a test that never finishes, the
unit's time running out, the server gone), is run once more, and fails the job
if it fails again: a failure that is real fails twice, a flaky one once. A
listed test that passes is printed as a notice, to be taken off the list.
`scripts/redis_compat_check.sh` decides; `scripts/redis_compat_check_test.sh`
tests it.

```
scripts/redis_compat.sh <kividb-binary> <redis-checkout> [<output-dir>]
```

Tests that cannot run against a server the suite did not start itself are
skipped by tag: `external:skip`, `needs:debug`, `needs:repl`, `needs:save`,
`needs:pfdebug`, `large-memory`, `cluster:skip`, `keysizes`. Most of the
suite's ninety files are replication, cluster and persistence tests of that
kind and contribute nothing either way.

## Where it stands

CI runs the suite of Redis 8.10.2, the release KiviDB reports itself as, on
every build; the job's summary has the current figures, and
`scripts/redis_compat_known_failures.txt` what fails today.

For 1.3.0 the suite ran on a `Standard_D4s_v5`, 41 units, against the published
1.3.0 full build and, in the same session, 1.2.2, with each I/O model forced
([benchmarks/1.3.0/REPORT.md](../benchmarks/1.3.0/REPORT.md), section 8, and
[release-checks/functional](../benchmarks/1.3.0/release-checks/functional/README.md)):

| run | passed | failed | units ended early |
|---|---:|---:|---:|
| 1.3.0, `io_uring` | 2,694 | 8 | 0 |
| 1.3.0, `tokio` | 2,696 | 6 | 0 |
| 1.2.2, `io_uring` | 2,698 | 5 | 0 |
| 1.2.2, `tokio` | 2,700 | 3 | 0 |

"Ended early" is a unit that stopped on an exception in the test code or a
test that never finished; the tests after that point in the unit did not run
and are counted nowhere. Every failure on 1.3.0 is an entry of
`scripts/redis_compat_known_failures.txt`: the script reports "No failures
outside" it on both runs.

## What still fails

Eight tests on `io_uring`, six on `tokio`, in six units. Each is on the list
for a reason:

| unit | tests | why |
|---|---:|---|
| `unit/type/hash` | 2 | `Hash ziplist of various encodings`, and the same with `sanitize dump`. The tests raise `hash-max-ziplist-value` to 1,000,000,000 and compare the order `HGETALL` gives a hash of 8 KB and 64 KB values with a listpack's. The limit here goes no higher than 64 bytes, so that hash is a `hashtable`, which has no order, as a Redis hashtable has none; the fields and values are right (the tests' own sorted comparison passes) |
| `unit/querybuf` | 2 | on **io_uring only** (see below); on `tokio` the whole unit passes |
| `unit/latency-monitor` | 1 | `LATENCY of expire events are correctly collected` expects expiring a set of 1,000,000 integers to take the expiry cycle over 20 ms. A large set's table keeps integers of up to seven digits in its slots, with no block to free each, so the set is freed in well under a millisecond and no `expire-cycle` event is recorded |
| `unit/hyperloglog` | 1 | `Corrupted dense HyperLogLogs are detected: Wrong length`. KiviDB writes every HyperLogLog dense (12,304 bytes); the test corrupts a sparse one |
| `unit/introspection-2` | 1 | `TTL, TYPE and EXISTS do not alter the last access time of a key`. `OBJECT IDLETIME` is 0 under `noeviction` unless `key-access-tracking yes` is set (off by default); the test passes with it on |
| `unit/scripting` | 1 | `Verify Lua performs GC correctly after script loading`. Lua 5.4 holds more memory than Redis's 5.1 after loading, and `used_memory_vm_functions` ends just over the test's limit |

### The query-buffer unit

On io_uring two tests fail here, and they have different causes; on Tokio
the whole unit passes. Neither failure is about query-buffer sizing: `qbuf`
and `qbuf-free` are reported truthfully, and a declared fat argument reserves
correctly.

**`query buffer resized correctly`** writes a partial command, lets the client
go idle, and waits on `[client_idle_sec test_client] >= 3` **and** a smaller
`qbuf`: the run of an idle client Redis measures with its client cron, and
the shrink it then performs. `CLIENT LIST` reports each client's real `idle=`
(the seconds since that connection last ran a command, on a monotonic clock;
inspecting a client does not reset it), so the first half of the wait is met
on both servers. The second half is where the two differ. **Tokio** keeps a
timer on the cancellable read and shrinks the idle private buffer from it:
this test passes there, and so does the whole unit. Under **io_uring** there
is no such timer: it cannot rebuild a buffer a read owns and will not cancel
the read to force one, so it reclaims an oversized private buffer at the
client's next read instead, and an idle client's `qbuf` never falls. The wait
on a smaller `qbuf` therefore times out: this is the io_uring tradeoff for not
racing the read, and it fails on io_uring alone.

**`query buffer resized correctly with fat argv`** sends the fat-argument
request on `$rd`, a separate `redis_client` connection, and runs `CLIENT LIST`
on `r`. It looks up the buffer with `client_query_buffer test_client`, which
takes the first `test_client` line from `CLIENT LIST`. The preceding test
fails *before* its `$rd close`, so its `test_client` connection is still
connected when this test runs, and its entry comes first.
`client_query_buffer` therefore reads that earlier connection's entry, whose
`qbuf`/`qbuf-free` never grew, and the fat-argv assertion fails. It follows
from the first test failing; it is not a same-connection protocol effect and
not evidence that fat-argument reservation is broken (an isolated probe, and
the in-tree Rust test, show the reservation working).

## Two connection loops

KiviDB has two connection loops: io_uring, the default on Linux, and tokio,
used everywhere else and wherever the kernel does not allow io_uring, which
includes a container started without `--privileged` or
`--security-opt seccomp=unconfined`. The server says which it is running
when it starts (`I/O model`), and falls back without complaint.

That matters for this suite. The two loops share the commands but not the
code around them, and on io_uring a connection stays on the thread that
accepted it, so two clients woken by one write really do run at once.
Differences between the loops show on one and not, or hardly ever, on the
other (the query-buffer unit above is one). Run the suite where io_uring is
allowed; CI's runners allow it.

## Running it locally

On Linux, with the server and `runtest` on the same machine:

```
git clone --depth 1 --branch 8.10.2 https://github.com/redis/redis.git /tmp/redis-tests
cargo build --release --features lua,tls
scripts/redis_compat.sh target/release/kividb /tmp/redis-tests /tmp/redis-compat
UNITS="unit/type/stream unit/geo" scripts/redis_compat.sh …   # some units only
```

Not from Windows or macOS through a container's network: every round trip
then costs milliseconds, and the fuzz tests — hundreds of thousands of
commands — take minutes or time out.

Reading a failure: `Expected 'X' to equal or match 'Y'` has the pattern the
test wanted first and what the server said second. `Expected 'A' to be equal
to 'B'` prints its arguments in the order the test passed them, and tests
pass them both ways round. Fix the first failure in a unit first; the ones
after it are often its consequences.
