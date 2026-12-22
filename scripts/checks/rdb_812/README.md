# Checks for reading Redis 8.12 data

Run by hand when the reading of Redis RDB files changes (#1108); they are not
part of CI because they need a Redis 8.12 server (`redis:8.12.2`, started with
`--enable-debug-command yes`) and the redis Python package.

- `make_fixture.py <redis-port> <out-dir>`: fills the server with what
  `tests/redis_8_12_rdb.rs` reads (roaring bitmaps of every container kind,
  template hashes, arrays, a key blessed `NO-EVICT`), saves it, and writes
  `redis-8.12.2.json` (Redis's replies to the bit commands, and `DUMP`
  payloads) into `<out-dir>`. Copy it, and the server's `dump.rdb` as
  `redis-8.12.2.rdb`, to `tests/fixtures`.
- `dataset.py <redis-port>`: fills the server with every type and encoding
  Redis 8.12 writes, larger than the fixture, and saves it.
- `compare.py <redis-port> <kividb-port>`: reads every key back from both,
  by type (a Redis bitmap by `DEBUG BITMAP-RAW` against `GET` on KiviDB,
  since `DEBUG DIGEST-VALUE` differs between the two), with expiry times.
  Start KiviDB on the file the server saved; each line starts `OK` or
  `DIFF`, and the last one counts the keys that differ.
