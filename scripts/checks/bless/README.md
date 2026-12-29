# Checks for BLESS

Run by hand when `BLESS` or the way the mark is kept changes; not part of CI
because it needs a Redis 8.12 server.

- `compare.py <redis-port> <kividb-port>`: one sequence of `BLESS` commands
  sent to Redis 8.12 and to KiviDB (every reply and error of `SET`, `CLEAR`,
  `GET` and `SCAN`, each type of value, the writes that keep the mark,
  `RENAME`, `RENAMENX`, `COPY`, `MOVE`, `SWAPDB`, `DUMP`/`RESTORE` within each
  server, deletes, expiry, a transaction), replies compared exactly. A whole
  `BLESS SCAN` is compared as the set of keys it gives, at several `COUNT`s,
  as the order of keys is each server's own. Also compared: the keyspace
  events of the same steps in order, `INFO` `blessed_keys`, `COMMAND
  GETKEYS` and the `bless` entries of each ACL category. Both servers must be
  empty and may be flushed. Prints each difference and a summary.

Eviction, replication and persistence are covered by `tests/bless.rs`.
