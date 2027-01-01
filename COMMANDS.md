# KiviDB — Supported Commands

KiviDB implements a Redis-compatible command surface over the RESP protocol.
Commands are grouped by type. All commands are case-insensitive.

`HELP` lists the subcommands of `CLIENT`, `COMMAND`, `CONFIG`, `FUNCTION`,
`MEMORY`, `MODULE`, `OBJECT`, `PUBSUB`, `SCRIPT` and `SLOWLOG` (for example
`CLIENT HELP`).

Connect using any Redis-compatible client on port `6380` (default):
```bash
redis-cli -p 6380
```

---

## String commands

| Command | Syntax | Description |
|---------|--------|-------------|
| `SET` | `SET key value [NX \| XX \| IFEQ ifeq-value \| IFNE ifne-value \| IFDEQ ifdeq-digest \| IFDNE ifdne-digest] [GET] [EX seconds \| PX milliseconds \| EXAT unix-time-seconds \| PXAT unix-time-milliseconds \| KEEPTTL]` | Set a key to a string value; NX=only if absent, XX=only if present, IFEQ/IFNE=conditional on value match, IFDEQ/IFDNE=conditional on digest match, GET=return old value, EX/PX/EXAT/PXAT=set expiry, KEEPTTL=preserve existing expiry |
| `GET` | `GET key` | Get the value of a key |
| `GETDEL` | `GETDEL key` | Return the value and delete the key atomically |
| `GETSET` | `GETSET key value` | Return the old value and set a new one atomically |
| `GETEX` | `GETEX key [EX s \| PX ms \| EXAT ts \| PXAT ts \| PERSIST]` | Return the value and optionally modify its expiry |
| `GETRANGE` | `GETRANGE key start stop` | Return a byte substring using inclusive indices; negative indices count from the end |
| `SUBSTR` | `SUBSTR key start stop` | Alias for `GETRANGE` |
| `SETRANGE` | `SETRANGE key offset value` | Overwrite bytes at offset; zero-pads if key is shorter than offset |
| `SETEX` | `SETEX key seconds value` | Set a key with a TTL in seconds |
| `PSETEX` | `PSETEX key milliseconds value` | Set a key with a TTL in milliseconds |
| `SETNX` | `SETNX key value` | Set only if the key does not exist; returns 1 if set, 0 if skipped |
| `APPEND` | `APPEND key value` | Append bytes to an existing value; creates the key if absent; returns new length |
| `STRLEN` | `STRLEN key` | Return the byte length of a string value; 0 for missing keys |
| `INCR` | `INCR key` | Increment an integer value by 1; starts from 0 if key is absent |
| `INCRBY` | `INCRBY key increment` | Increment by an integer delta; negative delta decrements |
| `INCRBYFLOAT` | `INCRBYFLOAT key increment` | Increment by a float; result stored as string with trailing zeros trimmed. An increment and a value may be past the range of a double (`1e400`), as in Redis on x86-64; one that is infinite or NaN is an error |
| `INCREX` | `INCREX key [BYFLOAT increment \| BYINT increment] [LBOUND lower] [UBOUND upper] [SATURATE] [EX seconds \| PX milliseconds \| EXAT unix-time-seconds \| PXAT unix-time-milliseconds \| PERSIST] [ENX]` | Atomic increment with bounds and expiry. Replies `[new_value, actual_increment]`; `actual_increment` is 0 when a bound violation skipped the operation. SATURATE caps at the bound instead of skipping; ENX sets the TTL only if the key has none |
| `DECR` | `DECR key` | Decrement an integer value by 1 |
| `DECRBY` | `DECRBY key decrement` | Decrement by an integer delta |
| `MSET` | `MSET key value [key value ...]` | Set multiple key-value pairs; always succeeds |
| `MSETNX` | `MSETNX key value [key value ...]` | Set multiple pairs only if none of the keys exist; returns 1 or 0 |
| `MGET` | `MGET key [key ...]` | Return values for multiple keys; nil for missing or wrong-type keys |
| `LCS` | `LCS key1 key2 [LEN] [IDX] [MINMATCHLEN n] [WITHMATCHLEN]` | Find the longest common subsequence; LEN=return length only, IDX=return match positions, MINMATCHLEN=filter short matches, WITHMATCHLEN=include match lengths in IDX output |
| `DIGEST` | `DIGEST key` | Return the digest that `IFDEQ` / `IFDNE` compare against: the XXH3 64-bit hash of the string value, as 16 hex digits (the same value Redis returns); nil for a missing key |
| `DELEX` | `DELEX key [IFEQ val \| IFNE val \| IFDEQ digest \| IFDNE digest]` | Delete a key, optionally only if its string value (or digest) matches; the comparison and the deletion are one atomic step. Returns 1 if deleted, 0 if the key is missing or the condition is not met. Without a condition it deletes a key of any type |
| `MSETEX` | `MSETEX numkeys key value [key value ...] [NX \| XX] [EX seconds \| PX milliseconds \| EXAT unix-time-seconds \| PXAT unix-time-milliseconds \| KEEPTTL]` | Atomically set multiple key-value pairs with a shared expiry; NX/XX guard whether keys must be absent or present |

---

## Generic commands

Generic commands operate on keys regardless of their type. All key existence
checks respect lazy expiry — an expired key is treated as absent.

### Existence and deletion

| Command | Syntax | Description |
|---------|--------|-------------|
| `DEL` | `DEL key [key ...]` | Delete one or more keys; returns count of keys actually removed; ignores missing keys |
| `EXISTS` | `EXISTS key [key ...]` | Count how many of the given keys exist; the same key repeated counts multiple times |
| `UNLINK` | `UNLINK key [key ...]` | Alias for `DEL` — accepted for Redis compatibility |
| `TYPE` | `TYPE key` | Return the data type of a key: `string`, `list`, `set`, `zset`, `hash`, `stream`, `ReJSON-RL`, or `none` if missing/expired |
| `TOUCH` | `TOUCH key [key ...]` | Returns the count of keys that exist; expired keys count as absent; does not modify LRU |

### Serialization

| Command | Syntax | Description |
|---------|--------|-------------|
| `DUMP` | `DUMP key` | Serialize the value at key to a binary string in KiviDB's snapshot format with a 10-byte CRC64 envelope; returns nil if the key does not exist or has expired; TimeSeries, VectorSet and t-digest payloads are KiviDB's own: they restore on KiviDB nodes, not on Redis; Bloom filters, Cuckoo filters, Count-min sketches and Top-K sketches are written in Redis's format, which Redis restores |
| `RESTORE` | `RESTORE key ttl serialized-value [REPLACE] [ABSTTL] [IDLETIME seconds] [FREQ frequency]` | Deserialize a value from a `DUMP` payload and store it at key; ttl is in milliseconds (0 = no expiry); `REPLACE` overwrites an existing key; `ABSTTL` treats ttl as a Unix timestamp in milliseconds; returns `BUSYKEY` error if key exists without `REPLACE`. Takes payloads written by Redis up to 8.12 (RDB version 17), each encoding included: a set keeps each member's time to live, a roaring bitmap becomes a string with the same bits (refused, no key made, when longer than 512 MiB), a template hash a plain hash. A Count-min sketch made with 8.12's `CELL_SIZE` is read when its counters are 4 bytes (the default). A payload of a newer RDB version is refused, naming its version. `MIGRATE` takes the same payloads |

### Sorting

| Command | Syntax | Description |
|---------|--------|-------------|
| `SORT` | `SORT key [BY pattern] [LIMIT offset count] [GET pattern [...]] [ASC\|DESC] [ALPHA] [STORE destination]` | Sort the elements of a list, set, or sorted set; numeric sort by default; `ALPHA` for lexicographic; `LIMIT` for pagination; `STORE` writes result as a List and returns count; `BY pattern` sorts by external string key or hash field (`hash_*->field`); `GET pattern` returns external values instead of elements; `GET #` returns the element itself |
| `SORT_RO` | `SORT_RO key [BY pattern] [LIMIT offset count] [GET pattern [...]] [ASC\|DESC] [ALPHA]` | Read-only variant of `SORT`; identical except `STORE` is rejected |

### Expiry — set and query

| Command | Syntax | Description |
|---------|--------|-------------|
| `EXPIRE` | `EXPIRE key seconds [NX \| XX \| GT \| LT]` | Set a TTL in seconds; returns 1 if set, 0 if key missing or condition not met; `NX`=only if no TTL exists, `XX`=only if TTL exists, `GT`=only if new TTL is greater than current, `LT`=only if new TTL is less than current; a key with no expiry counts as never expiring, as in Redis: `GT` does not set it, `LT` does |
| `PEXPIRE` | `PEXPIRE key milliseconds [NX \| XX \| GT \| LT]` | Set a TTL in milliseconds; same NX/XX/GT/LT conditions as `EXPIRE` |
| `EXPIREAT` | `EXPIREAT key unix-time-seconds [NX \| XX \| GT \| LT]` | Set expiry as an absolute Unix timestamp in seconds; a past timestamp expires the key immediately; same NX/XX/GT/LT conditions |
| `PEXPIREAT` | `PEXPIREAT key unix-time-milliseconds [NX \| XX \| GT \| LT]` | Set expiry as an absolute Unix timestamp in milliseconds; same NX/XX/GT/LT conditions |
| `PERSIST` | `PERSIST key` | Remove the TTL from a key; returns 1 if a TTL was removed, 0 if key had no TTL or does not exist |
| `TTL` | `TTL key` | Remaining TTL in seconds; `-1` = no expiry, `-2` = key not found or expired |
| `PTTL` | `PTTL key` | Remaining TTL in milliseconds; `-1` = no expiry, `-2` = key not found or expired |
| `EXPIRETIME` | `EXPIRETIME key` | Absolute Unix expiry timestamp in seconds; `-1` = no expiry, `-2` = key not found or expired |
| `PEXPIRETIME` | `PEXPIRETIME key` | Absolute Unix expiry timestamp in milliseconds; `-1` = no expiry, `-2` = key not found or expired |

### Key iteration

| Command | Syntax | Description |
|---------|--------|-------------|
| `KEYS` | `KEYS pattern` | Return all keys matching a glob pattern; O(N) over the full keyspace — avoid in production hot paths. Other commands do not wait for it: past 65,536 keys it runs on a thread of its own, and it lets a write that waits for a shard in between parts of the shard. So unlike Redis's it is not the keyspace at one instant: a key there, unchanged, for the whole command is listed, no key is listed twice, and a key written or deleted meanwhile may be listed or not. Inside `MULTI`/`EXEC` or a script it runs where it is called, on the thread of the connection or script. A write to a shard being walked waits at most for one part of 4,096 buckets of it, or for the whole shard when its table is resized during the walk |
| `SCAN` | `SCAN cursor [MATCH pattern] [COUNT count] [TYPE type]` | Cursor-based incremental key iteration; cursor `0` starts and ends a full cycle; `MATCH` filters by glob pattern (Redis's matching rules); `COUNT` is a hint for page size (default 10); `TYPE` returns only keys of that type; returns `[next-cursor, [keys...]]`. A cursor is a position in a stable order of key hashes, so a key present for the whole scan is returned whatever is added or removed meanwhile. Cursors from 1.0.4 or earlier are not valid |

### Key introspection

| Command | Syntax | Description |
|---------|--------|-------------|
| `OBJECT ENCODING` | `OBJECT ENCODING key` | The encoding Redis would use for the value, from its size and the `*-max-listpack-*` / `set-max-intset-entries` settings: `int`, `embstr` or `raw` for strings; `listpack` or `quicklist` for lists; `listpack`, `intset` or `hashtable` for sets; `listpack` or `hashtable` for hashes; `listpack` or `skiplist` for sorted sets; `stream`. For a set it is the form KiviDB keeps it in: `intset` for a sorted array of integers (up to `set-max-intset-entries` members, all canonical integers), `listpack` for one block of members (up to `set-max-listpack-entries` members of up to `set-max-listpack-value` bytes), `hashtable` for a table; a set goes from one to the next as members come and never back, as in Redis. For a hash too: `listpack` for one block of fields and values (up to `hash-max-listpack-entries` fields, no field or value longer than `hash-max-listpack-value` bytes), `listpackex` for such a block when a field has a TTL, `hashtable` for a table; never back. For a list too: `listpack` while its elements fit one chunk (up to 64 elements, none longer than 1,024 bytes), `quicklist` for several chunks or once an element longer than 1,024 bytes has made the list keep its elements apart; Redis decides by `list-max-listpack-size` (8 kB) instead, see [COMPATIBILITY](docs/COMPATIBILITY.md). For a sorted set too: `listpack` for one block of members and scores (up to `zset-max-listpack-entries` members of up to `zset-max-listpack-value` bytes), `skiplist` for a table and a tree; never back. KiviDB keeps every other type one way internally; for those the name is for clients and tests that look at it |
| `OBJECT IDLETIME` | `OBJECT IDLETIME key` | Seconds since the key was last read or written, while an LRU or LRM `maxmemory-policy` is selected; an error under an LFU policy, as in Redis. `0` under the policies that do not go by use (`noeviction`, the random ones, `volatile-ttl`): keys are not watched then |
| `OBJECT FREQ` | `OBJECT FREQ key` | The key's logarithmic use count (Redis's LFU counter, with `lfu-log-factor` and `lfu-decay-time`) while an LFU `maxmemory-policy` is selected; an error otherwise, as in Redis |
| `OBJECT REFCOUNT` | `OBJECT REFCOUNT key` | Returns `1` — semantically correct since every value is behind a single `Arc`; returns nil for missing or expired keys |
| `OBJECT HELP` | `OBJECT HELP` | List the `OBJECT` subcommands |

### Key management

| Command | Syntax | Description |
|---------|--------|-------------|
| `RENAME` | `RENAME source destination` | Rename a key; overwrites destination if it exists; returns `ERR` if source does not exist; preserves TTL |
| `RENAMENX` | `RENAMENX source destination` | Rename only if destination does not exist; returns 1 if renamed, 0 if destination exists |
| `COPY` | `COPY source destination [DB destination-db] [REPLACE]` | Copy the value of source to destination without deleting source; `REPLACE` overwrites destination if it exists; `DB` copies to a different database; returns 1 if copied, 0 if skipped |
| `MOVE` | `MOVE key db` | Move a key to another database; returns 1 if moved, 0 if key missing or already exists in target db |
| `SWAPDB` | `SWAPDB db1 db2` | Atomically swap the contents of two databases; all keys and expiries are exchanged |
| `RANDOMKEY` | `RANDOMKEY` | Return a random key from the current database; nil if the database is empty |
| `BLESS SET` | `BLESS SET key NO-EVICT` | Keep the key out of eviction (Redis 8.12): no `maxmemory-policy` evicts it. Returns 1 if the key was not marked, 0 if it was; `ERR no such key` if it does not exist. The mark stays while the key is written over, renamed, copied (`COPY` gives the copy the source's mark), moved or swapped; it goes with the key. `DUMP` does not carry it. When only marked keys are left to evict, writes go on until memory use is a quarter over `maxmemory`, then are refused with `OOM` |
| `BLESS CLEAR` | `BLESS CLEAR key NO-EVICT` | Let the key be evicted again; returns 1 if it was marked, 0 if not. Runs over `maxmemory`, as in Redis (`BLESS SET` is refused there with `OOM`) |
| `BLESS GET` | `BLESS GET key` | The key's marks: `[]` or `[NO-EVICT]`; `ERR no such key` if it does not exist |
| `BLESS SCAN` | `BLESS SCAN cursor NO-EVICT [COUNT count]` | The marked keys of the current database, `COUNT` (default 1024) at a time, as `SCAN` pages; a whole scan returns every key that is marked throughout it. In cluster mode, only the keys of the slots the node serves |

---

## List commands

| Command | Syntax | Description |
|---------|--------|-------------|
| `LPUSH` | `LPUSH key value [value ...]` | Prepend one or more values; returns new length |
| `RPUSH` | `RPUSH key value [value ...]` | Append one or more values; returns new length |
| `LPUSHX` | `LPUSHX key value [value ...]` | Prepend only if key exists; returns new length or 0 |
| `RPUSHX` | `RPUSHX key value [value ...]` | Append only if key exists; returns new length or 0 |
| `LPOP` | `LPOP key [count]` | Remove and return the first element; with count returns an array of up to count elements |
| `RPOP` | `RPOP key [count]` | Remove and return the last element; with count returns an array of up to count elements |
| `LLEN` | `LLEN key` | Return the number of elements |
| `LRANGE` | `LRANGE key start stop` | Return a range of elements; negative indices count from the end |
| `LINDEX` | `LINDEX key index` | Return the element at an index |
| `LSET` | `LSET key index element` | Set the element at an index |
| `LINSERT` | `LINSERT key BEFORE\|AFTER pivot element` | Insert an element before or after a pivot value |
| `LPOS` | `LPOS key element [RANK rank] [COUNT num-matches] [MAXLEN len]` | Return the index of matching elements; RANK skips the first n-1 matches (negative=scan from tail), COUNT=number of matches to return (0=all), MAXLEN=limit scan length |
| `LREM` | `LREM key count element` | Remove occurrences of element; count > 0 from head, < 0 from tail, 0 = all |
| `LTRIM` | `LTRIM key start stop` | Trim a list in-place to the specified inclusive range |
| `LMOVE` | `LMOVE source destination LEFT\|RIGHT LEFT\|RIGHT` | Pop from one end of source and push to one end of destination |
| `RPOPLPUSH` | `RPOPLPUSH source destination` | Pop from tail of source, push to head of destination; deprecated alias for LMOVE |
| `LMPOP` | `LMPOP numkeys key [key ...] LEFT\|RIGHT [COUNT count]` | Pop one or more elements from the first non-empty list |
| `BLPOP` | `BLPOP key [key ...] timeout` | Blocking pop from head; unblocks when an element is available or timeout expires |
| `BRPOP` | `BRPOP key [key ...] timeout` | Blocking pop from tail; unblocks when an element is available or timeout expires |
| `BLMOVE` | `BLMOVE source destination LEFT\|RIGHT LEFT\|RIGHT timeout` | Blocking LMOVE; blocks until source has an element |
| `BLMPOP` | `BLMPOP timeout numkeys key [key ...] LEFT\|RIGHT [COUNT count]` | Blocking LMPOP; blocks until any key has an element |
| `BRPOPLPUSH` | `BRPOPLPUSH source destination timeout` | Blocking RPOPLPUSH; deprecated, use BLMOVE instead |
| `LMOVEM` | `LMOVEM source destination LEFT\|RIGHT LEFT\|RIGHT [<COUNT count \| EXACTLY count> <OBO \| BULK>]` | Move several elements between lists in one atomic step (Redis 8.10); one element if no count is given. `COUNT` moves up to that many; `EXACTLY` moves that many or nothing (nil). `OBO` moves them one by one, as repeated `LMOVE` would; `BULK` moves them as a block, keeping their order. Returns the moved elements |
| `BLMOVEM` | `BLMOVEM source destination LEFT\|RIGHT LEFT\|RIGHT timeout [<COUNT count \| EXACTLY count> <OBO \| BULK>]` | Blocking `LMOVEM`: waits until the source has an element — or, with `EXACTLY`, enough of them |

Notes:

- The command that removes the last element of a list removes the key, as in Redis. The same holds for sets, sorted sets, hashes and vector sets; an empty stream stays.
- Clients blocked on the same key are served in the order they blocked. A blocked client is woken when the key is written by any command — a push, but also `RENAME`, `COPY`, `RESTORE`, `SORT … STORE`, a script or a transaction — and then takes the element its own command asks for (the head for `BLPOP`, the tail for `BRPOP`, `COUNT` of them for `BLMPOP`).

---

## Array commands (AR*)

Sparse, index-addressed collections of string values with an insert cursor. Reported as type `array` by the `TYPE` command. Introduced in Redis 8.8.

`ARCOUNT` is the number of non-empty elements; `ARLEN` is the highest occupied index **+ 1**. A lone element at index 5 gives `ARLEN` 6 and `ARCOUNT` 1.

| Command | Syntax | Description |
|---------|--------|-------------|
| `ARSET` | `ARSET key index value [value ...]` | Set one or more contiguous values starting at `index`; returns the number of previously-empty slots filled |
| `ARMSET` | `ARMSET key index value [index value ...]` | Set multiple index-value pairs, non-contiguous and in any order; returns the number of previously-empty slots filled |
| `ARGET` | `ARGET key index` | Get the value at an index, or nil |
| `ARMGET` | `ARMGET key index [index ...]` | Get values at multiple indices; order is preserved and empty slots return nil |
| `ARGETRANGE` | `ARGETRANGE key start end` | Get every slot in the range including nils for empty ones; `start > end` returns the range in reverse. Spans wider than 1,000,000 indices are rejected — use `ARSCAN` |
| `ARDEL` | `ARDEL key index [index ...]` | Delete elements at the given indices; returns the number actually removed |
| `ARDELRANGE` | `ARDELRANGE key start end [start end ...]` | Delete elements in one or more inclusive ranges; overlapping ranges count each element once |
| `ARLEN` | `ARLEN key` | Highest occupied index + 1, or 0 |
| `ARCOUNT` | `ARCOUNT key` | Number of non-empty elements, or 0 |
| `ARINSERT` | `ARINSERT key value [value ...]` | Insert at the cursor, advancing it once per value; returns the last index written |
| `ARRING` | `ARRING key size value [value ...]` | Insert into a ring buffer of `size`, wrapping at `size` so newer values overwrite older ones; shrinking `size` truncates. Returns the last index written |
| `ARNEXT` | `ARNEXT key` | The index the next `ARINSERT` would use; 0 for a missing key, nil when the cursor is exhausted |
| `ARSEEK` | `ARSEEK key index` | Move the insert cursor; returns 1 if set, 0 if the key does not exist. Does **not** create the key |
| `ARSCAN` | `ARSCAN key start end [LIMIT limit]` | Iterate existing elements in a range, skipping empty slots. Returns an array of `[idx, val]` pairs, as Redis 8.8 does; `start > end` iterates in reverse |
| `ARGREP` | `ARGREP key start end <EXACT string \| MATCH string \| GLOB pattern \| RE pattern [...]> [AND \| OR \| LIMIT limit \| WITHVALUES \| NOCASE ...]` | Search elements by textual predicate. `start`/`end` accept `-` (first index) and `+` (last). Multiple predicates combine with OR by default. `WITHVALUES` returns an array of `[idx, val]` pairs, as Redis 8.8 does, and without it an array of indices |
| `AROP` | `AROP key start end <SUM \| MIN \| MAX \| AND \| OR \| XOR \| MATCH value \| USED>` | Aggregate over non-empty elements in a range. SUM/MIN/MAX return bulk strings and reply nil when the range holds no numeric elements; AND/OR/XOR/MATCH/USED return integers |
| `ARLASTITEMS` | `ARLASTITEMS key count [REV]` | The most recently inserted elements, oldest-first by default, newest-first with `REV`. Wraps within the window for ring buffers |
| `ARINFO` | `ARINFO key [FULL]` | Array metadata: `count`, `len`, `next-insert-index`, `slices`, `directory-size`, `super-dir-entries`, `slice-size`, as in Redis 8.8. `FULL` adds per-slice statistics. RESP2 returns a flat array, RESP3 a map |

Notes:

- Indices are zero-based and **non-negative** — negative indices are rejected, not treated as end-relative.
- Arrays are sparse: `ARSET k 1000000 v` stores one element, not a million.
- KiviDB stores arrays as a sparse map rather than Redis's slice directory, so `ARINFO`'s slice-shaped fields are derived from 4096-wide index buckets. See [`docs/REDIS_8_8_COMMANDS.md`](docs/REDIS_8_8_COMMANDS.md).

---

## Set commands

Set values are unordered collections of unique byte strings, reported as type `set` by the `TYPE` command.

| Command | Syntax | Description |
|---------|--------|-------------|
| `SADD` | `SADD key member [member ...]` | Add one or more members; returns count of new members added |
| `SCARD` | `SCARD key` | Return the number of members; 0 if key missing |
| `SISMEMBER` | `SISMEMBER key member` | Return 1 if member exists, 0 otherwise |
| `SMISMEMBER` | `SMISMEMBER key member [member ...]` | Return an array of 1/0 for each member |
| `SMEMBERS` | `SMEMBERS key` | Return all members; order is not guaranteed |
| `SREM` | `SREM key member [member ...]` | Remove one or more members; returns count actually removed |
| `SPOP` | `SPOP key [count]` | Remove and return one or more random members |
| `SRANDMEMBER` | `SRANDMEMBER key [count]` | Return random members without removing; negative count allows repeats |
| `SMOVE` | `SMOVE source destination member` | Move a member from source to destination atomically; returns 1 if moved, 0 if not found |
| `SDIFF` | `SDIFF key [key ...]` | Return members in the first set not present in any subsequent set. As for `SINTER` and `SUNION`, a key that does not exist is an empty set and a key of another type is a `WRONGTYPE` error |
| `SDIFFSTORE` | `SDIFFSTORE destination key [key ...]` | Store the diff result in destination, replacing whatever was there (and its TTL); returns count of members stored. An empty result leaves no destination key — likewise for `SINTERSTORE` and `SUNIONSTORE` |
| `SINTER` | `SINTER key [key ...]` | Return members present in all given sets |
| `SINTERSTORE` | `SINTERSTORE destination key [key ...]` | Store the intersection in destination; returns count of members stored |
| `SINTERCARD` | `SINTERCARD numkeys key [key ...] [LIMIT limit]` | Return the cardinality of the intersection; LIMIT caps the count |
| `SUNION` | `SUNION key [key ...]` | Return all members from all given sets combined |
| `SUNIONSTORE` | `SUNIONSTORE destination key [key ...]` | Store the union in destination; returns count of members stored |
| `SSCAN` | `SSCAN key cursor [MATCH pattern] [COUNT count]` | Incrementally iterate members; cursor 0 begins and ends a full iteration. Cursors are stable positions, as for `SCAN`. A set kept as an `intset` or a `listpack` (see `OBJECT ENCODING`) comes back whole in one reply, with cursor 0, whatever `COUNT` says, as in Redis |
| `SUNIONCARD` | `SUNIONCARD numkeys key [key ...] [APPROX] [LIMIT limit]` | Return the cardinality of the union without building it for the client (Redis 8.10); `LIMIT` stops counting once it is reached. `APPROX` is accepted; the count returned is exact |
| `SDIFFCARD` | `SDIFFCARD numkeys key [key ...] [LIMIT limit]` | Return the cardinality of the difference between the first set and the others (Redis 8.10) |
| `SEXPIRE` | `SEXPIRE key seconds [NX \| XX \| GT \| LT] MEMBERS nummembers member [member ...]` | Set a TTL on each member (Redis 8.12); per-member returns: `-2`=no such member, `0`=condition not met, `1`=TTL set, `2`=member removed (a TTL of 0, or a time already past) |
| `SPEXPIRE` | `SPEXPIRE key milliseconds [NX \| XX \| GT \| LT] MEMBERS nummembers member [member ...]` | As `SEXPIRE`, in milliseconds |
| `SEXPIREAT` | `SEXPIREAT key unix-time-seconds [NX \| XX \| GT \| LT] MEMBERS nummembers member [member ...]` | As `SEXPIRE`, at an absolute Unix time in seconds |
| `SPEXPIREAT` | `SPEXPIREAT key unix-time-milliseconds [NX \| XX \| GT \| LT] MEMBERS nummembers member [member ...]` | As `SEXPIRE`, at an absolute Unix time in milliseconds |
| `STTL` | `STTL key MEMBERS nummembers member [member ...]` | Remaining TTL of each member in seconds (Redis 8.12); `-2`=no such member, `-1`=no TTL |
| `SPTTL` | `SPTTL key MEMBERS nummembers member [member ...]` | As `STTL`, in milliseconds |
| `SEXPIRETIME` | `SEXPIRETIME key MEMBERS nummembers member [member ...]` | Absolute Unix time in seconds at which each member expires; `-2`=no such member, `-1`=no TTL |
| `SPEXPIRETIME` | `SPEXPIRETIME key MEMBERS nummembers member [member ...]` | As `SEXPIRETIME`, in milliseconds |
| `SPERSIST` | `SPERSIST key MEMBERS nummembers member [member ...]` | Remove each member's TTL; `-2`=no such member, `-1`=no TTL, `1`=TTL removed |
| `SADDEX` | `SADDEX key [MNX \| MXX] [EX seconds \| PX milliseconds \| EXAT unix-time-seconds \| PXAT unix-time-milliseconds \| KEEPTTL] MEMBERS nummembers member [member ...]` | Add members and set, keep (`KEEPTTL`) or remove (no option) their TTLs (Redis 8.12). `MNX` adds only if no member is present, `MXX` only if every one is. Returns 1 if the set changed, else 0 |

Set members can have their own TTLs (Redis 8.12). A member past its time is gone for every read; a master removes it, with a `sexpired` keyspace event, and the set with its last member (`del`). The flags `S`, `T`, `I` and `V` of `notify-keyspace-events` name the members in the events of these commands and of the expiry, in the channels hash fields have (see [Hash commands](#hash-commands)); `SADD`, `SREM`, `SPOP` and `SMOVE` name none, as in Redis. `SUNIONSTORE` keeps the latest TTL of a member, `SINTERSTORE` the earliest, `SDIFFSTORE` the first set's, and `SMOVE` takes the member's TTL along. `OBJECT ENCODING` says `listpackex` for a small set with member TTLs.

---

## Hash commands

| Command | Syntax | Description |
|---------|--------|-------------|
| `HSET` | `HSET key field value [field value ...]` | Set one or more fields; returns count of fields added |
| `HGET` | `HGET key field` | Return the value of a field; nil if field or key missing |
| `HMSET` | `HMSET key field value [field value ...]` | Deprecated alias for `HSET`; always returns OK |
| `HMGET` | `HMGET key field [field ...]` | Return values for multiple fields; nil for missing fields |
| `HGETALL` | `HGETALL key` | Return all fields and values as alternating field, value, field, value... |
| `HDEL` | `HDEL key field [field ...]` | Delete one or more fields; returns count removed |
| `HEXISTS` | `HEXISTS key field` | Returns 1 if field exists, 0 otherwise |
| `HLEN` | `HLEN key` | Return the number of fields |
| `HKEYS` | `HKEYS key` | Return all field names |
| `HVALS` | `HVALS key` | Return all field values |
| `HINCRBY` | `HINCRBY key field increment` | Increment an integer field; initialises to 0 if absent |
| `HINCRBYFLOAT` | `HINCRBYFLOAT key field increment` | Increment a float field; initialises to 0 if absent |
| `HSETNX` | `HSETNX key field value` | Set a field only if it does not already exist; returns 1 if set |
| `HRANDFIELD` | `HRANDFIELD key [count [WITHVALUES]]` | Return random field(s); negative count allows repeats; a count of the size or more returns all fields, in `HGETALL` order. Reads the fields it picks: O(count) |
| `HSCAN` | `HSCAN key cursor [MATCH pattern] [COUNT count] [NOVALUES]` | Incrementally iterate fields and values; `NOVALUES` returns field names only. Cursors are stable positions, as for `SCAN`. A hash kept as a `listpack` or `listpackex` (see `OBJECT ENCODING`) comes back whole in one reply, in the order its fields were set, with cursor 0, whatever `COUNT` says, as in Redis |
| `HEXPIRE` | `HEXPIRE key seconds [NX \| XX \| GT \| LT] FIELDS numfields field [field ...]` | Set per-field TTLs in seconds; per-field returns: `-2`=no such field, `0`=condition not met, `1`=TTL set, `2`=field deleted (past time) |
| `HPEXPIRE` | `HPEXPIRE key milliseconds [NX \| XX \| GT \| LT] FIELDS numfields field [field ...]` | Same as `HEXPIRE` but TTL in milliseconds |
| `HEXPIREAT` | `HEXPIREAT key unix-time-seconds [NX \| XX \| GT \| LT] FIELDS numfields field [field ...]` | Set per-field expiry as an absolute Unix timestamp in seconds; a past timestamp deletes the field immediately and returns `2` |
| `HPEXPIREAT` | `HPEXPIREAT key unix-time-milliseconds [NX \| XX \| GT \| LT] FIELDS numfields field [field ...]` | Same as `HEXPIREAT` but the timestamp is in milliseconds |
| `HTTL` | `HTTL key FIELDS numfields field [field ...]` | Per-field remaining TTL in seconds; per-field returns: `-2`=no such field, `-1`=field has no TTL, otherwise remaining seconds |
| `HPTTL` | `HPTTL key FIELDS numfields field [field ...]` | Same as `HTTL` but in milliseconds |
| `HEXPIRETIME` | `HEXPIRETIME key FIELDS numfields field [field ...]` | Per-field absolute Unix expiry in seconds; per-field returns: `-2`=no such field, `-1`=field has no TTL, otherwise Unix seconds |
| `HPEXPIRETIME` | `HPEXPIRETIME key FIELDS numfields field [field ...]` | Same as `HEXPIRETIME` but the timestamp is in milliseconds |
| `HPERSIST` | `HPERSIST key FIELDS numfields field [field ...]` | Remove per-field TTLs; per-field returns: `-2`=no such field, `-1`=field has no TTL, `1`=TTL removed |
| `HGETDEL` | `HGETDEL key FIELDS numfields field [field ...]` | Atomically read and delete fields; returns array of values, nil for missing fields |
| `HGETEX` | `HGETEX key [EX seconds \| PX ms \| EXAT unix-secs \| PXAT unix-ms \| PERSIST] FIELDS numfields field [field ...]` | Atomically read fields and optionally manipulate per-field TTLs; returns array of values, nil for missing fields |
| `HSETEX` | `HSETEX key [FNX \| FXX] [EX seconds \| PX milliseconds \| EXAT unix-seconds \| PXAT unix-milliseconds \| KEEPTTL] FIELDS numfields field value [field value ...]` | Atomically set fields, with one TTL for all of them if one is given; `FNX`=only if none of the fields exist, `FXX`=only if all of them do, `KEEPTTL`=leave each field's TTL as it is; with no TTL option the fields end up without one. Returns 1 if applied, 0 if `FNX`/`FXX` blocked it. The older KiviDB form `HSETEX key seconds [FNX \| FXX] [KEEPTTL] FIELDS …` is still accepted |
| `HSTRLEN` | `HSTRLEN key field` | Length in bytes of the value at `field`; returns 0 if field or key is missing |
| `HIMPORT PREPARE` | `HIMPORT PREPARE fieldset field [field ...]` | Define a named list of field names for this connection (Redis 8.10). Fieldsets are private to the connection and go when it closes |
| `HIMPORT SET` | `HIMPORT SET key fieldset value [value ...]` | Create (or replace) the hash at `key` from a prepared fieldset and one value per field — bulk loading of many hashes with the same fields without repeating the names |
| `HIMPORT DISCARD` | `HIMPORT DISCARD fieldset` | Forget one fieldset; `HIMPORT DISCARDALL` forgets all of this connection's |

Notes:

- `HIMPORT` is the bulk-insertion command of Redis 8.10's compact hashes. KiviDB implements the command; the hash it creates is an ordinary hash (there is no separate compact encoding), and it is replicated and logged as `DEL` + `HSET`.
- Hash commands can also publish which **fields** they touched (Redis 8.8 subkey notifications), on four channel shapes, each switched on by its own `notify-keyspace-events` flag: `S` — `__subkeyspace@<db>__:<key>` carrying `<event>|<len>:<field>,…`; `T` — `__subkeyevent@<db>__:<event>` carrying `<len>:<key>|<len>:<field>,…`; `I` — `__subkeyspaceitem@<db>__:<key>\n<field>` carrying `<event>`, one message per field; `V` — `__subkeyspaceevent@<db>__:<event>|<key>` carrying the fields. As in Redis, the class of the event has to be on too (`h`, or `A`), while `K` and `E` need not be. Fields removed by the background expiry cycle are reported (`hexpired`); fields found expired by a read are not reported yet.

---

## JSON commands

JSON values are stored as parsed in-memory trees and reported as type `ReJSON-RL` by the `TYPE` command.

### Path syntax

Every command takes its path through one JSONPath engine. Two kinds of path
decide the shape of the reply:

| Form | Example | Behaviour |
|------|---------|-----------|
| JSONPath (`$…`) | `$.store.books[*].title` | Can match several values. The command answers for all of them: one entry per match, in document order, with nil where a match is not of the type the command works on. `JSON.GET` returns a JSON array of the matches (`[]` when there are none) |
| Legacy (`.a.b`, `a[0]`, `["a"]`) | `.store.name` | Answers for the first match alone, as a plain value; a match of the wrong type is an error |

A command given no path uses the legacy root (`.`).

| Syntax | Meaning |
|--------|---------|
| `$` | The document root |
| `.name` `['name']` `["name"]` | A member. Bracket notation takes any name; dot notation takes any characters except `. [ ] ( ) , = ! < > & \| * ~ ' " ? { }` and whitespace |
| `[0]` `[-1]` | An element; negative indexes count from the end |
| `.*` `[*]` | Every child of an object or array |
| `..name` `..*` `..[…]` | The same at any depth, in document order |
| `[a,b]` | Several selectors at once (a union) |
| `[start:end:step]` | An array slice; each part is optional, `step` may be negative |
| `[?expr]` `[?(expr)]` | The children — elements of an array, values of an object — for which `expr` holds; `@` is the child, `$` the root |
| `path~` | The member names of the objects matched, as strings (terminal) |

Inside a filter, and — from Redis 8.10 — as a whole query:

| | |
|---|---|
| Comparison | `==` `!=` `<` `<=` `>` `>=`, and `=~` (regular expression search; the pattern may be a literal or a path). `==` and `!=` compare any JSON value, including array and object literals, structurally; `1` equals `1.0` |
| Logic | `&&` `\|\|` `!` and parentheses |
| Arithmetic | `+` `-` `*` `/` `%`, unary `-` `+`. **Must be surrounded by spaces**: `@.a + 1` adds, `@.a+1` is a member named `a+1`. `/` always yields a float |
| Membership | `x in array`, `x nin array` |
| Set relations | `a subsetof b`, `a anyof b`, `a noneof b` |
| Size | `x sizeof n` (alias `size`), `x empty true\|false`, for strings, arrays and objects |
| Functions | `length()` `count()` `value()` `keys()` `match()` `search()` `concat()` `abs()` `ceiling()` `floor()` `first()` `last()` `index()` `min()` `max()` `avg()` `sum()` `stddev()` `append()` `subsetof()` `anyof()` `noneof()` — written `f(x, …)` or `x.f(…)` |

A query that is a plain path *selects* nodes. Anything else — `$.a + 1`,
`$.arr.length()`, `length($.arr)`, `$.obj~` — is a *projection*: it computes
values, which the reading commands return, and which the writing commands
refuse (there is nowhere to write).

Evaluation never fails: an operand that cannot be evaluated — a type that does
not fit, a division by zero, an index out of range, the wrong number of
arguments — is *Nothing*, which makes a filter condition false and a projection
empty (`[]`). A path that cannot be parsed is an error.

```
JSON.GET doc '$..mountain_bikes[?(@.price < 3000 && @.specs.weight < 10)].model'
JSON.GET doc '$.a[?@ in $.allow]'
JSON.GET doc '$.books[?(@.price >= 10)].append({"t":"X"})'
JSON.GET doc '($.a + $.b) / 2' '$.arr.length()'
JSON.SET doc '$.inventory.*[?(@.price<2000)].price' 1500
```

### Commands

Replies are described for a JSONPath; a legacy path gives the single value in
place of the array.

| Command | Syntax | Description |
|---------|--------|-------------|
| `JSON.SET` | `JSON.SET key path value [NX \| XX] [FPHA FP16 \| BF16 \| FP32 \| FP64]` | Set every value the path matches; if it matches nothing and ends in a member name under a single existing object, add that member. `NX` = only if the path matches nothing, `XX` = only if it matches. A new key must be created at the root. `FPHA` (Redis 8.8) sets the floating-point type arrays of floats are held in. Returns `OK`, or nil if nothing was set |
| `JSON.GET` | `JSON.GET key [INDENT indent] [NEWLINE newline] [SPACE space] [path ...]` | No path: the whole document. One path: a JSON array of its matches. Several: an object with one member per path. The three options format the output |
| `JSON.MGET` | `JSON.MGET key [key ...] path` | The path evaluated against each key, as JSON text; nil for a missing key or one of another type |
| `JSON.MSET` | `JSON.MSET key path value [key path value ...]` | `JSON.SET` for several key-path-value triples; every argument is checked before any key is touched |
| `JSON.DEL` | `JSON.DEL key [path]` | Delete every value the path matches; returns how many. The root deletes the key |
| `JSON.FORGET` | `JSON.FORGET key [path]` | Alias for `JSON.DEL` |
| `JSON.TYPE` | `JSON.TYPE key [path]` | The type of each match: `object`, `array`, `string`, `integer`, `number`, `boolean`, `null` |
| `JSON.STRLEN` | `JSON.STRLEN key [path]` | The length of each matched string; nil for other types |
| `JSON.STRAPPEND` | `JSON.STRAPPEND key [path] value` | Append a JSON string to each matched string; returns the new lengths |
| `JSON.TOGGLE` | `JSON.TOGGLE key path` | Flip each matched boolean; returns the new values as 1 and 0 (a legacy path: `"true"` or `"false"`) |
| `JSON.NUMINCRBY` | `JSON.NUMINCRBY key path number` | Add to each matched number. Returns the new values as one JSON array in a bulk string, `null` where the match is not a number — `"[1820,1972,null]"` (RESP3: an array of numbers). A legacy path returns the one new value. The result is an integer only when both numbers are integers, so a float stays a float even when it is whole (`1.5 + 1.5` is `3.0`). An integer result that does not fit an `i64` (`ERR numeric overflow`) or a result that is not a finite number fails the command and changes nothing. As in Redis, a `number` that is JSON of another kind (`"a"`) answers `bad input number`, and one that is not JSON (`abc`) `ERR expected value at line 1 column 1` |
| `JSON.NUMMULTBY` | `JSON.NUMMULTBY key path number` | The same, multiplying |
| `JSON.OBJKEYS` | `JSON.OBJKEYS key [path]` | The member names of each matched object, in the order they were added |
| `JSON.OBJLEN` | `JSON.OBJLEN key [path]` | The number of members of each matched object |
| `JSON.ARRLEN` | `JSON.ARRLEN key [path]` | The length of each matched array |
| `JSON.ARRAPPEND` | `JSON.ARRAPPEND key path value [value ...]` | Append to each matched array; returns the new lengths |
| `JSON.ARRPOP` | `JSON.ARRPOP key [path [index]]` | Remove and return an element (default -1, the last) from each matched array; an index out of range means the nearest end |
| `JSON.ARRINSERT` | `JSON.ARRINSERT key path index value [value ...]` | Insert before `index` in each matched array; returns the new lengths |
| `JSON.ARRTRIM` | `JSON.ARRTRIM key path start stop` | Keep the inclusive range in each matched array; returns the new lengths |
| `JSON.ARRINDEX` | `JSON.ARRINDEX key path value [start [stop]]` | The index of the first element equal to `value` in each matched array, or -1; `stop` is exclusive and 0 means the end |
| `JSON.CLEAR` | `JSON.CLEAR key [path]` | Empty each matched array and object and set each matched number to 0; returns how many values changed |
| `JSON.MERGE` | `JSON.MERGE key path value` | RFC 7396 merge patch at each match — members are merged, a null deletes, anything else replaces |
| `JSON.DEBUG MEMORY` | `JSON.DEBUG MEMORY key [path]` | The approximate size of each match in bytes |
| `JSON.RESP` | `JSON.RESP key [path]` | Each match in RESP: null as nil, booleans as `true`/`false`, integers as integers, other numbers and strings as bulk strings, an array as `[` followed by its elements, an object as `{` followed by alternating names and values |

Objects keep their members in the order they were written, as in Redis.

---

## Vector Search commands (FT.*)

KiviDB implements the RediSearch RESP command surface for vector similarity search over Hash and JSON keys.

### Index lifecycle

| Command | Syntax | Description |
|---------|--------|-------------|
| `FT.CREATE` | `FT.CREATE index ON HASH\|JSON PREFIX n prefix [...] [LANGUAGE lang] [LANGUAGE_FIELD field] [STOPWORDS n word …] [NOFREQS] [FILTER expr] SCHEMA field [AS name] type [options ...]` | Create a search index; supported field types: `TEXT`, `TAG`, `NUMERIC`, `GEO`, `GEOSHAPE`, `VECTOR`; backfills existing keys on creation, unless `SKIPINITIALSCAN` is given: a document already there is then in the index from its next write on, with all its fields. `FILTER expr` restricts the index (`ON HASH` and `ON JSON`) to the documents the expression accepts, through the first scan, live writes, `FT.ALTER`, `RENAME`, `COPY`, `RESTORE`, expiry, snapshots and AOF rewrites; `FT.INFO` shows it as `filter` under `index_definition`. `NOFREQS` counts a word once in a document however often it is in it (an index made before 1.3.0 with it keeps counting frequencies until it is made again). A `PHONETIC dm:en`, `dm:fr`, `dm:pt` or `dm:es` TEXT field also indexes each word's Double Metaphone code, so that `jon` finds `John`; `PHONETIC` takes no other value. A `GEO` field holds `"lon,lat"` (a JSON one that string or an array of them); a document whose `GEO` field holds no point is left out of the index. A `GEOSHAPE FLAT` or `GEOSHAPE SPHERICAL` field holds a WKT `POINT` or `POLYGON` (see [docs/SEARCH.md](docs/SEARCH.md#geoshape-fields)). TEXT words are indexed with their stems, as in Redis, in the index's `LANGUAGE` (English by default) or the one a document names in its `LANGUAGE_FIELD` (hashes); `NOSTEM` turns that off for a field, and words shorter than `MINSTEMLEN` (`search-min-stem-len`, 4) are not stemmed. Snowball stemmers for Arabic, Danish, Dutch, English, Finnish, French, German, Greek, Hungarian, Italian, Norwegian, Portuguese, Romanian, Russian, Spanish, Swedish, Tamil and Turkish; Redis's other languages are accepted and not stemmed. `ON HASH` indexes hashes (including ones with field TTLs) by field name. `ON JSON` indexes JSON documents by JSONPath (`$.title AS title TEXT`): a string is a TEXT or TAG value, an array of strings is several tags or words, a boolean is the tag `true` / `false`, a number a NUMERIC value, an array of numbers a vector. `FT.SEARCH` returns a JSON document whole under `$`, and `RETURN` takes schema names or paths |
| `FT.DROPINDEX` | `FT.DROPINDEX index` | Delete an index definition; does not delete the underlying data keys |
| `FT.ALTER` | `FT.ALTER index [SKIPINITIALSCAN] SCHEMA ADD field type [options ...]` | Add new fields to an existing index schema. TEXT/TAG/NUMERIC fields take effect immediately. VECTOR fields have a fresh live index provisioned and are backfilled from existing keys unless SKIPINITIALSCAN is given. Multiple VECTOR fields per index are supported; each is queryable by `@field_name` in KNN clauses |
| `FT.INFO` | `FT.INFO index` | Return index metadata: name, type, prefixes, field schemas, field count. For indexes with HNSW fields, additionally returns `hnsw_live_count` / `hnsw_tombstone_count` / `hnsw_tombstone_ratio` / `hnsw_compaction_in_progress` (mirroring the first HNSW field for backwards compatibility) plus an `hnsw_indexes` nested array with per-field stats. With a TEXT field, `num_terms` (words seen), `num_records` (word, field and document triples) and what the TEXT index holds in bytes: `text_terms_bytes`, `text_postings_bytes`, `text_docs_bytes`. `num_docs` is the documents the index holds (in a cluster, those in the slots the node serves). An index created with `SKIPINITIALSCAN` holds the documents written since it was created; `SKIPINITIALSCAN` is not saved with the index, so after a restart, and on a replica after a full resync, it holds every document under its prefixes, and `num_docs` there can be higher than on the master |
| `FT._LIST` | `FT._LIST` | Return the names of the selected database's indexes |
| `FT.ALIASLIST` | `FT.ALIASLIST index` | The aliases that point to `index` (Redis 8.10) |
| `FT.ALIASADD` | `FT.ALIASADD alias index` | Create an alias pointing to an existing index; AOF-logged |
| `FT.ALIASDEL` | `FT.ALIASDEL alias` | Remove an alias; AOF-logged |
| `FT.ALIASUPDATE` | `FT.ALIASUPDATE alias index` | Update an alias; overwrites if it already exists; AOF-logged |

### Search

| Command | Syntax | Description |
|---------|--------|-------------|
| `FT.SEARCH` | `FT.SEARCH index query [VERBATIM] [LANGUAGE lang] [SCORER name] [PARAMS n k v ...] [RETURN n field ...] [LIMIT offset count] [TIMEOUT ms] [INFIELDS n field ...] [GEOFILTER field lon lat radius unit] [DIALECT n]` | Search an index; supports pure KNN (`*=>[KNN k @field $param AS alias]`), pure text/filter queries (`@field:token`, `@field:{tag}`, `@field:[lo hi]`, `*`), and hybrid pre-filter KNN. A word also finds its stem (`VERBATIM`: not; `LANGUAGE`: stemmed in that language). Scores are Redis 8.10's: `SCORER` `BM25STD` (default), `BM25STD.TANH`, `BM25`, `TFIDF`, `TFIDF.DOCNORM`, `DISMAX`, `DOCSCORE`, `HAMMING` (no payloads: 0), in capitals or not (Redis, and `FT.HYBRID`, take capitals only). `TIMEOUT` is milliseconds, `0` no limit; omitted, `search-timeout` (`FT.CONFIG TIMEOUT`) is used, which is `0` unless set. The scan, the order of the matches (and `SORTBY`), and a filtered KNN's nearest-neighbour step are held to it. A query cut short: `search-on-timeout` (`FT.CONFIG ON_TIMEOUT`) `return` and `return-strict` (`return_strict` is the same) reply with what was found, `total_results` being that partial count (RESP3 puts `Timeout limit was reached` in `warning`; over RESP2 the client gets no signal); `fail` replies with that as an error. A query that finishes, however late, is not reported as timed out. In a cluster, each master reports whether its part timed out and the coordinator applies `ON_TIMEOUT`. Documents with equal `SORTBY` values come in the order they were written, as in Redis: `ASC` first written first, `DESC` the reverse, documents without the value last; without `SORTBY`, matches that score the same come in the order they were written, and so do vectors as near in an index with TAG, NUMERIC or TEXT fields. A write that names a field of the index makes its document the last written (see docs/SEARCH.md for the limits). A query that names no `DIALECT` is read in the default dialect, 1 unless `search-default-dialect` (or `FT.CONFIG SET DEFAULT_DIALECT`) says otherwise, as in Redis. `INFIELDS n field ...` limits the text clauses to the fields named; `GEOFILTER` is the same as an `@field:[lon lat radius unit]` clause. A hash field past its deadline is not found, matched or returned |
| `FT.AGGREGATE` | `FT.AGGREGATE index query [LOAD n @field … \| LOAD *] [ADDSCORES] [GROUPBY n @prop ... REDUCE fn n arg ... [AS name] …] [APPLY expr AS name] [FILTER expr] [SORTBY n @prop [ASC\|DESC] … [MAX n]] [LIMIT offset count] [TIMEOUT ms] [WITHCURSOR [COUNT n] [MAXIDLE ms]] [PARAMS …]` | Aggregate the documents a query matches. Reducers: `COUNT`, `COUNT_DISTINCT`, `COUNT_DISTINCTISH`, `SUM`, `AVG`, `MIN`, `MAX`, `STDDEV`, `QUANTILE`, `TOLIST` (a list of the distinct values), `FIRST_VALUE [BY @prop [ASC\|DESC]]`, `RANDOM_SAMPLE`, and `COLLECT` (Redis 8.8: the group's documents — `FIELDS * \| n @field …`, with `SORTBY`, `LIMIT` and `DISTINCT` inside the group). Groups come out in the order they first appear. `ADDSCORES` gives each row `@__score`. `WITHCURSOR` returns the first `COUNT` rows and a cursor for `FT.CURSOR READ`. On an `ON JSON` index, fields go by the names the schema gives their paths, `LOAD` takes a JSONPath too, and `LOAD *` gives the document under `$`; a path gives its first value, or from `DIALECT 3` on every one, as a JSON array (as `RETURN` of `FT.SEARCH` does). Values are any bytes. `TIMEOUT` is the same as on `FT.SEARCH`, and holds the scan, a `KNN` step, and `GROUPBY`, `APPLY`, `FILTER` and `SORTBY` to it; a step cut short keeps what it finished, and `LIMIT` still applies. Each `FT.CURSOR READ` page of a timed-out aggregation carries the warning. Rows come in the order their documents were written, as in Redis; rows level on every `SORTBY` key keep that order, or its reverse when the last key is `DESC`. A `LIMIT` just before or just after `SORTBY`, and `SORTBY`'s `MAX`, page the sorted rows, the last given counting, as in Redis; any other step runs where it is written, so `SORTBY … FILTER … LIMIT` pages what the filter left (Redis pages first, and filters the page). A property that no step or field gives is null to a reducer (`SUM` is `nan`), where Redis answers an error |
| `FT.HYBRID` | `FT.HYBRID index SEARCH query [SCORER name] [YIELD_SCORE_AS name] VSIM @field $param [KNN count K k [EF_RUNTIME n] [SHARD_K_RATIO r] \| RANGE count RADIUS r [EPSILON e]] [FILTER filter] [YIELD_SCORE_AS name] [COMBINE RRF count [CONSTANT c] [WINDOW w] [YIELD_SCORE_AS name] \| COMBINE LINEAR count [ALPHA a BETA b] [WINDOW w] [YIELD_SCORE_AS name]] [LIMIT offset num] [SORTBY nargs @field [ASC\|DESC] ... \| NOSORT] [PARAMS n k v ...] [TIMEOUT ms] [FORMAT fmt] [LOAD count @field [AS name] ... \| LOAD *] [GROUPBY ... [REDUCE ...]] [APPLY expr AS name] [FILTER expr]` | Combined text + vector search with score fusion, as Redis 8.10 runs it. The text query is scored by `SCORER` as `FT.SEARCH` scores it (default `BM25STD`; the name in capitals, else `No such scorer`); the vector query takes the nearest `K` (default 10), or those within `RADIUS`, of the documents its own `FILTER` accepts. Each list is cut to `WINDOW` (default 20), then fused: `RRF` (default, `CONSTANT` 60) sums 1 / (constant + rank); `LINEAR` sums `ALPHA` x the text score and `BETA` x the vector similarity (defaults 0.3 and 0.7), the similarity being 1 / (1 + d) for L2, 1 - d/2 for COSINE and (1 + d)/2 for IP, as Redis yields it. Results are by fused score, best first. The reply is `total_results`, `results`, `warnings`, `execution_time` (a map under RESP3), a row being `__key` and `__score`, or the fields `LOAD`ed; `YIELD_SCORE_AS` adds the text, vector or fused score under that name (the fused one in place of `__score`). The steps after the clauses (`LOAD`, `APPLY`, a `FILTER` after the `VSIM` clause, `GROUPBY`, `SORTBY`) run on the fused rows, and `total_results` counts what they leave, before `LIMIT`. `TIMEOUT` (or `search-timeout`) bounds both queries and the steps. A query cut short: `ON_TIMEOUT` `return` and `return_strict` reply with what was found and a warning for each part cut short (`Timeout limit was reached (SEARCH)`, `(VSIM)`), as Redis does; `fail` replies with `SEARCH_TIMEOUT Timeout limit was reached`. `CONSTANT`, `ALPHA` and `BETA` must be finite. Not taken: `EXPLAINSCORE`, `WITHCURSOR`, and JSON paths (`$.x`) in `LOAD`; `DIALECT` and the vector side's `POLICY` are refused, as in Redis. In a cluster of more than one master it is refused (`FT.HYBRID is not supported across a cluster's masters yet`): it is not yet answered from every master |

Over RESP3, `FT.SEARCH`, `FT.AGGREGATE` (and `FT.CURSOR READ`), `FT.HYBRID`, `FT.INFO` and `FT._LIST`
reply as Redis 8 does, a map, unless `search-resp3-reply` or the client says valkey-search's. That is
the RESP2 layout on a RESP3 connection for `FT.SEARCH` (the count, then each key and its fields as a
flat array), `FT.AGGREGATE`, `FT.CURSOR READ`, `FT._LIST` and `FT.INFO`; `FT.HYBRID` is the count, then
each row as a flat array, with no `warnings` or `execution_time`. The `ON_TIMEOUT` warning is not in
it, and a KNN `WITHSCORES` gives the distance where valkey-search gives 0. `FT.INFO` keeps a vector
field's dimensions, metric, data type and algorithm in an `index` list there, and `FT.PROFILE` is
the array valkey-glide converts (the search's reply, then a flat list of names and numbers).
`FT.SPELLCHECK`, `FT.CONFIG GET`, `FT.TAGVALS` and the alias list keep the Redis shape in every mode.
An index that does not exist is `SEARCH_INDEX_NOT_FOUND Index not found: <name>`, as Redis 8.10 says,
and `Index with name '<name>' not found in database <n>` in that shape, as valkey-search says.
valkey-glide, which reads nothing else, is answered in valkey-search's when it has named itself with
`CLIENT SETINFO LIB-NAME`. The setting is per node (in a cluster, set every node alike); see
[docs/CONFIGURATION.md](docs/CONFIGURATION.md#search-reply-shape-over-resp3). RESP2 is the same in
every case.

### Hybrid search filter syntax

Pre-filters run before KNN (in `FT.SEARCH`) or before aggregation (in `FT.AGGREGATE`):

| Pattern | Example | Description |
|---------|---------|-------------|
| TAG match | `@category:{electronics}` | Exact match, case-insensitive |
| TAG union | `@category:{electronics\|furniture}` | Match any of the listed values |
| NUMERIC range | `@price:[0 200]` | Inclusive range; use `-inf` and `+inf` for open bounds |
| GEO radius | `@loc:[2.35 48.85 5 km]` | Documents with a point within the radius (`m`, `km`, `mi`, `ft`), as `GEOSEARCH … BYRADIUS` finds a member; `GEOFILTER loc 2.35 48.85 5 km` in `FT.SEARCH` is the same. A `GEO` field holds `"lon,lat"` on a hash, that string or an array of them on JSON; a document whose `GEO` field holds no point is left out of the index and counted in `FT.INFO`'s `hash_indexing_failures` |
| TEXT word | `@name:cable` | A whole word of the field, case-insensitive, as RediSearch matches it: `@name:cab` does not find `cable`; `cab*` (prefix), `*ble` (suffix), `*abl*` (infix) and `%cabel%` (fuzzy) do |
| AND | `(@category:{electronics} @price:[0 100])` | Both conditions must pass |
| OR | `(@category:{electronics} \| @category:{furniture})` | Either condition passes |
| Match all | `*` | No filter — equivalent to pure KNN |

Full hybrid query example:
```
(@category:{electronics} @price:[0 200])=>[KNN 10 @embedding $vec AS score]
```

### VECTOR field options

| Algorithm | Option | Description |
|-----------|--------|-------------|
| `FLAT` | `TYPE FLOAT32\|FLOAT64\|FLOAT16\|BFLOAT16 DIM n DISTANCE_METRIC L2\|COSINE\|IP` | Brute-force exact search; O(n) per query; best for < 50k vectors |
| `HNSW` | `TYPE FLOAT32\|FLOAT64\|FLOAT16\|BFLOAT16 DIM n DISTANCE_METRIC L2\|COSINE\|IP M n EF_CONSTRUCTION n` | Approximate graph-based search; O(log n) per query; best for > 50k vectors |

`TYPE` is the element type of the field's blobs: a hash holds `DIM` little-endian elements of it, and so does a query's vector parameter, as in Redis. A JSON document holds a number array whatever the type. The index keeps every vector as 32-bit floats, so a FLOAT16 or BFLOAT16 field takes as much memory as a FLOAT32 one. `INT8` and `UINT8` (Redis 8.2) are not supported.

HNSW indexes auto-compact when tombstone ratio exceeds 20% (and tombstone count exceeds 64). Compaction runs in a background thread using a shadow-index pattern — readers and writers see no pause. Manual triggers via `FT.DEBUG COMPACT index field` are also supported.

A schema may declare multiple VECTOR fields. KNN queries reference the field via `@field_name`: `*=>[KNN 10 @image_vec $q AS score]`. Each VECTOR field has its own live index, its own dimension, and its own distance metric.

### Tag and text utilities

| Command | Syntax | Description |
|---------|--------|-------------|
| `FT.TAGVALS` | `FT.TAGVALS index field` | Return all distinct values stored in a TAG field across indexed keys; sorted alphabetically; splits on `\|` and `,` |
| `FT.SPELLCHECK` | `FT.SPELLCHECK index query [DISTANCE n] [TERMS INCLUDE\|EXCLUDE dict ...]` | Return spelling suggestions for unrecognised query terms. Vocabulary is maintained incrementally on every indexed HSET, so query latency is independent of dataset size. Tokens are not removed from the vocabulary on document delete — full rebuild is via index drop and recreate |
| `FT.SYNUPDATE` | `FT.SYNUPDATE index group_id [SKIPINITIALSCAN] term [term ...]` | Create or update a synonym group; a query term matches every term of the groups it is in, in documents indexed before the group was made too (a quoted phrase is matched as written); AOF-logged |
| `FT.SYNDUMP` | `FT.SYNDUMP index` | Return all synonym groups as a flat term → [group_id] mapping |

### Dictionary commands

| Command | Syntax | Description |
|---------|--------|-------------|
| `FT.DICTADD` | `FT.DICTADD dict term [term ...]` | Add terms to a named global dictionary; returns count of newly added terms; AOF-logged |
| `FT.DICTDEL` | `FT.DICTDEL dict term [term ...]` | Remove terms from a dictionary; returns count removed; AOF-logged |
| `FT.DICTDUMP` | `FT.DICTDUMP dict` | Return all terms in a dictionary, sorted alphabetically |

### Debug and compatibility commands

| Command | Syntax | Description |
|---------|--------|-------------|
| `FT.EXPLAIN` | `FT.EXPLAIN index query [PARAMS …] [VERBATIM] [LANGUAGE lang] [DIALECT n]` | The query's plan as Redis writes one: `INTERSECT { … }`, `UNION { … }`, `NOT`, `OPTIONAL`, `TAG:@field { … }`, `NUMERIC {lo <= @field <= hi}`, `VECTOR { … }`, a word's stems as `+stem(expanded)`, one clause to a line. An error for a query that does not parse or an index that does not exist |
| `FT.EXPLAINCLI` | `FT.EXPLAINCLI index query` | The same plan as an array of its lines |
| `FT.PROFILE` | `FT.PROFILE index SEARCH\|AGGREGATE\|HYBRID [LIMITED] QUERY query …` | Runs the query and returns `[reply, profile]` (a map with `Results` and `Profile` under RESP3). The profile has the 8.x shape — `Shards` (total, parsing and GIL times, `Warning`, `Iterators profile`, `Result processors profile`) and `Coordinator`. The iterator tree is the query's; times are of the query as a whole, not per iterator |
| `FT.CONFIG GET` | `FT.CONFIG GET option\|pattern` | The query engine's settings by RediSearch's names (`TIMEOUT`, `DEFAULT_DIALECT`, `MINPREFIX`, `MAXSEARCHRESULTS`, `CURSOR_MAX_IDLE`, …), as `[name, value]` pairs; `*` for all |
| `FT.CONFIG SET` | `FT.CONFIG SET option value` | Set one; an unknown option or a value of the wrong kind is an error. Acted on: `CURSOR_MAX_IDLE` (the longest a cursor may sit unread), `MAXSEARCHRESULTS` (the largest `LIMIT` an `FT.SEARCH` may ask for), and `TIMEOUT` / `ON_TIMEOUT` (how long a query that names no `TIMEOUT` may run, `0`, the default, being no limit; and whether running out is an error or a partial reply). These two are also the server settings `search-timeout` and `search-on-timeout` (`CONFIG SET`, the config file): one value, whichever name sets it. The rest are kept and reported |
| `FT.CURSOR DEL` | `FT.CURSOR DEL index cursor_id` | Close a cursor. `OK`, or `Cursor does not exist` |
| `FT.CURSOR READ` | `FT.CURSOR READ index cursor_id [COUNT n]` | The next rows of an `FT.AGGREGATE … WITHCURSOR`, and the cursor to read on with — `0` when there are no more. A cursor holds the result as it was when the aggregation ran; it is dropped after `MAXIDLE` unread, and when its index is |
| `FT.DEBUG COMPACT` | `FT.DEBUG COMPACT index field` | Force-trigger HNSW graph compaction for the named field on the named index. Queues a background rebuild that drops tombstoned slots; returns OK immediately. Returns ERR if the index/field doesn't exist or the field isn't HNSW |

---

## Vector Set commands (V*)

Vector Sets are a standalone data structure (Redis 8+) — vectors stored directly at a key, independent of the FT.* index system. Think of them as sorted sets where the score dimension is a high-dimensional float vector.

### Core commands

| Command | Syntax | Description |
|---------|--------|-------------|
| `VADD` | `VADD key [REDUCE dim] [DISTANCE L2\|COSINE\|INNERPRODUCT] (FP32 \| VALUES num) vector element [SETATTR json] [NOQUANT\|Q8\|BIN] [EF n] [M n]` | Add or update an element with its vector; `FP32` accepts raw little-endian bytes, `VALUES n` accepts space-separated floats; returns 1 if new, 0 if updated (an updated element keeps its attributes unless `SETATTR` is given); AOF-logged. A component that is NaN or infinite as an `f32` is `ERR invalid vector specification` (Redis takes an infinite one, and keeps NaN). `NOQUANT`, `Q8` (int8 with a norm and range, as Redis) or `BIN` (one bit per component) is chosen when the set is made; a set made without one keeps f32 (Redis's default is `Q8`) and accepts any of them later, as 1.2 did; a set made with one refuses another with Redis's `asked quantization mismatch` error; a `VADD` without one is accepted into any set, in its quantization (Redis accepts it only into a `Q8` set). `M` (4 to 4096, default 16) and `EF` (1 to 1,000,000, default 200) set the graph's links per node and the candidates an insert explores, for the set the `VADD` makes; another `M` than the set's (16 when none is given) is refused with Redis's `asked M value mismatch with existing vector set`. They are not saved: a set loaded from a snapshot, restored or copied has 16 and 200, and takes any `M` (replicated and replayed writes take any too). `CAS` is accepted and changes nothing (see [How VSIM searches](#how-vsim-searches) for how the graph is linked) |
| `VREM` | `VREM key element [element ...]` | Remove one or more elements; returns count removed; AOF-logged |
| `VCARD` | `VCARD key` | Return the number of elements in the set; 0 if key does not exist |
| `VDIM` | `VDIM key` | Return the vector dimension; nil if key does not exist |
| `VISMEMBER` | `VISMEMBER key element` | Return 1 if element exists, 0 otherwise |

### Vector retrieval

| Command | Syntax | Description |
|---------|--------|-------------|
| `VEMB` | `VEMB key element [RAW]` | Return the vector as doubles (dequantized for `Q8`; +1/-1 for `BIN`, as Redis); with `RAW`, Redis's array: the quantization (`f32`, `int8`, `bin`), the stored bytes (unit length; `BIN` in 64-bit words), the L2 norm, and for `int8` the range |
| `VGETATTR` | `VGETATTR key element` | Return the JSON attributes string attached to an element; nil if none |
| `VSETATTR` | `VSETATTR key element json` | Attach a JSON attributes string to an element; pass empty string `""` to remove; AOF-logged |

### Similarity search

| Command | Syntax | Description |
|---------|--------|-------------|
| `VSIM` | `VSIM key (ELE \| FP32 \| VALUES num) vector [WITHSCORES] [WITHATTRIBS] [COUNT num] [EPSILON delta] [EF n] [FILTER expr] [FILTER-EF n] [NOTHREAD] [TRUTH]` | Return elements ordered by cosine similarity to the query vector; `FILTER` keeps the elements whose JSON attributes pass Redis's expression (`.color == "red" and .size > 3`, `"a" in .tags`, `.year in [2024, 2025]`, arithmetic, `not`, `**`); an element without a field it asks for does not pass. A set of 4,096 elements or more is searched in its HNSW graph (see [How VSIM searches](#how-vsim-searches)): `EF` (1 to 1,000,000, default 100, and never less than `COUNT`) is how many candidates the search explores, which are then scored from the set's own vectors; `TRUTH` scans every element instead (exact), and so does every `VSIM` of a smaller set. `EPSILON` (more than 0) keeps the results whose distance, one less the score, is at most it, as in Redis. With `FILTER`, the graph search keeps only elements that pass, and after `FILTER-EF` (default `COUNT * 100`) nodes' worth of work it stops and the set is scanned instead, so a filter that passes few elements gets the exact answer. Options are checked as Redis checks them (`ERR invalid COUNT`, `ERR invalid EF`, `ERR invalid EPSILON`, `ERR invalid FILTER-EF`, `ERR syntax error in VSIM command`); `NOTHREAD` is accepted. `ELE` queries by an existing element's vector; `WITHSCORES` gives each a similarity from the set's metric: for cosine, the default and Redis's only one, `(1 + cosine) / 2` as in Redis (1 the same direction, 0.5 at right angles, 0 opposite); for `IP` the dot product; for `L2` `1 / (1 + distance)`. A `Q8` or `BIN` set quantizes the query as Redis does, so scores are Redis's to within 1e-6 (KiviDB computes the norm in f64, Redis in f32). `WITHATTRIBS` gives each its JSON attributes, null if it has none. Under RESP2 the reply is one flat array; under RESP3 a map from element to score (a double), to attributes, or to an array of the two. Equal scores are ordered by element name. A query of another dimension than the set's is an error, as in Redis; `ELE` of an element the set does not hold is `ERR element not found in set` |

#### How VSIM searches

A vector set of 4,096 elements or more has an HNSW graph over its elements: the graph `FT.SEARCH`'s vector fields use, one per set, with the set's `M` (default 16) and build `EF` (default 200). `VSIM` walks it for `EF` candidates (default 100, at least `COUNT`) and scores them from the set's own stored vectors (`Q8`, `BIN` or f32), so an element's score is the same whether a graph search or a `TRUTH` scan found it. A smaller set is scanned: at 4,096 elements of 128 dimensions a scan and a graph search take about the same time (about 0.15 ms on a D8s_v5), and the scan is exact.

- **Writes.** `VADD` and `VREM` change the graph under the set's own lock, in the same order as the elements. A new or changed vector waits in the graph's backlog, where every `VSIM` measures it, until a helper thread links it (`search-index-threads`, as for `FT.SEARCH`); a removed element leaves the graph before `VREM` replies. So an element `VADD` has answered for is found by the next `VSIM`, and one `VREM` removed is never found again. With no helper threads under `auto` (fewer than 8 CPUs, or a CPU quota) the set's own linker threads take its vectors: half the CPUs, one to four, started on the first such write. Otherwise, when no helper can take a vector (the backlog is full, or `search-index-threads 0`), the `VADD` links it itself after letting go of the set; the writes of one key run one after another, so those are linked one at a time.
- **Loading.** The graph is not saved. After a snapshot load, `RESTORE`, `COPY` or a replica's full sync it is made again from the vectors in the background, and until then `VSIM` scans the set (`VINFO` `index-type FLAT`, then `HNSW`). AOF replay and the replication stream make it as the writes come. Measured with `benchmarks/vector-sets/load_time.py` (D8s_v5, `Q8`): 1,000,000 SIFT vectors (`Q8`) load in 0.8 s and are searched by graph again 89 s later, `VSIM` scanning meanwhile at about 109 ms a query (0.53 ms once the graph is made, one client); in f32, 2.2 s and 131 s; 100,000 LAION vectors load in 0.4 s, graph 13 s later (19 ms a scan, 0.47 ms after). An AOF of 1,000,000 `VADD`s (604 MB) replays in 4.2 s (3.6 s with no graph to make) and the graph is made 88 s after (`benchmarks/vector-sets/aof_replay.py`). Redis 8.10.2, which saves its graph, loads the same sets in 9.2 s and 1.7 s, answering nothing until then. Saving the graph would change the snapshot format, which 1.2 could then no longer read.
- **Memory.** A set's graph holds each vector as the set stores it: the `Q8` or `BIN` bytes, or an f32 set's (`NOQUANT`, or no option) floats as given, bit for bit, with the inverse of its norm beside them. Once the graph has linked an element the set lets go of its own copy, so a vector is kept once. `VEMB`, snapshots, `DUMP`, the AOF rewrite and `COPY` read it from the graph and write exactly what was stored. A graph search scores a `Q8` or `BIN` element by the scan's own arithmetic; an f32 hit is measured again on its floats, as a scan measures it. `MEMORY USAGE` and `used_memory` count the graph. A set that shrinks under 2,048 elements lets go of its graph (its vectors go back to the set first), and gets a new one if it grows to 4,096 again.
- **AOF replay** writes no graph: each set's graph is made after the replay, in the background, as after a snapshot load, and `VSIM` scans until it is. The live replication stream links as writes do.

Measured on one Standard_D8s_v5 (server `--threads 4`, clients on the same VM), `Q8`, `VSIM ... COUNT 10` at the defaults, against Redis 8.10.2 in the same session (regression suite `44-vector-sets-hnsw`, script `benchmarks/1.3.0/regressions/suites/44-vector-sets-hnsw.py`):

| Set | Server | VSIM/s, 1 / 8 / 50 connections | p99 ms at 50 | recall@10 | bytes a vector | VADD/s |
|---|---|---:|---:|---:|---:|---:|
| SIFT 128-d, 10,000 | KiviDB | 4,188 / 20,119 / 23,241 | 2.71 | 0.982 | 712 | 30,537 |
| | Redis 8.10.2 | 3,034 / 10,086 / 10,547 | 8.00 | 0.981 | 886 | 8,355 |
| | KiviDB, exact scan (before) | 2,065 / 7,941 / 8,945 | 6.74 | 0.982 | 249 | 168,064 |
| SIFT 128-d, 100,000 | KiviDB | 3,256 / 13,921 / 16,506 | 3.65 | 0.975 | 612 | 18,924 |
| | Redis 8.10.2 | 2,262 / 8,086 / 8,842 | 9.79 | 0.973 | 885 | 4,263 |
| | KiviDB, exact scan (before) | 148 / 589 / 550 | 111.79 | 0.977 | 224 | 248,544 |
| SIFT 128-d, 1,000,000 | KiviDB | 2,362 / 9,921 / 11,748 | 5.14 | 0.959 | 754 | 12,554 |
| | Redis 8.10.2 | 1,697 / 6,532 / 7,245 | 11.79 | 0.953 | 885 | 2,069 |
| | KiviDB, exact scan (before) | 9 / 35 / 35 | 2,690 | 0.968 | 281 | 287,811 |
| glove-100, 100,000 | KiviDB | 2,906 / 13,015 / 14,290 | 4.26 | 0.896 | 548 | 13,791 |
| | Redis 8.10.2 | 1,772 / 6,908 / 7,671 | 11.32 | 0.874 | 869 | 2,524 |
| | KiviDB, exact scan (before) | 218 / 872 / 769 | 81.55 | 0.985 | 196 | 302,285 |
| LAION 768-d, 100,000 | KiviDB | 2,132 / 8,805 / 9,956 | 6.18 | 0.969 | 1,254 | 10,816 |
| | Redis 8.10.2 | 1,597 / 6,015 / 6,626 | 13.14 | 0.967 | 1,525 | 2,006 |
| | KiviDB, exact scan (before) | 54 / 229 / 227 | 267.67 | 0.975 | 864 | 108,498 |
| SIFT 128-d, 100,000, `NOQUANT` | KiviDB | 2,552 / 11,472 / 12,606 | 4.73 | 0.999 | 997 | 15,400 |
| | Redis 8.10.2 | 2,080 / 7,519 / 8,235 | 10.49 | 0.994 | 1,269 | 3,368 |
| | KiviDB, exact scan (before) | 83 / 310 / 309 | 171.65 | 1.000 | 608 | 278,320 |
| LAION 768-d, 100,000, `NOQUANT` | KiviDB | 1,306 / 5,017 / 5,439 | 10.88 | 0.991 | 3,564 | 4,878 |
| | Redis 8.10.2 | 1,160 / 4,505 / 4,848 | 18.08 | 0.991 | 3,829 | 971 |
| | KiviDB, exact scan (before) | 25 / 95 / 96 | 986.49 | 0.998 | 3,168 | 139,354 |
| SIFT 128-d, 100,000, no option (each server's default) | KiviDB (f32) | 2,531 / 10,282 / 12,282 | 5.07 | 0.999 | 997 | 14,676 |
| | Redis 8.10.2 (`Q8`) | 2,191 / 8,188 / 8,887 | 9.64 | 0.973 | 885 | 4,289 |

Recall is against the exact top 10 of the f32 vectors; a scan of the `Q8` vectors gives what `Q8` leaves (0.97-0.99), a graph search somewhat less, and `EF` above 100 brings it back (`VSIM ... EF 200`). A vector costs 0.63-0.93x the memory it costs in Redis stored alike (`Q8` or `NOQUANT`): its bytes once, in the graph, with the graph's links. With no option, a set is f32 on KiviDB and `Q8` on Redis: 1.13x Redis's bytes at 128 dimensions, with recall 0.999 against 0.973.

### Inspection and traversal

| Command | Syntax | Description |
|---------|--------|-------------|
| `VINFO` | `VINFO key` | Redis's fields, in its order (a map in RESP3): `quant-type` (`f32`, `int8` or `bin`, as the set stores its vectors), `hnsw-m`, `vector-dim`, `projection-input-dim` (always 0), `size`, `max-level` (the graph's top layer; 0 with no graph), `attributes-count`, `vset-uid`, `hnsw-max-node-uid` (graph node slots used so far); then KiviDB's `vector-count` (the size again), `index-type` (`HNSW` when a `VSIM` at the default `EF` searches the set's graph, `FLAT` when it scans: a set under 4,096 elements, one whose graph is being made, or one too small for `EF` 100) and `graph-state` (`none`, `building`, `ready`, or `failed` when the graph's build failed three times: `VSIM` then scans the set) |
| `VLINKS` | `VLINKS key element [WITHSCORES]` | The element's links in the set's graph, one array per layer, the top layer first, as Redis replies; with `WITHSCORES` each neighbour's similarity beside it (a map in RESP3). A set with no graph (under 4,096 elements, or one being made), or an element not linked yet, gives one layer: its nearest `2 * M` elements, what layer 0 holds. Anything after `WITHSCORES` is a wrong number of arguments, as in Redis |
| `VRANDMEMBER` | `VRANDMEMBER key [count]` | Return random elements; positive count returns distinct elements up to set size; negative count returns `\|count\|` elements with repetition allowed |
| `VRANGE` | `VRANGE key start end [count]` | Return elements in lexicographical range of element names; bounds follow ZRANGEBYLEX syntax: `[inclusive`, `(exclusive`, `-` for start, `+` for end |

### Dictionary commands (stub)

`FT.DICTADD`, `FT.DICTDEL`, and `FT.DICTDUMP` are accepted for client compatibility but have no effect — KiviDB does not implement full-text tokenisation or stopword dictionaries.

---

## Sorted set commands

Sorted set commands operate on sets of unique strings ordered by a floating-point score. Reported as type `zset` by the `TYPE` command.

| Command | Syntax | Description |
|---------|--------|-------------|
| `ZADD` | `ZADD key [NX\|XX] [GT\|LT] [CH] [INCR] score member [score member ...]` | Add or update members with scores; NX=only add new, XX=only update existing, GT/LT=conditional update, CH=return changed count, INCR=treat as increment |
| `ZCARD` | `ZCARD key` | Return the number of members |
| `ZSCORE` | `ZSCORE key member` | Return the score of a member, or nil |
| `ZMSCORE` | `ZMSCORE key member [member ...]` | Return scores for multiple members |
| `ZRANK` | `ZRANK key member [WITHSCORE]` | Return 0-based rank in ascending score order |
| `ZREVRANK` | `ZREVRANK key member [WITHSCORE]` | Return 0-based rank in descending score order |
| `ZINCRBY` | `ZINCRBY key increment member` | Increment a member's score; returns new score |
| `ZREM` | `ZREM key member [member ...]` | Remove members; returns count removed |
| `ZCOUNT` | `ZCOUNT key min max` | Count members with scores in range; supports `(` for exclusive bounds and `-inf`/`+inf` |
| `ZLEXCOUNT` | `ZLEXCOUNT key min max` | Count members in lexicographical range; bounds use `[` (inclusive) or `(` (exclusive); `-` and `+` for open ends |
| `ZRANGE` | `ZRANGE key start stop [BYSCORE\|BYLEX] [REV] [LIMIT offset count] [WITHSCORES]` | Return members in range; unified command supporting index, score, and lex modes |
| `ZRANGEBYSCORE` | `ZRANGEBYSCORE key min max [WITHSCORES] [LIMIT offset count]` | Return members by score range (legacy alias) |
| `ZREVRANGEBYSCORE` | `ZREVRANGEBYSCORE key max min [WITHSCORES] [LIMIT offset count]` | Return members by score range descending (legacy alias) |
| `ZRANGEBYLEX` | `ZRANGEBYLEX key min max [LIMIT offset count]` | Return members in lexicographical range |
| `ZREVRANGEBYLEX` | `ZREVRANGEBYLEX key max min [LIMIT offset count]` | Return members in reverse lexicographical range |
| `ZREVRANGE` | `ZREVRANGE key start stop [WITHSCORES]` | Return members by index descending (legacy alias) |
| `ZRANGESTORE` | `ZRANGESTORE dst src min max [BYSCORE\|BYLEX] [REV] [LIMIT offset count]` | Store result of ZRANGE into a key; returns count stored |
| `ZPOPMIN` | `ZPOPMIN key [count]` | Remove and return lowest-scoring members |
| `ZPOPMAX` | `ZPOPMAX key [count]` | Remove and return highest-scoring members |
| `BZPOPMIN` | `BZPOPMIN key [key ...] timeout` | Blocking ZPOPMIN; blocks until a member is available |
| `BZPOPMAX` | `BZPOPMAX key [key ...] timeout` | Blocking ZPOPMAX; blocks until a member is available |
| `ZMPOP` | `ZMPOP numkeys key [key ...] MIN\|MAX [COUNT count]` | Pop from first non-empty sorted set |
| `BZMPOP` | `BZMPOP timeout numkeys key [key ...] MIN\|MAX [COUNT count]` | Blocking ZMPOP |
| `ZMOVE` | `ZMOVE source destination <MIN \| MAX \| BYSCORE min max> [COUNT count]` | Move members from one sorted set to another in one atomic step (Redis 8.12). `MIN` takes the lowest scores first and `MAX` the highest, one member unless `COUNT` says more; `BYSCORE` takes the members in a score range, in ascending order. A member the destination already holds gets the source's score. Returns an array of `[member, score]` pairs, or a null array when nothing moved |
| `BZMOVE` | `BZMOVE source destination <MIN \| MAX> timeout [COUNT count]` | Blocking `ZMOVE`: waits until the source has a member. Reaches replicas and the AOF as the `ZMOVE` that served it |
| `ZMOVEMEMBER` | `ZMOVEMEMBER source destination [NX \| XX] MEMBERS numMembers member [member ...]` | Move the named members, in argument order, each once, those the source holds. `NX` leaves members the destination holds where they are; `XX` moves only members the destination holds |
| `ZRANDMEMBER` | `ZRANDMEMBER key [count [WITHSCORES]]` | Return random members; positive count = distinct, negative = with repetition; a count of the size or more returns all members, highest score first. Walks the member table up to the last member it picks (no index by position yet), so it costs more the bigger the set |
| `ZSCAN` | `ZSCAN key cursor [MATCH pattern] [COUNT count] [NOSCORES]` | Cursor-based iteration over members and scores; `NOSCORES` returns members only. Cursors are stable positions, as for `SCAN` |
| `ZDIFF` | `ZDIFF numkeys key [key ...] [WITHSCORES]` | Return members in first set not in subsequent sets |
| `ZDIFFSTORE` | `ZDIFFSTORE destination numkeys key [key ...]` | Store ZDIFF result |
| `ZINTER` | `ZINTER numkeys key [key ...] [WEIGHTS ...] [AGGREGATE SUM\|MIN\|MAX\|COUNT] [WITHSCORES]` | Return intersection of sorted sets; `AGGREGATE COUNT` (Redis 8.8) scores each member by the number of input sets it is in |
| `ZINTERSTORE` | `ZINTERSTORE destination numkeys key [key ...] [WEIGHTS ...] [AGGREGATE SUM\|MIN\|MAX\|COUNT]` | Store ZINTER result |
| `ZINTERCARD` | `ZINTERCARD numkeys key [key ...] [LIMIT limit]` | Return cardinality of intersection |
| `ZUNION` | `ZUNION numkeys key [key ...] [WEIGHTS ...] [AGGREGATE SUM\|MIN\|MAX\|COUNT] [WITHSCORES]` | Return union of sorted sets; `AGGREGATE COUNT` (Redis 8.8) scores each member by the number of input sets it is in |
| `ZUNIONSTORE` | `ZUNIONSTORE destination numkeys key [key ...] [WEIGHTS ...] [AGGREGATE SUM\|MIN\|MAX\|COUNT]` | Store ZUNION result |
| `ZREMRANGEBYSCORE` | `ZREMRANGEBYSCORE key min max` | Remove members with scores in range |
| `ZREMRANGEBYRANK` | `ZREMRANGEBYRANK key start stop` | Remove members by index range |
| `ZREMRANGEBYLEX` | `ZREMRANGEBYLEX key min max` | Remove members in lexicographical range |

---

## Bitmap commands

Bitmap commands operate on strings as arrays of bits. Bitmaps are not a separate type — they are stored as `string` values and reported as type `string` by the `TYPE` command. Bit ordering within each byte is big-endian (MSB first): bit offset 0 is the most significant bit of byte 0.

| Command | Syntax | Description |
|---------|--------|-------------|
| `GETBIT` | `GETBIT key offset` | Return the bit value (0 or 1) at `offset`; returns 0 if key missing or offset beyond string length |
| `SETBIT` | `SETBIT key offset value` | Set or clear the bit at `offset`; auto-extends the string with zero bytes if needed; returns the old bit value; AOF-logged |
| `BITCOUNT` | `BITCOUNT key [start end [BYTE \| BIT]]` | Count the number of set bits; without range counts the whole string; `BYTE` mode (default) treats start/end as byte indices; `BIT` mode treats them as bit indices; negative indices count from the end |
| `BITPOS` | `BITPOS key bit [start [end [BYTE \| BIT]]]` | Find the position of the first set (1) or clear (0) bit; returns -1 if not found; for clear-bit search with no explicit end, returns the first bit past the string |
| `BITRANGEINTARRAY` | `BITRANGEINTARRAY key start end [BYTE \| BIT] [LIMIT count] [ZEROS]` | The offsets of the set bits in the range, or of the clear bits with `ZEROS` (Redis 8.12); the range is read as `BITPOS` reads one with an explicit end and cut to the string, so an empty string or a range past its end gives none; `LIMIT` stops after that many offsets, in `BYTE` units at the end of the byte, and `LIMIT 0` gives none |
| `BITOP` | `BITOP <AND \| OR \| XOR \| NOT> destkey key [key ...]` | Perform a bitwise operation across one or more source keys and store the result at `destkey`; shorter strings are zero-padded; `NOT` requires exactly one source key; returns the length of the destination string in bytes; AOF-logged |
| `BITFIELD` | `BITFIELD key [GET encoding offset] [OVERFLOW <WRAP \| SAT \| FAIL>] [SET encoding offset value] [INCRBY encoding offset increment] [...]` | Perform arbitrary bitfield integer operations in a single call; encoding is `u<n>` for unsigned or `i<n>` for signed where n is the bit width (1–63 for unsigned, 1–64 for signed); `SET` returns the old value; `INCRBY` returns the new value; `OVERFLOW` controls wrap-around behaviour for the subsequent operations; multiple subcommands return an array of results; AOF-logged |
| `BITFIELD_RO` | `BITFIELD_RO key [GET encoding offset [GET encoding offset ...]]` | Read-only variant of `BITFIELD`; only `GET` subcommands are accepted |

---

## HyperLogLog commands

HyperLogLog commands provide probabilistic cardinality estimation using ~12KB of memory per key, or less for a small one kept sparse under `hll-write-format redis-sparse`. The standard error is 0.81%. HyperLogLog values are stored as `string` values and reported as type `string` by the `TYPE` command. New values use KiviDB's own dense encoding (16384 registers, 6 bits each) by default, Redis's dense encoding with `hll-write-format redis`, or Redis's sparse encoding while small with `hll-write-format redis-sparse`; values copied from Redis keep Redis's dense or sparse encoding. `PFMERGE` and multi-key `PFCOUNT` refuse to combine the two formats (see [PERSISTENCE.md](docs/PERSISTENCE.md)).

| Command | Syntax | Description |
|---------|--------|-------------|
| `PFADD` | `PFADD key [element [element ...]]` | Add one or more elements to the HyperLogLog; creates the key if it does not exist; returns 1 if the internal representation was modified (cardinality estimate changed), 0 otherwise; calling with no elements creates the key (returns 1) or is a no-op if it exists (returns 0); AOF-logged |
| `PFCOUNT` | `PFCOUNT key [key ...]` | Return the approximated cardinality of the set observed by the HyperLogLog at `key`; with multiple keys, returns the cardinality of the union by merging into a temporary HyperLogLog without persisting it |
| `PFMERGE` | `PFMERGE destkey [sourcekey [sourcekey ...]]` | Merge one or more source HyperLogLogs into `destkey` by taking the element-wise maximum of all registers; missing source keys are treated as empty; AOF-logged |

### Debug and testing commands

| Command | Syntax | Description |
|---------|--------|-------------|
| `PFDEBUG GETREG` | `PFDEBUG GETREG key` | Return an array of all 16384 register values (0–63) for the HyperLogLog at `key`; useful for inspecting which registers have been set and to what depth |
| `PFDEBUG DECODE` | `PFDEBUG DECODE key` | Return a human-readable summary of the HyperLogLog internal state including encoding, register count, number of non-zero registers, maximum register value, and current cardinality estimate |
| `PFDEBUG ENCODING` | `PFDEBUG ENCODING key` | Return the encoding type of the value (`dense`, or `sparse` for a Redis-format value that is still sparse) |
| `PFDEBUG TODENSE` | `PFDEBUG TODENSE key` | Convert a sparse (Redis-format) value to the dense encoding, as in Redis; returns 1 if it converted, 0 if the value was already dense |
| `PFDEBUG RESET` | `PFDEBUG RESET key` | Zero all registers and invalidate the cached cardinality, effectively resetting the HyperLogLog to empty while keeping the key; AOF-logged |
| `PFSELFTEST` | `PFSELFTEST` | Run internal correctness tests of the HyperLogLog implementation: verifies empty cardinality returns 0, estimation accuracy is within 2% for 10,000 elements, and register encode/decode round-trips correctly; returns OK on success or an error describing the failure |

---

## Geospatial commands

Geospatial commands operate on geographic coordinates. Geo indexes are stored as sorted sets where the score is a 52-bit geohash (interleaved longitude and latitude bits encoded as a float); they are reported as type `zset` by the `TYPE` command. Longitude must be in the range −180 to 180; latitude is restricted to approximately −85.05 to 85.05 (the Web Mercator projection limit). Distances are computed using the Haversine formula against an Earth radius of 6372797.56m.

### Core commands

| Command | Syntax | Description |
|---------|--------|-------------|
| `GEOADD` | `GEOADD key [NX \| XX] [CH] longitude latitude member [longitude latitude member ...]` | Add one or more members to a geospatial index; `NX` only adds new members (never updates existing); `XX` only updates existing members (never adds new); `CH` changes the return value from count-of-added to count-of-added-plus-changed; returns count of added members (or changed members with `CH`); AOF-logged |
| `GEODIST` | `GEODIST key member1 member2 [M \| KM \| FT \| MI]` | Return the distance between two members; default unit is metres (`M`); returns nil if either member is missing |
| `GEOPOS` | `GEOPOS key [member [member ...]]` | Return `[longitude, latitude]` pairs for each member; nil for missing members |
| `GEOHASH` | `GEOHASH key [member [member ...]]` | Return the standard 11-character base32 geohash string for each member; nil for missing members |

### Search commands

| Command | Syntax | Description |
|---------|--------|-------------|
| `GEOSEARCH` | `GEOSEARCH key <<FROMMEMBER member \| FROMLONLAT longitude latitude> <BYRADIUS radius <M \| KM \| FT \| MI> \| BYBOX width height <M \| KM \| FT \| MI>> \| BYPOLYGON vertices longitude latitude [longitude latitude ...]> [ASC \| DESC] [COUNT count [ANY]] [WITHCOORD] [WITHDIST] [WITHHASH]` | Query members inside a circle or axis-aligned box; `FROMMEMBER` uses an existing member as the centre; `FROMLONLAT` uses explicit coordinates; `BYRADIUS` filters by great-circle distance; `BYBOX` filters by an axis-aligned bounding rectangle; `BYPOLYGON`, as in Valkey 9, by a polygon of three corners or more, whose sides are straight on the map of longitudes and latitudes and do not cross the 180th meridian: it takes no `FROM…`, and distances are in metres from the middle of its corners; results are sorted nearest-first by default; `WITHDIST` appends the distance in the requested unit; `WITHCOORD` appends the decoded `[lon, lat]`; `WITHHASH` appends the raw integer geohash score |
| `GEOSEARCHSTORE` | `GEOSEARCHSTORE destination source <<FROMMEMBER member \| FROMLONLAT longitude latitude> <BYRADIUS radius <M \| KM \| FT \| MI> \| BYBOX width height <M \| KM \| FT \| MI>> \| BYPOLYGON vertices longitude latitude [longitude latitude ...]> [ASC \| DESC] [COUNT count [ANY]] [STOREDIST]` | Same search as `GEOSEARCH` but writes the results into `destination` as a sorted set; without `STOREDIST` the score is the geohash (so the destination is itself a valid geo index); with `STOREDIST` the score is the distance in the requested unit; returns the number of members stored; AOF-logged |

### Legacy commands

These commands are deprecated as of Redis 6.2 in favour of `GEOSEARCH` and `GEOSEARCHSTORE` but remain fully supported for client compatibility.

| Command | Syntax | Description |
|---------|--------|-------------|
| `GEORADIUS` | `GEORADIUS key longitude latitude radius <M \| KM \| FT \| MI> [WITHCOORD] [WITHDIST] [WITHHASH] [COUNT count [ANY]] [ASC \| DESC] [STORE key \| STOREDIST key]` | Query members within a radius of explicit coordinates; `STORE` writes results to a destination key as a geo index; `STOREDIST` writes with distance scores; AOF-logged when `STORE` or `STOREDIST` is used |
| `GEORADIUS_RO` | `GEORADIUS_RO key longitude latitude radius <M \| KM \| FT \| MI> [WITHCOORD] [WITHDIST] [WITHHASH] [COUNT count [ANY]] [ASC \| DESC]` | Read-only variant of `GEORADIUS`; does not support `STORE` or `STOREDIST` |
| `GEORADIUSBYMEMBER` | `GEORADIUSBYMEMBER key member radius <M \| KM \| FT \| MI> [WITHCOORD] [WITHDIST] [WITHHASH] [COUNT count [ANY]] [ASC \| DESC] [STORE key \| STOREDIST key]` | Query members within a radius of an existing member; supports `STORE` and `STOREDIST`; AOF-logged when storing |
| `GEORADIUSBYMEMBER_RO` | `GEORADIUSBYMEMBER_RO key member radius <M \| KM \| FT \| MI> [WITHCOORD] [WITHDIST] [WITHHASH] [COUNT count [ANY]] [ASC \| DESC]` | Read-only variant of `GEORADIUSBYMEMBER`; does not support `STORE` or `STOREDIST` |

---

## Stream commands

Stream commands operate on append-only log data structures. Reported as type `stream` by the `TYPE` command.

### Core commands

| Command | Syntax | Description |
|---------|--------|-------------|
| `XADD` | `XADD key [NOMKSTREAM] [KEEPREF \| DELREF \| ACKED] [IDMPAUTO producer-id \| IDMP producer-id idempotent-id] [MAXLEN\|MINID [=\|~] threshold [LIMIT count]] *\|id field value [...]` | Append an entry; `*` auto-generates ID as `ms-seq`; NOMKSTREAM skips creation if key absent; MAXLEN/MINID trim the stream after insert, and `KEEPREF` / `DELREF` / `ACKED` say what trimming does with entries consumer groups still reference. `IDMP` / `IDMPAUTO` (Redis 8.6) make the add idempotent: a retry by the same producer with the same id — or, with `IDMPAUTO`, the same content — adds nothing and returns the original entry's ID |
| `XLEN` | `XLEN key` | Return the number of entries |
| `XRANGE` | `XRANGE key start end [COUNT count]` | Return entries with IDs in `[start, end]`; `-` and `+` are open bounds; bare `ms` expands to `ms-0` / `ms-MAXSEQ` |
| `XREVRANGE` | `XREVRANGE key end start [COUNT count]` | Same as XRANGE but in reverse order |
| `XREAD` | `XREAD [COUNT count] [MAXCOUNT maxcount] [MAXSIZE maxsize] [BLOCK ms] STREAMS key [key ...] id [id ...]` | Read new entries across multiple streams; `$` means entries added after this call and `+` the last entry; BLOCK suspends until new data arrives or timeout. `COUNT` is per stream; `MAXCOUNT` and `MAXSIZE` (Redis 8.10) cap the entries and the bytes of the whole reply |
| `XDEL` | `XDEL key id [id ...]` | Delete entries by ID; returns count deleted |
| `XDELEX` | `XDELEX key [KEEPREF \| DELREF \| ACKED] IDS numids id [id ...]` | Delete entries with control over consumer-group references (Redis 8.2). Per id: `-1` no such entry, `1` deleted, `2` kept because a group still references it (`ACKED` only). `KEEPREF` (default) deletes and leaves pending-list references; `DELREF` deletes and removes them from every group; `ACKED` deletes only an entry every group has read and acknowledged. The policy may also follow the `IDS` block; `REF` is accepted as an older name for `ACKED` |
| `XTRIM` | `XTRIM key MAXLEN\|MINID [=\|~] threshold [LIMIT count] [KEEPREF \| DELREF \| ACKED]` | Trim stream by length or minimum ID. With `~` trimming is approximate, removing whole nodes of `stream-node-max-entries` entries, and `LIMIT` caps how many are removed (an error without `~`, as in Redis). `KEEPREF` (default) leaves consumer groups' pending references to trimmed entries, `DELREF` removes them, `ACKED` stops at the first entry not yet acknowledged by every group |
| `XSETID` | `XSETID key last-id [ENTRIESADDED n] [MAXDELETEDID id]` | Set the stream's last-generated ID and metadata |
| `XINFO STREAM` | `XINFO STREAM key [FULL [COUNT n]]` | Return stream metadata |

### Consumer group commands

| Command | Syntax | Description |
|---------|--------|-------------|
| `XGROUP CREATE` | `XGROUP CREATE key group id\|$ [MKSTREAM] [ENTRIESREAD n]` | Create a consumer group; `$` starts from the latest entry; MKSTREAM creates the key if absent |
| `XGROUP DESTROY` | `XGROUP DESTROY key group` | Delete a consumer group and its PEL |
| `XGROUP SETID` | `XGROUP SETID key group id\|$ [ENTRIESREAD n]` | Set the group's last-delivered ID, and optionally its entries-read counter |
| `XGROUP CREATECONSUMER` | `XGROUP CREATECONSUMER key group consumer` | Explicitly create a consumer |
| `XGROUP DELCONSUMER` | `XGROUP DELCONSUMER key group consumer` | Delete a consumer and remove its pending entries |
| `XREADGROUP` | `XREADGROUP GROUP group consumer [COUNT n] [MAXCOUNT n] [MAXSIZE n] [BLOCK ms] [CLAIM min-idle-time] [NOACK] STREAMS key [key ...] id [id ...]` | Read new (`>`) or pending (specific ID) entries for a consumer; NOACK skips PEL tracking. `CLAIM` (Redis 8.4) also takes over entries pending for other consumers that have been idle that long, ahead of new ones; every entry then carries its idle time and delivery count. A group that does not exist is a `NOGROUP` error |
| `XACK` | `XACK key group id [id ...]` | Acknowledge processed entries; removes from PEL |
| `XNACK` | `XNACK key group <SILENT \| FAIL \| FATAL> IDS numids id [id ...] [RETRYCOUNT count] [FORCE]` | Release pending entries back to the group PEL without acknowledging, for immediate re-delivery. SILENT decrements the delivery counter, FAIL leaves it, FATAL pins it to LLONG_MAX; RETRYCOUNT overrides. FORCE creates unowned entries for non-pending IDs that exist in the stream |
| `XPENDING` | `XPENDING key group [[IDLE ms] start end count [consumer]]` | Return pending entry summary or detail list |
| `XCLAIM` | `XCLAIM key group consumer min-idle-time id [id ...] [IDLE ms] [TIME ms] [RETRYCOUNT n] [FORCE] [JUSTID] [LASTID id]` | Claim ownership of pending entries idle longer than min-idle-time |
| `XAUTOCLAIM` | `XAUTOCLAIM key group consumer min-idle-time start [COUNT count] [JUSTID]` | Scan and claim idle pending entries starting from `start` |
| `XINFO GROUPS` | `XINFO GROUPS key` | List consumer groups with metadata |
| `XINFO CONSUMERS` | `XINFO CONSUMERS key group` | List consumers in a group with idle time and pending count |
| `XACKDEL` | `XACKDEL key group [KEEPREF \| DELREF \| ACKED] IDS numids id [id ...]` | Acknowledge and delete entries in one step (Redis 8.2). Per id: `-1` not pending in this group, `1` acknowledged and deleted (or already gone), `2` acknowledged but kept because another group still references it (`ACKED` only). Policies as for `XDELEX`. The bare form `XACKDEL key group id [id ...]` is still accepted |
| `XCFGSET` | `XCFGSET key field value [field value ...]` | Set per-stream configuration; supported fields: `MAX-ENTRIES n` (persistent trim policy applied on every XADD, `0` clears the policy), `MAX-DELETED-ENTRY-ID id` (advance the tracked max deleted ID, never moves backwards), `IDMP-DURATION seconds` and `IDMP-MAXSIZE n` (how long, and how many, idempotent ids are remembered per producer; defaults from `stream-idmp-duration` / `stream-idmp-maxsize`) |

A consumer-group read changes the group, so `XREADGROUP`, `XCLAIM` and
`XAUTOCLAIM` are replicated and logged as the changes they made (who owns
which entry, delivered how many times, when), not as the command: a replica's
pending lists match its master's exactly.

---

## Time Series commands (TS.*)

KiviDB implements the RedisTimeSeries command surface. Time series are stored natively as a sorted `BTreeMap<timestamp_ms, f64>` per key, giving O(log N) insert and O(k) range queries. A global label index enables O(matching keys) cross-series queries without full scans.

### Data lifecycle

| Command | Syntax | Description |
|---------|--------|-------------|
| `TS.CREATE` | `TS.CREATE key [RETENTION ms] [ENCODING COMPRESSED\|UNCOMPRESSED] [CHUNK_SIZE size] [DUPLICATE_POLICY BLOCK\|FIRST\|LAST\|MIN\|MAX\|SUM] [IGNORE maxTimeDiff maxValDiff] [LABELS label value ...]` | Create a new time series. `ENCODING` and `CHUNK_SIZE` (a multiple of 8 from 48 to 1048576) are what `TS.INFO` reports — storage is always BTreeMap. Without `DUPLICATE_POLICY`, a series (made here or by `TS.ADD`) takes `ts-duplicate-policy`: `last` unless set; RedisTimeSeries's default is `block`. `IGNORE` suppresses duplicate/near-duplicate samples within the given time and value thresholds. See [Time series options](#time-series-options) |
| `TS.ALTER` | `TS.ALTER key [RETENTION ms] [CHUNK_SIZE size] [DUPLICATE_POLICY policy] [IGNORE maxTimeDiff maxValDiff] [LABELS label value ...]` | Update retention, chunk size, duplicate policy, ignore thresholds, or labels; what is given is set, `RETENTION 0` and `LABELS` with no pairs too. Updating labels atomically rebuilds the label index |
| `TS.DEL` | `TS.DEL key fromTimestamp toTimestamp` | Delete all samples in the inclusive timestamp range. Returns the count of deleted samples. The compactions of the series (`TS.CREATERULE`) follow: a bucket is aggregated again from the samples it has left, or removed when it has none. Refused when a bucket it deletes from starts before what the series' `RETENTION` keeps, or when aggregating one again needs samples that were trimmed |

### Adding samples

| Command | Syntax | Description |
|---------|--------|-------------|
| `TS.ADD` | `TS.ADD key timestamp value [RETENTION ms] [ENCODING ...] [CHUNK_SIZE size] [DUPLICATE_POLICY policy] [ON_DUPLICATE policy] [IGNORE maxTimeDiff maxValDiff] [LABELS label value ...]` | Append a sample. Use `*` for current time. Auto-creates the key if absent, with the options given. The options come after the value, as in Redis: before it they are read as the timestamp and the value (`ERR TSDB: invalid timestamp`). `ON_DUPLICATE` is the policy for this sample alone; KiviDB's older `ON DUPLICATE policy`, and `DUPLICATE_POLICY`, make it the series' own. `IGNORE` suppresses duplicate/near-duplicate samples within the thresholds; an ignored sample is not stored, replies with the series' last timestamp, and changes nothing. A sample the policy refuses changes nothing. Returns the stored timestamp |
| `TS.MADD` | `TS.MADD key timestamp value [key timestamp value ...]` | Append samples to one or more series in a single call. Auto-creates missing series. Applies each series' duplicate policy and IGNORE settings. Returns an array of stored timestamps |
| `TS.INCRBY` | `TS.INCRBY key value [TIMESTAMP timestamp] [RETENTION ms] [CHUNK_SIZE size] [DUPLICATE_POLICY policy] [LABELS label value ...]` | Add a new sample equal to the last sample's value plus the given increment, at or after the last one, replacing its value at the same timestamp. Creates the series at 0 if absent, with the options given; an existing series keeps its own. Trims to the retention |
| `TS.DECRBY` | `TS.DECRBY key value [TIMESTAMP timestamp] [RETENTION ms] [CHUNK_SIZE size] [DUPLICATE_POLICY policy] [LABELS label value ...]` | Add a new sample equal to the last sample's value minus the given decrement; as `TS.INCRBY` |

#### Time series options

- `CHUNK SIZE size`, `ON DUPLICATE policy` and `DUPLICATE POLICY policy`, KiviDB's spellings before 1.2.1, are still accepted.
- A word that is no option is passed over, and the options after it are read, as in RedisTimeSeries.
- A sample time of `-0` is refused by `TS.ADD`, `TS.MADD`, `TS.INCRBY` and `TS.DECRBY`, as RedisTimeSeries refuses it.
- A series keeps its labels in the order they were given; `TS.INFO`, `TS.MGET`, `TS.MRANGE` and `TS.MREVRANGE` list them so. Over RESP2 `TS.GET`, `TS.RANGE`, `TS.MGET`, `TS.MRANGE` and their `REV` forms write a value as RedisTimeSeries writes it (`1E-1` for a value below 1, `Infinity` for an infinite sum); RESP3 replies are not affected.
- `IGNORE maxTimeDiff maxValDiff` suppresses samples within `maxTimeDiff` (ms) and `maxValDiff` of the last sample when duplicate policy is `LAST` (or when `ON_DUPLICATE LAST` is specified). An ignored sample is not stored, does not feed replicas or the AOF, and replies with the series' last timestamp. Only a timestamp at or after the last stored sample qualifies for ignore filtering (an older timestamp is never ignored). `TS.ADD` to an existing series does not override the series' configured `IGNORE` settings. `TS.MADD` applies each series' own `IGNORE` settings. `TS.INCRBY` / `TS.DECRBY` do not run the filter. `ts-ignore-max-time-diff` and `ts-ignore-max-val-diff` are accepted and do nothing yet: a series made without `IGNORE` has none (both 0), where RedisTimeSeries gives it these settings.
- A `LABELS` list ends at the next option's name (`ON`, `CHUNK` and `DUPLICATE` only when followed by their second word). RedisTimeSeries takes every word after `LABELS` as a label, and finds options anywhere: its `LABELS a b RETENTION 5` has the labels `a=b` and `RETENTION=5` and a retention of 5; KiviDB's has the label `a=b` and a retention of 5.

### Querying

| Command | Syntax | Description |
|---------|--------|-------------|
| `TS.GET` | `TS.GET key [LATEST]` | Return the sample with the highest timestamp. Returns an empty array for an empty series, an error where there is no key |
| `TS.MGET` | `TS.MGET [LATEST] [WITHLABELS \| SELECTED_LABELS label ...] FILTER <filters>` | Return the latest sample from each series matching the label filters, by key. A selected label a series does not have is null. A map by key in RESP3, with the labels as a map |
| `TS.RANGE` | `TS.RANGE key fromTimestamp toTimestamp [LATEST] [FILTER_BY_TS ts ...] [FILTER_BY_VALUE min max] [COUNT count] [[ALIGN value] AGGREGATION agg[,agg ...] bucketDuration [BUCKETTIMESTAMP bt] [EMPTY]]` | Query a range in forward (ascending) order. Several aggregators can be given, comma-separated (Redis 8.8): each row then carries one value per aggregator. Without `EMPTY`, a bucket is there when an aggregator counts one of its samples: a NaN for `countNaN`, any for `countAll`, a number for the others |
| `TS.REVRANGE` | `TS.REVRANGE key fromTimestamp toTimestamp [...]` | Query a range in reverse (descending) order. Accepts the same options as `TS.RANGE` |
| `TS.MRANGE` | `TS.MRANGE fromTimestamp toTimestamp [LATEST] [FILTER_BY_TS ts ...] [FILTER_BY_VALUE min max] [WITHLABELS \| SELECTED_LABELS label ...] [COUNT count] [[ALIGN value] AGGREGATION agg[,agg ...] bucketDuration] [EXCLUDEEMPTY] FILTER <filters> [GROUPBY label REDUCE reducer]` | Query a range across multiple series matching label filters, in forward order. `EXCLUDEEMPTY` (Redis 8.10) leaves out series with no samples in the range |
| `TS.MREVRANGE` | `TS.MREVRANGE fromTimestamp toTimestamp [...]` | Query a range across multiple series in reverse order. Accepts the same options as `TS.MRANGE` |
| `TS.INFO` | `TS.INFO key [DEBUG]` | Return metadata for a series: totalSamples, memoryUsage, firstTimestamp, lastTimestamp, retentionTime, chunkCount, chunkSize, chunkType, duplicatePolicy, labels, sourceKey (the series it is a compaction of, or nil), rules, ignoreMaxTimeDiff, ignoreMaxValDiff; with `DEBUG`, keySelfName and Chunks too. A map in RESP3, labels and rules included. The chunks are those the samples fill at 16 bytes each, since KiviDB keeps none; chunkType is the `ENCODING` given |
| `TS.QUERYINDEX` | `TS.QUERYINDEX <filters>` | Return all time series keys matching the given label filters. Results are sorted; a set in RESP3 |
| `TS.NRANGE` | `TS.NRANGE numkeys key [key ...] fromTimestamp toTimestamp [same options as TS.RANGE]` | Query the same range over several named series and join the results by timestamp (Redis 8.10): one row per timestamp any of them reports, with a value — or `NaN` — for each key, in the order given |
| `TS.NREVRANGE` | `TS.NREVRANGE numkeys key [key ...] fromTimestamp toTimestamp [...]` | `TS.NRANGE` in reverse order |
| `TS.READ` | `TS.READ key timestamp [BLOCK milliseconds min_count] [MAX_COUNT max_count]` | The samples at or after a timestamp, oldest first (Redis 8.10) — for following a series. In place of a timestamp: `-` the earliest sample, `+` the latest (included), `$` only samples added from now on. With `BLOCK` it waits until `min_count` of them exist or the timeout passes |
| `TS.QUERYLABELS` | `TS.QUERYLABELS <LABELS \| VALUES label> [FILTER filter ...]` | The label names in use, or the values of one label, across the series matching the filters (Redis 8.10) |

### Compaction rules

| Command | Syntax | Description |
|---------|--------|-------------|
| `TS.CREATERULE` | `TS.CREATERULE sourceKey destKey AGGREGATION agg bucketDuration [alignTimestamp]` | Create a compaction rule from source to destination. A bucket is written to the destination once it has closed (when the first sample of a later bucket arrives), and again if a sample is added to it after; the bucket still open is reported only with `LATEST`, as in RedisTimeSeries. A destination has one source. A source holds the samples of every bucket that reaches into its `RETENTION`, and of the open one, so a retention shorter than the bucket takes the memory of a whole bucket; readers see what the retention keeps. They are let go of with the last rule (`TS.DELETERULE`): delete the rule before the destination |
| `TS.DELETERULE` | `TS.DELETERULE sourceKey destKey` | Delete a compaction rule |

### Supported aggregation functions

`AVG`, `FIRST`, `LAST`, `MIN`, `MAX`, `SUM`, `RANGE` (max−min), `COUNT`, `STD.P` (population std dev), `STD.S` (sample std dev), `VAR.P`, `VAR.S`, `TWA` (time-weighted average, falls back to AVG), `COUNTNAN` (the NaN samples in the bucket), `COUNTALL` (every sample, NaN included).

A sample's value may be `NaN` (Redis 8.6). The numeric aggregators skip NaN samples; `COUNT` counts the others

### Label filter syntax

Used by `TS.QUERYINDEX`, `TS.MGET`, `TS.MRANGE`, `TS.MREVRANGE`:

| Filter | Meaning |
|--------|---------|
| `l=v` | Label equals value |
| `l!=v` | Label does not equal value |
| `l=` | Label is absent |
| `l!=` | Label is present |
| `l=(v1,v2,...)` | Label value is in the set |
| `l!=(v1,v2,...)` | Label value is not in the set |

### Design notes

- Retention is enforced on every `TS.ADD` using `BTreeMap::split_off` — O(log N), not O(N)
- The label index (`label=value → Set<key>`) is updated atomically on `TS.CREATE`, `TS.ALTER`, and `TS.ADD`. `TS.MRANGE` / `TS.QUERYINDEX` use it to seed candidates from the first `l=v` filter, then apply remaining filters in memory
- A global `SharedTsIndex` (separate from the main KV shards) is shared across all connections via `Arc<RwLock<_>>`
- `TS.ADD` auto-creates the series without a second shard lock: the `Arc<RwLock<TsInner>>` is cloned before the map lock is dropped

---

## Bloom filter commands (BF.*)

Scalable Bloom filters, as Redis 8 has them built in (formerly RedisBloom).
Replies and errors are Redis 8.10's, in RESP2 and RESP3. A filter is laid out
as Redis lays it out, so one moved from Redis (an RDB file, a full sync from a
Redis master, `RESTORE`/`MIGRATE`, `BF.LOADCHUNK`) answers as it did there, and
`BF.SCANDUMP` and `DUMP` give what Redis can load. `TYPE` is `MBbloom--`.

| Command | Syntax | Notes |
|---------|--------|-------|
| `BF.RESERVE` | `BF.RESERVE key error_rate capacity [EXPANSION expansion] [NONSCALING]` | Make an empty filter. Error rate in (0, 1), taken as 0.25 when above it; capacity 1 to 2^30; expansion 0 to 32768, where 0 makes a filter that does not scale |
| `BF.ADD` | `BF.ADD key item` | `1` if the item was new, `0` if it may have been there (`#t`/`#f` in RESP3). Makes the filter with the `bf-*` settings if the key is missing |
| `BF.MADD` | `BF.MADD key item [item ...]` | One reply per item. At an item a full non-scaling filter cannot take, the reply ends with that item's error |
| `BF.INSERT` | `BF.INSERT key [CAPACITY capacity] [ERROR error] [EXPANSION expansion] [NOCREATE] [NONSCALING] ITEMS item [item ...]` | `BF.MADD` that makes the filter with these parameters; `NOCREATE` refuses a missing key (`ERR not found`) |
| `BF.EXISTS` | `BF.EXISTS key item` | `0` for a missing key, and for a key of another type, as in Redis |
| `BF.MEXISTS` | `BF.MEXISTS key item [item ...]` | One reply per item |
| `BF.INFO` | `BF.INFO key [CAPACITY \| SIZE \| FILTERS \| ITEMS \| EXPANSION]` | `Size` is Redis's reckoning of a filter's size; `MEMORY USAGE` gives what it takes here |
| `BF.CARD` | `BF.CARD key` | Items added; `0` for a missing key |
| `BF.SCANDUMP` | `BF.SCANDUMP key iterator` | Iterator 0 gives the header, then chunks of at most 16 MB; `[0, ""]` is the end |
| `BF.LOADCHUNK` | `BF.LOADCHUNK key iterator data` | Restore, in order, the chunks `BF.SCANDUMP` gave (from KiviDB or Redis) |
| `BF.DEBUG` | `BF.DEBUG key` | Each layer's bytes, bits, hashes, capacity, items and error rate |

Settings (`CONFIG SET`, the config file): `bf-error-rate` (0.01),
`bf-initial-size` (100) and `bf-expansion-factor` (2) are what `BF.ADD`,
`BF.MADD` and `BF.INSERT` make a missing filter with, and `bf-expansion-factor`
what `BF.RESERVE` takes without `EXPANSION`. Such a filter is sent to replicas
and the AOF naming what it took, so a replica or a replay with other settings
makes the same filter. `bloom-max-filter-bytes` (512 MiB; KiviDB's own, with
units as `maxmemory` takes them) is the most one filter a client's commands
make or grow may take; replication, the AOF and loads are not held to it.

### Differences from Redis

- `COPY` copies a filter; Redis refuses it.
- A filter made before RedisBloom 2.0 (32-bit hashes) is not loaded.
- Size limits: a client's command does not make or grow a filter over
  `bloom-max-filter-bytes` (512 MiB unless raised) or 65,536 hashes in all
  its layers (`ERR filter is too large`); it still answers from, and adds
  to the layers of, a filter loaded past them. No filter of more than 2048
  layers or 600,000 hashes in all is made, grown or loaded. Redis has no
  such limit, and grows none past these. Nor is one the system will not
  allocate. Replication, the AOF, snapshots, RDB files and `RESTORE` are
  held only to the fixed limits, so a replica or a restart with a lower
  `bloom-max-filter-bytes` keeps every filter, and a filter Redis made
  loads.
- Per-command limit: `BF.MADD`, `BF.INSERT` and `BF.MEXISTS` stop at the item
  that would take the command past it, and the reply ends with `ERR command
  reached the per-command limit for Bloom filters; send fewer items per
  command` for that item. A write sends replicas and the AOF only the items
  it took. Commands of ordinary size are not affected.
- Under `maxmemory`, a client's command that would allocate more than is left
  evicts first under the policy, and is refused with `OOM ...` only if that is
  not enough. A command from a master or the AOF is not refused.
- A scaling filter that cannot grow any more (its error rate too small for
  another layer) answers `ERR problem inserting into filter`, as Redis does.
- `BF.LOADCHUNK`, `RESTORE` and the loaders check what they are given: a
  layer Redis could not have made (no capacity, a hash count that does not
  follow from its bits per item, flags of no known layout) is refused.
- `DUMP` payloads carry RDB version 9, so that every Redis since 6.0 can
  `RESTORE` them; the value is as Redis 8.10 writes it.

---

## Count-min sketch commands (CMS.*)

Count-min sketches, as Redis 8 has them built in (formerly RedisBloom). A
sketch is `depth` rows of `width` counters, of 4 bytes unless `CELL_SIZE` says
1, 2 or 8; an item's count is the
least of its counter in each row, never below what was added to it. Replies
and errors are Redis 8.12's, in RESP2 and RESP3, and so are the counts: items
are placed as Redis places them, so even counters items share agree with
Redis's. A sketch moved from Redis (an RDB file, a full sync from a Redis
master, `RESTORE`/`MIGRATE`) answers as it did there, and `DUMP` gives what
Redis can `RESTORE`. `TYPE` is `CMSk-TYPE`; the ACL category is `@cms`.

| Command | Syntax | Notes |
|---------|--------|-------|
| `CMS.INITBYDIM` | `CMS.INITBYDIM key width depth [CELL_SIZE 1\|2\|4\|8]` | Make an empty sketch. `CELL_SIZE` is the bytes of a counter (4): it counts up to 255, 65535, 2^32 − 1 or 2^63 − 1. `CMS: key already exists` for a key of any type |
| `CMS.INITBYPROB` | `CMS.INITBYPROB key error probability [CELL_SIZE 1\|2\|4\|8]` | Width `ceil(2 / error)`, depth `ceil(log10(probability) / log10(0.5))`, as Redis sizes them; both in (0, 1) |
| `CMS.INCRBY` | `CMS.INCRBY key item increment [item increment ...]` | One reply per item: its count after the increment, which may be negative. An item that would take one of its counters past what it holds, or below 0, is answered `CMS: INCRBY overflow` or `CMS: INCRBY underflow` and changes nothing; the others are added |
| `CMS.QUERY` | `CMS.QUERY key item [item ...]` | One count per item |
| `CMS.MERGE` | `CMS.MERGE destination numKeys source [source ...] [WEIGHTS weight [weight ...]]` | The destination (which must exist, and have the sources' width, depth and cell size) becomes the weighted sum of the sources; `CMS: MERGE overflow`, changing nothing, if a counter would be below 0 or above what it holds, or a product or a sum on the way passes a signed 64-bit number |
| `CMS.INFO` | `CMS.INFO key` | `width`, `depth`, `count` (the total added) and `cell_size`; a map in RESP3 |

### Differences from Redis

- `COPY` copies a sketch; Redis refuses it.
- Size limits: a sketch has at most 134,217,728 counters (512 MiB; half as
  many of 8 bytes) and 65,536 rows. `CMS.INITBYDIM` and `CMS.INITBYPROB` over them answer `CMS: sketch is
  too large (at most 134217728 counters and 65536 rows)`; a snapshot, RDB
  file or `RESTORE` payload with a larger sketch is refused. Redis has no
  limit. The limits are fixed, so a replica or a restart never refuses what
  a master made.
- Per-command limits: `CMS.INCRBY` and `CMS.QUERY` may visit at most 250,000
  counters (items × depth: some 35,000 items in a sketch of depth 7), and
  `CMS.MERGE` read at most 8,388,608 (sources × width × depth: two sources of
  4,194,304 counters), so that no command takes more than some tens of
  milliseconds. A command over its limit is refused before it starts, with
  `CMS: command reached the per-command limit; send fewer items per
  command`, and changes nothing. Replication and the AOF are not held to
  them.
- Under `maxmemory`, a client's `CMS.INITBYDIM`, `CMS.INITBYPROB`,
  `CMS.MERGE` or `CMS.INCRBY` (which copies counters a snapshot or a copy
  shares) that would allocate more than is left evicts first under the
  policy, before it takes its keys, and is refused with `OOM ...` only if
  that is not enough.
- `CMS.MERGE` names its sources as keys (as `ZUNIONSTORE` does), so ACL key
  patterns cover them and, in cluster mode, they must be in the
  destination's slot. Redis's `COMMAND INFO` names only the destination.
  It needs read permission on its sources and write permission on its
  destination; Redis checks only the destination, and lets read or write
  permission do.
- `DUMP` payloads carry RDB version 9, so every Redis since 6.0 can
  `RESTORE` them; the value is as Redis 8.10 writes it.

---

## Top-K commands (TOPK.*)

Top-K sketches, as Redis 8 has them built in (formerly RedisBloom): the `k`
items seen most often, kept by a HeavyKeeper sketch (`depth` rows of `width`
buckets, each a fingerprint and a count, a bucket of another item decaying
with probability `decay^count`) and a heap of the `k` largest. Replies and
errors are Redis 8.10's, in RESP2 and RESP3. With a decay of 1 nothing is left
to chance and every answer is Redis's; with a decay below 1, chance decides
which bucket decays, and KiviDB draws it from a generator each sketch keeps,
so answers are as good as Redis's (the same heavy hitters, within the same
error) but not bit for bit the same. A sketch moved from Redis (an RDB file, a
full sync from a Redis master, `RESTORE`/`MIGRATE`) answers as it did there,
and `DUMP` gives what Redis can `RESTORE`. `TYPE` is `TopK-TYPE`; the ACL
category is `@topk`.

| `TOPK.RESERVE` | `TOPK.RESERVE key topk [width depth decay]` | Width 8, depth 7, decay 0.9 unless given; decay in (0, 1]. `TopK: key already exists` for a key of any type |
| `TOPK.ADD` | `TOPK.ADD key item [item ...]` | For each item, the item it pushed out of the top k, or nil |
| `TOPK.INCRBY` | `TOPK.INCRBY key item increment [item increment ...]` | Increments 0 to 100,000. Items are taken in order; one with a bad increment, and every one after it, is answered with the error |
| `TOPK.QUERY` | `TOPK.QUERY key item [item ...]` | Whether each item is among the k kept (`#t`/`#f` in RESP3) |
| `TOPK.COUNT` | `TOPK.COUNT key item [item ...]` | Each item's count in its buckets; 0, as in Redis, for an item kept whose buckets count less than the least kept |
| `TOPK.LIST` | `TOPK.LIST key [WITHCOUNT]` | The items kept, the largest count first (those counted 0 left out) |
| `TOPK.INFO` | `TOPK.INFO key` | `k`, `width`, `depth` and `decay`; a map in RESP3 |

The commands go to replicas and the AOF as they came: each sketch draws its
chances from its own generator, saved with it, so a replica (one that attaches
late too: a full sync carries the generator), an AOF replay and a restart make
the master's choices and end with its sketch. `DUMP` writes Redis's format,
which has no place for the generator: a sketch restored from a `DUMP` payload
(`RESTORE`, and so `MIGRATE` and the move of a slot in cluster mode) starts
its generator afresh, as a new sketch's starts. From then on, below a decay of
1, it does not make the choices the original would have made, only choices as
good; its replicas still end with its sketch. `COPY` keeps the generator. A
count past 2^32 − 1 wraps, in the buckets and the heap, as Redis's does.


- With a decay below 1, the chances are KiviDB's (see above), not Redis's.
- Items are binary-safe: Redis cuts an item at its first zero byte when it
  names it in a reply.
- A `TOPK.INCRBY` with a bad increment before its last item is answered in
  full (that item and those after it with the error); Redis stops its reply
  part way, and the client waits for the rest.
- Size limits: `k` at most 65,536, at most 67,108,864 buckets (512 MiB) and
  65,536 rows. `TOPK.RESERVE` over them answers `TopK: sketch is too large
  (at most k 65536, 67108864 buckets and 65536 rows)`; a snapshot, RDB file
  or `RESTORE` payload with a larger sketch is refused. Redis has no limit.
- Per-command limit: a `TOPK.ADD` or `TOPK.INCRBY` may cost at most
  8,000,000 steps, an item costing its rows times 64 more than its
  increment, plus a sixteenth of `k` (some 17,000 items of `TOPK.ADD` at the
  default size, or eleven increments of 100,000 at depth 7), so that no
  command takes more than some tens of milliseconds; `TOPK.QUERY` and
  `TOPK.COUNT` likewise (an item costing one plus a sixteenth of `k`). A
  command over it is refused before it starts, with `TopK: command reached
  the per-command limit; send fewer items per command`. Replication and the
  AOF are not held to it.
- Under `maxmemory`, a client's `TOPK.RESERVE` that would allocate more than is
  left, or `TOPK.ADD` or `TOPK.INCRBY` that would copy what a snapshot or a
  copy shares, evicts first under the policy, before it takes its key, and is
  refused with `OOM ...` only if that is not enough.


## Cuckoo filter commands (CF.*)

Cuckoo filters, as Redis 8 has them built in (formerly RedisBloom): set
membership with deletes. A filter is a chain of sub-filters of buckets of
one-byte fingerprints; an item that finds no room is kicked about up to
`MAXITERATIONS` times, and then a sub-filter `EXPANSION` times larger is added.
Filters are laid out byte for byte as Redis lays them out, so replies are Redis
8.10's in RESP2 and RESP3, `CF.SCANDUMP` and `DUMP` give what Redis can load,
and a filter moved from Redis (an RDB file, a full sync from a Redis master,
`RESTORE`/`MIGRATE`, `CF.LOADCHUNK`) answers as it did there. `TYPE` is
`MBbloomCF`; the ACL category is `@cuckoo`.

| `CF.RESERVE` | `CF.RESERVE key capacity [BUCKETSIZE bucketsize] [MAXITERATIONS maxiterations] [EXPANSION expansion]` | Buckets `capacity / bucketsize` rounded up to a power of two; capacity at least twice the bucket size; expansion rounded up to a power of two, 0 for a filter that does not grow. A sub-filter is added when an item finds no room in its two buckets, which can be before `capacity` items: a filter of 200,000 with a bucket size of 2 adds one at about 133,000, as in Redis. Defaults from the `cf-*` settings |
| `CF.ADD` | `CF.ADD key item` | Makes the filter with the `cf-*` settings if the key is missing. `Filter is full` when it cannot grow |
| `CF.ADDNX` | `CF.ADDNX key item` | `0` if the item may be there already |
| `CF.INSERT` | `CF.INSERT key [CAPACITY capacity] [NOCREATE] ITEMS item [item ...]` | One reply per item: `1`, or `-1` for one there was no room for. Keywords are taken by their first letter, as Redis takes them |
| `CF.INSERTNX` | `CF.INSERTNX key [CAPACITY capacity] [NOCREATE] ITEMS item [item ...]` | `0` for an item that may be there |
| `CF.EXISTS` | `CF.EXISTS key item` | `0` for a missing key, and for a key of another type, as in Redis |
| `CF.MEXISTS` | `CF.MEXISTS key item [item ...]` | One reply per item |
| `CF.COUNT` | `CF.COUNT key item` | How many times its fingerprint is in its buckets |
| `CF.DEL` | `CF.DEL key item` | Deletes one copy; once deletes are over a tenth of the items, newer sub-filters' fingerprints are moved into older ones |
| `CF.COMPACT` | `CF.COMPACT key` | Moves fingerprints down into older sub-filters and frees the emptied newest ones |
| `CF.SCANDUMP` | `CF.SCANDUMP key iterator` | Iterator 0 gives the header, then chunks of at most 16 MiB; `[0, nil]` is the end, and the whole answer for a filter with no items |
| `CF.LOADCHUNK` | `CF.LOADCHUNK key iterator data` | Restore, in order, the chunks `CF.SCANDUMP` gave (from KiviDB or Redis) |
| `CF.INFO` | `CF.INFO key` | Redis's fields; a map in RESP3 |
| `CF.DEBUG` | `CF.DEBUG key` | One line of the filter's parameters |

Settings (`CONFIG SET`, the config file), with Redis's ranges: `cf-bucket-size`
(2), `cf-initial-size` (1024), `cf-expansion-factor` (1), `cf-max-iterations`
(20) and `cf-max-expansions` (32). A filter a command makes for want of one, or
a `CF.RESERVE` that took a setting, is sent to replicas and the AOF as a
`CF.RESERVE` naming every parameter, so a replica or a replay with other
settings makes the same filter. As in Redis, a client's add to a filter of
`cf-max-expansions` sub-filters or more is refused with `Maximum expansions
reached`, and `BUCKETSIZE` is bounded by half of `cf-initial-size`.


- `COPY` copies a filter; Redis refuses it.
- Size limits: at most 1 GiB in all a filter's sub-filters, and 99 of them,
  made, grown or loaded (`ERR filter is too large`). Redis has no limit on the
  bytes.
- Per-command limit: a `CF.INSERT`, `CF.INSERTNX` or `CF.MEXISTS` of many items
  may cost at most 8,000,000 steps (each item: its buckets in every
  sub-filter, and the kicks an add may take), reckoned before it starts; over
  it, `ERR command reached the per-command limit for Cuckoo filters; send fewer
  items per command`, and nothing is done. Replication and the AOF are not
  held to it.
- With `cf-max-expansions` 1, Redis makes a missing filter, refuses the add and
  keeps the filter; KiviDB refuses it without making the filter.
- `CF.SCANDUMP` of a sub-filter over 16 MiB gives it in 16 MiB pieces, each
  from where the last ended (and `CF.LOADCHUNK` puts each back there); Redis
  gives the same first 16 MiB for every piece. Chunks of smaller sub-filters
  are Redis's.
- A compaction (`CF.COMPACT`, or the one a `CF.DEL` starts when deletes pass a
  tenth of the items) does at most 15,000,000 steps, some 25 ms: a slot of a
  newer sub-filter is one, and a fingerprint in it the older sub-filters'
  slots it may look at. One that would go further stops where it is, keeping
  its newest sub-filter, and `CF.COMPACT` answers `OK`; it is the same on a
  replica and in a replay. Filters of some hundreds of thousands of
  fingerprints compact whole, as in Redis; Redis's compaction has no limit.
- Under `maxmemory`, a client's command that would allocate more than is left
  evicts first under the policy, before it takes its key, and is refused with
  `OOM ...` only if that is not enough.
- `DUMP` payloads carry RDB version 9, so every Redis since 6.0 can `RESTORE`
  them; the value is as Redis 8.10 writes it.


## t-digest commands (TDIGEST.*)

t-digests, as Redis 8 has them built in (formerly RedisBloom): quantiles,
ranks and CDFs of a stream of numbers in bounded space. Replies and errors are
Redis 8.10's in RESP2 and RESP3 (doubles as bulk strings in RESP2; `nan`, `inf`
and `-inf` as Redis spells them). The numbers are approximations within the
same bounds as Redis's, not bit for bit the same: KiviDB's digest is the
published merging digest (Dunning and Ertl), written from the paper. Where
nothing is approximated (few enough values that each is its own centroid) the
answers are Redis's. `TYPE` is `TDIS-TYPE`; the ACL category is `@tdigest`.

| `TDIGEST.CREATE` | `TDIGEST.CREATE key [COMPRESSION compression]` | Compression 100 unless given; capacity `6 × compression + 10` centroids, as in Redis |
| `TDIGEST.ADD` | `TDIGEST.ADD key value [value ...]` | Every value is read before any is added; finite values only |
| `TDIGEST.MERGE` | `TDIGEST.MERGE destination numkeys source [source ...] [COMPRESSION compression] [OVERRIDE]` | The destination becomes a digest of the compression given (else its own, else the largest of the sources') holding its values (unless `OVERRIDE`) and the sources' |
| `TDIGEST.RESET` | `TDIGEST.RESET key` | Empties it, keeping its compression |
| `TDIGEST.QUANTILE` | `TDIGEST.QUANTILE key quantile [quantile ...]` | `nan` for an empty digest |
| `TDIGEST.CDF` | `TDIGEST.CDF key value [value ...]` | |
| `TDIGEST.RANK` / `TDIGEST.REVRANK` | `TDIGEST.RANK key value [value ...]` | `-1` past the low (high) end, the count past the other, `-2` for an empty digest |
| `TDIGEST.BYRANK` / `TDIGEST.BYREVRANK` | `TDIGEST.BYRANK key rank [rank ...]` | `inf` (`-inf`) past the last rank |
| `TDIGEST.MIN` / `TDIGEST.MAX` | `TDIGEST.MIN key` | Exact |
| `TDIGEST.TRIMMED_MEAN` | `TDIGEST.TRIMMED_MEAN key low_cut_quantile high_cut_quantile` | The mean of the values from `floor(low · n)` to `ceil(high · n)`, as Redis takes them |
| `TDIGEST.INFO` | `TDIGEST.INFO key` | Redis's fields; a map in RESP3 |


- Answers are approximations within the same bounds as Redis's, not bit for
  bit the same: on streams of 200,000 values at compression 100, KiviDB's
  quantiles were closer to the true ones than Redis's at every quantile from
  0.1 to 0.9 measured (1.4 to 80 times), Redis's closer at 0.001 and 0.999 (see
  `scripts/checks/sketch/tdigest/README.md`).
- A query never changes a digest (Redis merges its unmerged centroids first),
  so that a replica, which sees no queries, keeps the master's digest byte for
  byte. `TDIGEST.INFO`'s merged and unmerged node counts, their weights and
  its count of compressions can differ from Redis's for that.
- A compression below 5 sizes centroids as 5 does.
- Size limit: a compression of at most 100,000 (`ERR T-Digest: compression
  parameter is too large (at most 100000)`); Redis takes more.
- Per-command limits, so that no command takes more than some tens of
  milliseconds: a query of many values may cost at most 4,000,000 steps
  (values times centroids: some 11,000 quantiles of a digest of compression
  100), and a merge may read at most 600,010 centroids (one full digest of
  the largest compression, or a thousand of compression 100), checked before
  it starts: `ERR T-Digest: command reached the per-command limit; send fewer
  values per command`. Replication and the AOF are not held to them.
- `TDIGEST.MERGE` needs read permission on its sources and write permission
  on its destination; Redis lets read permission on the destination do.
- Under `maxmemory`, a client's `TDIGEST.CREATE` or `TDIGEST.MERGE` that would
  allocate more than is left evicts first under the policy, before it takes
  its keys, and is refused with `OOM ...` only if that is not enough.
- `DUMP`, `RESTORE` and `MIGRATE` use KiviDB's own payload: Redis's payloads
  and RDB values of t-digests are refused, and Redis cannot restore KiviDB's.
- `COPY` copies a digest; Redis refuses it.


## Pub/Sub commands

KiviDB implements the full Redis Pub/Sub command surface including regular channels, glob-pattern subscriptions, and Redis 7.0 shard channels. Every subscribed connection has one queue: a publish appends to the queue of each subscriber, and the connection's own task writes it out. A subscriber therefore sees messages in the order they were published, across all of its channels and patterns, and none is ever dropped from the middle — a subscriber that falls more than 32 MB behind, or stays more than 8 MB behind for 60 seconds, is disconnected instead (Redis's `client-output-buffer-limit pubsub 32mb 8mb 60`). A publish with no subscribers takes no lock.

A RESP2 connection with subscriptions may run only the commands listed below; anything else is `ERR Can't execute '<command>': only (P|S)SUBSCRIBE / (P|S)UNSUBSCRIBE / PING / QUIT / RESET are allowed in this context`. Once it has unsubscribed from everything it is an ordinary connection again. A RESP3 connection keeps every command while subscribed, and takes its messages as push frames. `CLIENT LIST` shows each connection's `sub=`, `psub=` and `ssub=` counts.

### Publisher commands (available in normal mode)

| Command | Syntax | Description |
|---------|--------|-------------|
| `PUBLISH` | `PUBLISH channel message` | Post a message to a channel. Delivered to all `SUBSCRIBE` subscribers and all `PSUBSCRIBE` subscribers whose pattern matches the channel. Returns the total number of clients that received the message |
| `SPUBLISH` | `SPUBLISH shardchannel message` | Post a message to a shard channel. Delivered only to `SSUBSCRIBE` subscribers — does not match patterns or regular subscriptions. Returns the number of shard subscribers that received it |

### Introspection commands (available in normal mode)

| Command | Syntax | Description |
|---------|--------|-------------|
| `PUBSUB CHANNELS` | `PUBSUB CHANNELS [pattern]` | Return the list of active channels (those with at least one subscriber). Optional glob pattern to filter |
| `PUBSUB NUMSUB` | `PUBSUB NUMSUB [channel ...]` | Return subscriber counts for the given channels as alternating `channel, count` pairs |
| `PUBSUB NUMPAT` | `PUBSUB NUMPAT` | Return the total number of active pattern subscriptions across all clients |
| `PUBSUB SHARDCHANNELS` | `PUBSUB SHARDCHANNELS [pattern]` | Return active shard channels. Optional glob pattern to filter |
| `PUBSUB SHARDNUMSUB` | `PUBSUB SHARDNUMSUB [shardchannel ...]` | Return subscriber counts for the given shard channels as alternating pairs |

### Subscriber commands

| Command | Syntax | Description |
|---------|--------|-------------|
| `SUBSCRIBE` | `SUBSCRIBE channel [channel ...]` | Subscribe to one or more channels. Each subscription sends an ack: `["subscribe", channel, total_count]`. Idempotent — subscribing to a channel you are already subscribed to does not create duplicate deliveries |
| `UNSUBSCRIBE` | `UNSUBSCRIBE [channel ...]` | Unsubscribe from channels. With no arguments, unsubscribes from all channels. Each unsubscription sends an ack: `["unsubscribe", channel, remaining_count]` |
| `PSUBSCRIBE` | `PSUBSCRIBE pattern [pattern ...]` | Subscribe to all channels matching a glob pattern. Messages are delivered as `["pmessage", pattern, channel, payload]` — note the 4-element format vs the 3-element `message` format |
| `PUNSUBSCRIBE` | `PUNSUBSCRIBE [pattern ...]` | Unsubscribe from patterns. With no arguments, unsubscribes from all patterns |
| `SSUBSCRIBE` | `SSUBSCRIBE shardchannel [shardchannel ...]` | Subscribe to one or more shard channels. Messages are delivered as `["smessage", shardchannel, payload]` |
| `SUNSUBSCRIBE` | `SUNSUBSCRIBE [shardchannel ...]` | Unsubscribe from shard channels. With no arguments, unsubscribes from all shard channels |
| `PING` | `PING [message]` | In subscriber mode returns `["pong", message]` (a 2-element array), not `+PONG`. This is the standard Redis subscriber-mode PING behaviour |
| `RESET` | `RESET` | Unsubscribe from everything and put the connection back as it was when it was opened: no transaction or watches, database 0, RESP2, no name, no tracking, and the `default` user if that needs no password |
| `QUIT` | `QUIT` | Close the connection cleanly |

### Message formats

```
Regular channel message (SUBSCRIBE / PUBLISH):
  *3
  $7 message
  $<channel_len> <channel>
  $<payload_len> <payload>

Pattern message (PSUBSCRIBE / PUBLISH):
  *4
  $8 pmessage
  $<pattern_len> <pattern>
  $<channel_len> <channel>        ← the actual channel published to, not the pattern
  $<payload_len> <payload>

Shard channel message (SSUBSCRIBE / SPUBLISH):
  *3
  $8 smessage
  $<shardchannel_len> <shardchannel>
  $<payload_len> <payload>
```

### Design notes

- A subscribed connection stays in its ordinary command loop. Under RESP3 it keeps every command; under RESP2 it is limited to the commands above until it has no subscriptions left.
- Every subscribed connection has one queue. A publish appends to the queue of each subscriber, and the connection's forwarder task writes from it to the socket, so a subscriber sees messages in the order they were published, whichever channel or pattern they came through.
- No message is skipped. A subscriber that cannot keep up is disconnected once its queue passes `client-output-buffer-limit pubsub` (Redis's default: 32 MB, or 8 MB for more than 60 seconds). `CONFIG SET client-output-buffer-limit "pubsub 0 0 0"` removes the limit. `PUBLISH` counts a subscriber that its message takes over the limit, as Redis does, and then disconnects it.

---

## Server commands

| Command | Syntax | Description |
|---------|--------|-------------|
| `PING` | `PING [message]` | With no argument returns `PONG`. With a message returns that message as a **bulk string** (Redis echo semantics). Subscriber mode still uses the Pub/Sub array reply |
| `ECHO` | `ECHO message` | Returns the message back |
| `SELECT` | `SELECT index` | Switch to a database (0–15) |
| `DBSIZE` | `DBSIZE` | Return the number of keys in the current database |
| `FLUSHDB` | `FLUSHDB` | Delete all keys in the current database |
| `FLUSHALL` | `FLUSHALL` | Delete all keys in all databases |
| `SAVE` | `SAVE` | Synchronously save a snapshot to `dump.kdb` |
| `BGSAVE` | `BGSAVE` | Save a snapshot in the background |
| `BGREWRITEAOF` | `BGREWRITEAOF` | Trigger a background AOF rewrite; returns `ERR` if AOF is not enabled |
| `LASTSAVE` | `LASTSAVE` | Return the Unix timestamp of the last successful save |
| `TIME` | `TIME` | Return `[unix_seconds, microseconds_within_second]` as two bulk strings; uses real wall clock |
| `HELLO` | `HELLO [protover [AUTH username password] [SETNAME clientname]]` | Switch the connection to RESP2 or RESP3 and return the server's details (`server`, `version`, `proto`, `id`, `mode`, `role`, `modules`) — a map under RESP3. `server` and `version` are the Redis release KiviDB follows (`redis`, `8.10.0`), as `INFO`'s `redis_version`; KiviDB's own release follows them as `kividb_version`, as in `INFO`. `modules` lists the five Redis 8 lists (`search`, `ReJSON`, `timeseries`, `vectorset`, `bf`); `bf` stands for `CF.*`, `CMS.*`, `TOPK.*` and `TDIGEST.*` too. `AUTH` and `SETNAME` apply before the reply. Unauthenticated, when a password is required, it is `NOAUTH` |
| `LOLWUT` | `LOLWUT [VERSION version]` | Return ASCII art and the server version |
| `INFO` | `INFO [section [section ...]]` | Return server info; sections include `server`, `keyspace`, `replication`, `errorstats` (per-error reply counters), `all`, etc. `INFO memory` has `value_slab_full_free_bytes` (the free blocks of the slabs too full to be used for blocks again) and `active_defrag_passes`, `active_defrag_slabs_emptied`, `active_defrag_last_pass_ms` beside the other `active_defrag_*` fields (see docs/CONFIGURATION.md, "Active defrag"). `INFO commandstats` has, for each command that has been called, `calls`, `usec`, `usec_per_call`, `rejected_calls` and `failed_calls`, and the Redis 8.8 slowlog fields `slowlog_count`, `slowlog_time_ms_sum` and `slowlog_time_ms_max`. `INFO memory` reports `used_memory` (allocated bytes — what `maxmemory` is compared with), `used_memory_rss`, `maxmemory_policy`, the slabs of string values (`value_slab_bytes`, and `value_slab_live_bytes` in them), `allocator_trims` (times free memory was given back to the system, once the server was idle, after a large delete or once RSS had grown far above `used_memory`, as on a replica that has applied a heavy stream; `allocator-give-back no` turns that off) and `allocator_trims_skipped_busy` (times it was put off because the server was busy), and active defrag's `active_defrag_running`, `active_defrag_hits` (values moved), `active_defrag_misses` (left, being held), `active_defrag_panics` (passes that panicked: each panic is caught and logged at `ERROR` with its file and line, the slabs the pass was emptying are put back in use, and the next pass comes 1, 2, 4, then 8 seconds later) and `active_defrag_disabled_by_panics` (1 once 5 passes in a row have panicked with none ending between them: active defrag has then turned itself off, `CONFIG GET activedefrag` says `no`, and `CONFIG SET activedefrag yes` sent while it is off turns it back on and sets this to 0; sent while it is on, it changes nothing. It is not kept across a restart: after a `CONFIG REWRITE`, which writes `activedefrag no` then, the server starts with active defrag off and this at 0, and the `ERROR` line "active defrag turned itself off" in the log says why); `INFO stats` reports `evicted_keys`, and, in a build with Lua, how scripts were run: `scripts_run_beside_others`, `scripts_run_alone_*` by reason, `scripts_handed_to_runner`, `scripts_offloaded_to_pool`, and `scripts_alone_runs` and `scripts_in_alone_runs` for the runs of quick scripts that run alone and the takes of the gate in them (see [docs/SCRIPTS.md](docs/SCRIPTS.md#seeing-how-scripts-run)) |
| `CONFIG GET` | `CONFIG GET parameter [parameter ...]` | Get a configuration parameter; supports `*` for all |
| `CONFIG SET` | `CONFIG SET param value [param value ...]` | All or nothing: an unknown parameter, a value out of range, a parameter that cannot change at run time or one named twice is an error naming it, and none of the pairs is applied. `requirepass`, `slowlog-log-slower-than`, `slowlog-max-len`, `maxmemory`, `maxmemory-policy`, `maxmemory-samples`, `lfu-log-factor`, `lfu-decay-time`, `activedefrag`, `allocator-give-back`, `active-defrag-ignore-bytes`, `active-defrag-threshold-lower`, `active-defrag-cycle-max`, `active-defrag-slab-waste-percent`, `active-defrag-slab-waste-bytes`, `active-defrag-full-slab-free-percent`, `appendonly`, `loglevel`, `repl-backlog-size`, `repl-backlog-ttl`, `repl-diskless-load`, `repl-replica-max-backlog-bytes`, `repl-replica-sync-max-backlog-bytes`, `set-max-intset-entries`, `set-max-listpack-entries`, `set-max-listpack-value`, `hash-max-listpack-entries`, `hash-max-listpack-value` (and their `ziplist` names), `shutdown-timeout` all apply immediately at runtime without restart |
| `CONFIG REWRITE` | `CONFIG REWRITE` | Persist the current runtime config to the file the server was started with (default `/etc/kividb/kividb.conf`). A server started without one (the file was not there at startup) replies `ERR The server is running without a config file` and writes nothing, as Redis does. A server that read `/etc/kividb/kividb.conf` only because it is the default path, without `--configfile` naming it, refuses too, and says to start it with `--configfile`. Atomic write via tmpfile-rename: the new file is synced before it replaces the old one, and the directory after; when the new file cannot be made, the old one is left as it is and the command replies with an error. Writes the current `requirepass`, `masterauth` and `masteruser`, quoted as Redis quotes them (`CONFIG GET` shows the passwords as `**redacted**`), and, when no `aclfile` is set, the ACL users as `user` lines (`default` first, passwords as `#<sha256>`), as Redis does; every value is written quoted where it needs it. Keeps the file's mode, and its owner when run as root; a new file is `0600`. Redis resets the mode to `0644` less the umask instead |
| `CONFIG RESETSTAT` | `CONFIG RESETSTAT` | Reset the statistics INFO reports, among them `active_defrag_hits`, `active_defrag_misses`, `active_defrag_panics`, `active_defrag_passes` and `active_defrag_slabs_emptied` (not `active_defrag_disabled_by_panics`, which is a state), and the `scripts_*` counts of how scripts were run. Returns OK |
| `OBJECT ENCODING` | `OBJECT ENCODING key` | The encoding Redis would use for the value, from its size and the `*-max-listpack-*` / `set-max-intset-entries` settings: `int`, `embstr` or `raw` for strings; `listpack` or `quicklist` for lists; `listpack`, `intset` or `hashtable` for sets; `listpack` or `hashtable` for hashes; `listpack` or `skiplist` for sorted sets; `stream`. For a set it is the form KiviDB keeps it in: `intset` for a sorted array of integers (up to `set-max-intset-entries` members, all canonical integers), `listpack` for one block of members (up to `set-max-listpack-entries` members of up to `set-max-listpack-value` bytes), `hashtable` for a table; a set goes from one to the next as members come and never back, as in Redis. For a hash too: `listpack` for one block of fields and values (up to `hash-max-listpack-entries` fields, no field or value longer than `hash-max-listpack-value` bytes), `listpackex` for such a block when a field has a TTL, `hashtable` for a table; never back. For a list too: `listpack` while its elements fit one chunk (up to 64 elements, none longer than 1,024 bytes), `quicklist` for several chunks or once an element longer than 1,024 bytes has made the list keep its elements apart; Redis decides by `list-max-listpack-size` (8 kB) instead, see [COMPATIBILITY](docs/COMPATIBILITY.md). For a sorted set too: `listpack` for one block of members and scores (up to `zset-max-listpack-entries` members of up to `zset-max-listpack-value` bytes), `skiplist` for a table and a tree; never back. KiviDB keeps every other type one way internally; for those the name is for clients and tests that look at it |
| `OBJECT IDLETIME` | `OBJECT IDLETIME key` | Seconds since the key was last read or written, while an LRU or LRM `maxmemory-policy` is selected; an error under an LFU policy, as in Redis. `0` under the policies that do not go by use (`noeviction`, the random ones, `volatile-ttl`): keys are not watched then |
| `OBJECT FREQ` | `OBJECT FREQ key` | The key's logarithmic use count (Redis's LFU counter, with `lfu-log-factor` and `lfu-decay-time`) while an LFU `maxmemory-policy` is selected; an error otherwise, as in Redis |
| `OBJECT REFCOUNT` | `OBJECT REFCOUNT key` | Returns `1` for existing keys; nil for missing |
| `MEMORY USAGE` | `MEMORY USAGE key [SAMPLES count]` | Estimated bytes used by the key and its value; nil for a missing key |
| `MEMORY STATS` | `MEMORY STATS` | Memory figures by name, a map in RESP3: Redis's (`peak.allocated`, `total.allocated`, `keys.count`, `dataset.bytes`, …), with 0 for what KiviDB does not have, then KiviDB's own (`used_memory`, `used_memory_rss`, `used_memory_peak`, …) |
| `MEMORY DOCTOR` | `MEMORY DOCTOR` | A short report on memory health, in Redis's words |
| `MEMORY MALLOC-STATS` | `MEMORY MALLOC-STATS` | Allocator statistics (minimal) |
| `MEMORY PURGE` | `MEMORY PURGE` | Ask the allocator to return free memory; replies `OK` |
| `MEMORY HELP` | `MEMORY HELP` | List the `MEMORY` subcommands |
| `DEBUG` access | `--enable-debug-command no\|yes\|local` | `DEBUG` is refused to every client by default (`no`), with Redis's `ERR DEBUG command not allowed. ...`; `yes` allows it; `local` allows it to clients on loopback only. Set at startup, on the command line or in the config file; `CONFIG GET` reports it and `CONFIG SET` refuses it, as in Redis. The ACL is checked first. Start the server with `--enable-debug-command yes` for tools and tests that use the subcommands below |
| `DEBUG OBJECT` | `DEBUG OBJECT key` | The key's encoding, serialized length and last use, in Redis's order of fields. A key past its time is shown while it is still there, and looking is not a use. `Value at` is `0x0` and `refcount` `1`; `serializedlength` is the length in a `DUMP`, not Redis's RDB; `lru` and `lru_seconds_idle` are 0 unless an LRU or LFU policy (or `key-access-tracking yes`) is on. `ERR no such key` for a missing key |
| `DEBUG SET-ACTIVE-EXPIRE` | `DEBUG SET-ACTIVE-EXPIRE 0\|1` | Stop or restart the background expiry of keys and hash fields. Keys past their time still go when read. Process-wide, and on again after a restart |
| `DEBUG PAUSE-CRON` | `DEBUG PAUSE-CRON 0\|1` | Pause or resume the background expiry, as in Redis, where it runs inside the cron |
| `DEBUG SLEEP` | `DEBUG SLEEP seconds` | Block this connection's worker thread for `seconds` |
| `DEBUG POPULATE` | `DEBUG POPULATE count [prefix] [size]` | Make `count` string keys, `prefix:0` onwards (`key:0` without a prefix), leaving any that are there |
| `DEBUG DIGEST-VALUE` | `DEBUG DIGEST-VALUE key [key ...]` | A digest of each key's value in 40 hex digits, or 40 zeros for a missing key |
| `DEBUG PROTOCOL` | `DEBUG PROTOCOL type` | A reply of the given RESP type, for client tests |
| `DEBUG LOG` | `DEBUG LOG message` | Write `message` to the server log |
| `DEBUG SET-DISABLE-DENY-SCRIPTS` | `DEBUG SET-DISABLE-DENY-SCRIPTS 0\|1` | Accepted for the Redis test suite; changes nothing |
| `DEBUG HELP` | `DEBUG HELP` | List the `DEBUG` subcommands |
| `DEBUG` (any other) | `DEBUG ...` | Any other subcommand, including Redis's `RELOAD`, `LOADAOF` and `CHANGE-REPL-ID`, or one with the wrong number of arguments, is refused with Redis's `ERR unknown subcommand or wrong number of arguments for '<name>'. Try DEBUG HELP.` |
| `QUIT` | `QUIT` | Close the connection |
| `ROLE` | `ROLE` | Return the replication role: `master` or `slave`, with offset and replica list |
| `REPLICAOF` | `REPLICAOF host port \| NO ONE` | Configure this instance as a replica, or promote to master. Refused in cluster mode, where `CLUSTER REPLICATE` does it |
| `SLAVEOF` | `SLAVEOF host port \| NO ONE` | Alias for `REPLICAOF` |
| `REPLCONF` | `REPLCONF ...` | Internal replication configuration command |
| `PSYNC` | `PSYNC repl_id offset` | Internal replication sync command |
| `SYNC` | `SYNC` | Old-style full synchronisation for a replica: the snapshot, then the command stream |
| `WAIT` | `WAIT numreplicas timeout` | Block until `numreplicas` replicas have acknowledged all preceding writes, or `timeout` milliseconds elapse; returns the number of replicas that acked |
| `WAITAOF` | `WAITAOF numlocal numreplicas timeout` | Block until the local AOF has fsynced all preceding writes, or `timeout` milliseconds elapse; returns `[local_fsynced, replica_fsynced]`, the first 1 once the write is fsynced, the second always 0: replicas do not report how far their AOF is synced, so none is counted, and none is waited for, whatever `numreplicas` asks. To wait for replicas to have a write, use `WAIT`. With the AOF off, a `numlocal` above 0 is an error and `WAITAOF 0 ...` replies `[0, 0]`, as in Redis |
| `SWAPDB` | `SWAPDB db1 db2` | Atomically swap the contents of two databases |
| `SHUTDOWN` | `SHUTDOWN [NOSAVE \| SAVE \| NOW \| FORCE \| ABORT]` | Gracefully stop the server. `NOSAVE` skips the final snapshot. `NOW` skips the AOF flush wait. `FORCE` ignores replica/AOF state. `ABORT` cancels a pending shutdown. Default (no modifier) writes a snapshot then exits |
| `MONITOR` | `MONITOR` | Stream every command executed on the server to this connection in real time. Format: `+<unix-ts.us> [<db> <addr>] "CMD" "arg1"`. Commands a script calls are shown with `lua` as the address, and a transaction as `MULTI`, its commands, `EXEC`. Administrative commands (`AUTH`, `CONFIG`, …) are not shown, as in Redis. `RESET` or `QUIT` leaves the mode. Zero cost when no monitors are connected (one atomic load per command) |

### CLIENT subcommands

| Command | Syntax | Description |
|---------|--------|-------------|
| `CLIENT SETNAME` | `CLIENT SETNAME name` | Set the connection name |
| `CLIENT GETNAME` | `CLIENT GETNAME` | Get the connection name |
| `CLIENT ID` | `CLIENT ID` | Return the client ID |
| `CLIENT INFO` | `CLIENT INFO` | Return info about the current connection |
| `CLIENT LIST` | `CLIENT LIST [TYPE normal\|master\|replica\|pubsub] [ID id [id ...]] [USER username] [ADDR ip:port] [LADDR ip:port] [SKIPME yes\|no] [MAXAGE seconds]` | Return one line per connection, in Redis's layout (`id`, `addr`, `laddr`, `name`, `age`, `idle`, `flags`, `db`, `sub`, `psub`, `ssub`, `multi`, `watch`, `cmd`, `user`, `redir`, `resp`, `lib-name`, `lib-ver`, …), filtered as asked |
| `CLIENT KILL` | `CLIENT KILL ip:port \| CLIENT KILL [ID id] [TYPE type] [USER username] [ADDR ip:port] [LADDR ip:port] [SKIPME yes\|no] [MAXAGE seconds]` | Close the matching connections. The old form (`ip:port`) replies `OK` or `ERR No such client`; the filter form replies with the number killed. `SKIPME` defaults to `yes`; with `no` the caller is killed too, after it has been sent the reply. Killed connections get no reply |
| `CLIENT NO-EVICT` | `CLIENT NO-EVICT ON\|OFF` | Mark or unmark the connection as non-evictable |
| `CLIENT NO-TOUCH` | `CLIENT NO-TOUCH ON\|OFF` | This connection's reads record no use of the keys they find, so a key's access time or count does not move for them — except `TOUCH`, which still touches, as in Redis. Its writes count as uses: a key it makes is born used, and, unlike Redis, a key it writes over or changes in place is marked used too; so does a script it runs with `EVAL`, `EVALSHA` or `FCALL` for the keys the script declares (`EVAL_RO`, `EVALSHA_RO` and `FCALL_RO` do not). Shown as the `T` flag in `CLIENT LIST` and `CLIENT INFO`. `RESET` turns it off |
| `CLIENT PAUSE` | `CLIENT PAUSE timeout [WRITE \| ALL]` | Pause clients for `timeout` milliseconds, until it expires or `CLIENT UNPAUSE`. `ALL` (the default) holds every command but `CLIENT UNPAUSE`; `WRITE` holds anything that may write — writes, `PFCOUNT`, `PUBLISH`, scripts not declared `no-writes`, and an `EXEC` containing any of them. A pause given during another keeps the more restrictive of the two. While writes are paused nothing expires, as in Redis: a read takes a key whose time has passed as gone, but it is deleted, counted in `expired_keys` and announced only once the pause is over, and `RANDOMKEY` may name it rather than answer nil. The same holds during a slot handoff and a manual failover |
| `CLIENT UNPAUSE` | `CLIENT UNPAUSE` | Release all connections blocked by `CLIENT PAUSE` immediately |
| `CLIENT CACHING` | `CLIENT CACHING yes\|no` | `yes` is accepted only in `OPTIN` mode and `no` only in `OPTOUT` mode, with Redis's errors otherwise. Set a single-shot opt-in or opt-out flag for the next data read command. In OPTIN mode: `yes` registers the next read for invalidation tracking. In OPTOUT mode: `no` suppresses registration for the next read. The flag is consumed by exactly one data command then cleared. Has no effect outside OPTIN/OPTOUT mode |
| `CLIENT TRACKING` | `CLIENT TRACKING ON\|OFF [REDIRECT client-id] [BCAST] [PREFIX prefix [...]] [OPTIN] [OPTOUT] [NOLOOP]` | Enable or disable client-side cache invalidation. Invalidations reach a RESP3 connection as push messages; a RESP2 connection has to `REDIRECT` them to a connection subscribed to `__redis__:invalidate`, and without `REDIRECT` is sent nothing, as in Redis. Every key a command reads is tracked, and keys written by scripts, expired, evicted or flushed are invalidated. Default mode: all reads auto-register; writers receive their own invalidations. OPTIN: only reads preceded by `CLIENT CACHING yes` are registered. OPTOUT: all reads register unless preceded by `CLIENT CACHING no`. NOLOOP: suppress invalidations sent back to the client that caused the write. REDIRECT forwards invalidations to another client ID. Zero cost when no tracking clients connected — one atomic load per command on the hot path |
| `CLIENT TRACKINGINFO` | `CLIENT TRACKINGINFO` | Return tracking state for the current connection: flags (off, on, bcast, optin, optout, noloop), redirect client ID (-1 if none), and prefix list |
| `CLIENT SETINFO` | `CLIENT SETINFO LIB-NAME name \| LIB-VER ver` | Store the client library name and version on this connection; shown by `CLIENT LIST` and `CLIENT INFO` as `lib-name` and `lib-ver` |
| `CLIENT UNBLOCK` | `CLIENT UNBLOCK id [TIMEOUT \| ERROR]` | End the blocking command (`BLPOP`, `BLMOVE`, `BZPOPMIN`, `XREAD BLOCK`, ...) connection `id` waits in: as on a timeout (`TIMEOUT`, the default) or with `-UNBLOCKED client unblocked via CLIENT UNBLOCK` (`ERROR`). Returns 1 if it was blocked, 0 otherwise |
| `CLIENT GETREDIR` | `CLIENT GETREDIR` | Return the client ID this connection redirects invalidations to, or -1 if no redirect is set |
| `CLIENT REPLY` | `CLIENT REPLY ON\|OFF\|SKIP` | `OFF` stops replies on this connection until `ON`; `SKIP` drops the reply to the next command. Messages — Pub/Sub, RESP3 pushes — are still sent |

### COMMAND subcommands

| Command | Syntax | Description |
|---------|--------|-------------|
| `COMMAND` | `COMMAND` | Every command, each as `[name, arity, [flags], first-key, last-key, key-step, [@categories], [], [], []]`. The three key numbers say where a command's keys are (a negative `last-key` counts from the end); a command whose keys depend on its arguments has the `movablekeys` flag, and `COMMAND GETKEYS` answers for it. This is what redis-py's cluster client routes by. The arity is a lower bound |
| `COMMAND COUNT` | `COMMAND COUNT` | Return the number of supported commands |
| `COMMAND LIST` | `COMMAND LIST [FILTERBY MODULE module \| ACLCAT category \| PATTERN pattern]` | Return all command names; optionally filter by module (always empty), ACL category, or glob pattern |
| `COMMAND GETKEYS` | `COMMAND GETKEYS command [arg ...]` | Return the key names from a command invocation |
| `COMMAND GETKEYSANDFLAGS` | `COMMAND GETKEYSANDFLAGS command [arg ...]` | Return key names with read/write flags per key |
| `COMMAND DOCS` | `COMMAND DOCS [command ...]` | Documentation for the named commands, or for every top-level command (subcommands nested under `subcommands`) when none are named: each entry is a map of `summary`, `since`, `group`, `complexity`, `history`, `doc_flags` and `arguments` (plus `module` for search, JSON, time series and vector set commands, and `deprecated_since` / `replaced_by` where they apply). A name that is not a command is omitted. RESP2 uses a flat array of those pairs; RESP3 a map. `COMMAND` / `COMMAND INFO` still carry arity and key positions |
| `COMMAND INFO` | `COMMAND INFO [command ...]` | The same entries for the named commands (nil for a name that is not a command), or for all of them |

---

## ACL commands

KiviDB implements Redis 6's ACLs, with several users. The `default` user always exists and cannot be deleted. Additional users can be created, stored, and queried. Command permission rules are enforced on every connection.

### Authentication

| Command | Syntax | Description |
|---------|--------|-------------|
| `AUTH` | `AUTH [username] password` | Authenticate the connection; `AUTH password` (legacy) or `AUTH username password` (Redis 6 ACL form); required when `--requirepass` is set or when the user has a password; `PING`, `AUTH`, `QUIT`, `HELLO`, and `RESET` are always allowed before authentication. On success returns **`OK` as a bulk string** (`$2\r\nOK\r\n`), matching Redis—not a simple-string `+OK` |

### User management

| Command | Syntax | Description |
|---------|--------|-------------|
| `ACL WHOAMI` | `ACL WHOAMI` | Return the username of the current authenticated connection |
| `ACL LIST` | `ACL LIST` | Return all users in ACL file format: `user <name> <on\|off> <nopass\|#hash> ~keys &channels +commands` |
| `ACL USERS` | `ACL USERS` | Return a list of all usernames |
| `ACL GETUSER` | `ACL GETUSER username` | Return the rules for a user as a flat key-value array (`flags`, `passwords`, `commands`, `keys`, `channels`, `selectors`); nil if user not found |
| Key and channel patterns | `~pattern`, `%R~pattern`, `%W~pattern`, `%RW~pattern`, `&pattern` | Enforced on every command: `%R~` allows reading the matching keys only, `%W~` writing only, `~` and `%RW~` both. A user keeps every pattern it is given. Channel patterns (`&`) are enforced too: a user with none cannot publish or subscribe. Patterns use Redis's glob rules |
| `ACL DELUSER` | `ACL DELUSER username [username ...]` | Delete users; returns count deleted; the `default` user cannot be deleted |

### Introspection

| Command | Syntax | Description |
|---------|--------|-------------|
| `ACL CAT` | `ACL CAT [category]` | Without argument: return all ACL category names; with argument: return all commands in that category |
| `ACL LOG` | `ACL LOG [count \| RESET]` | Return recent ACL security events (auth failures, NOPERM violations); `RESET` clears the log; optional count limits entries returned |
| `ACL DRYRUN` | `ACL DRYRUN username command [arg ...]` | Simulate running a command as the given user; returns `OK` if permitted or a description of the denial |

### Utilities

| Command | Syntax | Description |
|---------|--------|-------------|
| `ACL GENPASS` | `ACL GENPASS [bits]` | Generate a cryptographically random hex password, a digit per 4 bits; `bits` defaults to 256 and may be 1 to 4096 (rounded up to a multiple of 4: `ACL GENPASS 5` gives two digits) |
| `ACL SAVE` | `ACL SAVE` | Save all users to the configured ACL file (`--aclfile`); returns `ERR` if no ACL file is configured |
| `ACL LOAD` | `ACL LOAD` | Reload users from the configured ACL file; returns `ERR` if no ACL file is configured |

### ACL file persistence

Set the ACL file path at startup:
```bash
kividb --aclfile /etc/kividb/users.acl
```

The file uses one line per user in standard ACL format:
```
user default on nopass ~* &* +@all
user alice on #5e884898da28047151d0e56f8dc6292773603d0d6aabbdd62a11ef721d1542d8 ~* &* +@string +@hash
```

`ACL SETUSER` and `ACL DELUSER` persist changes to the file immediately when `--aclfile` is configured.

### Command permission enforcement

After authentication, every command is checked against the authenticated user's permission rules before execution. Denied commands return:
```
-NOPERM User <name> has no permissions to run the '<command>' command
```

Rules are applied left to right; the last matching rule wins. Example rule sets:

| Rule string | Effect |
|-------------|--------|
| `+@all` | Full access to all commands |
| `-@all +@string +@hash` | Only string and hash commands |
| `-@all +get +set` | Only GET and SET |
| `+@all -@dangerous` | Everything except what can destroy data, stall the server or reconfigure it |
| `+@all -@admin +config\|get` | No administration, except reading the configuration |
| `-@all +@read` | Read-only, across every data type |

Categories (`ACL CAT`): the data types `string` `list` `set` `sortedset` `hash`
`bitmap` `hyperloglog` `geo` `stream` `array` `json` `search` `timeseries`
`vector`; `keyspace` / `generic`; `read` and `write`; `fast` and `slow`;
`blocking`; `pubsub`, `scripting`, `transaction`, `connection`, `cluster`,
`server`; and `admin` and `dangerous`.

`connection` is Redis's: `AUTH`, `CLIENT`, `COMMAND`, `ECHO`, `HELLO`,
`PING`, `QUIT`, `RESET`, `SELECT`, `READONLY`, `READWRITE`, `ASKING`, `WAIT`
and `WAITAOF`, with all their subcommands. `cluster`, `generic` and `server`
are KiviDB's own, after Redis's command groups; they can be granted like the
others, and `COMMAND` leaves them out of the categories it reports, as Redis
has no such categories.

A command with subcommands can be allowed and denied per subcommand, written
`command|subcommand`: `-client|kill`, `+config|get`. A rule naming the command
covers all of its subcommands. `admin` and `dangerous` are per subcommand where
it matters: `CLUSTER RESET`, `CLUSTER FORGET`, `CLUSTER MIGRATION` and
`CLIENT KILL` are in them, while `CLUSTER SLOTS`, `CLUSTER SHARDS`,
`CLIENT SETNAME` and `CLIENT SETINFO` — which client libraries call on connect
— are not.

A change to a user (`ACL SETUSER`, `ACL DELUSER`, `ACL LOAD`) applies to that
user's open connections from their next command; a deleted user's connections
are closed. Commands already queued in a `MULTI` are checked against the rules
in force when `EXEC` runs them.

---

## Transaction commands

| Command | Syntax | Description |
|---------|--------|-------------|
| `MULTI` | `MULTI` | Begin a transaction; subsequent commands are queued and return `+QUEUED` |
| `EXEC` | `EXEC` | Execute all queued commands atomically; returns nil if a `WATCH`ed key was modified |
| `DISCARD` | `DISCARD` | Discard all queued commands and exit transaction mode |
| `WATCH` | `WATCH key [key ...]` | Mark keys for optimistic locking; must be called before `MULTI` |
| `UNWATCH` | `UNWATCH` | Clear all watched keys for the current connection |

### Design notes

- Errors within `EXEC` are returned inline — a failed command does not abort the rest of the transaction
- `WATCH` uses a global registry with per-connection `Arc<AtomicBool>` dirty flags — checking is a single atomic load at `EXEC` time, zero overhead when no transaction is active
- Nesting `MULTI` inside an active transaction returns `ERR MULTI calls can not be nested`
- `WATCH` inside an active `MULTI` returns an error
- A write dirties a `WATCH` on any of the keys it names — both keys of `RENAME`, every key of `MSET` — as do `FLUSHDB`, `FLUSHALL`, `SWAPDB` and writes made from scripts
- In cluster mode a command is routed when it is queued: one for another node's slot is answered with `-MOVED` there and then and the transaction is aborted (`EXEC` replies `-EXECABORT`). At `EXEC` the whole queue is routed again, once, as one command, with its keys as they are before any of it runs: they must all be in one slot (`-CROSSSLOT` otherwise), and a slot that has moved or is moving answers the `EXEC` itself with `-MOVED`, `-ASK` or `-TRYAGAIN`, and nothing in it runs. Its commands are not routed again as they run, so a transaction never runs in part
- `EXEC` does not isolate its commands from other clients' reads — see [`docs/EXEC_ATOMICITY.md`](docs/EXEC_ATOMICITY.md)

---

## Cluster

KiviDB supports Redis Cluster as a first-class feature. Cluster mode is opt-in
via `--cluster-enabled yes`; standalone mode is the default and is unaffected
by anything in this section.

### Topology and persistence

Cluster topology (node IDs, peer addresses, slot ownership, epochs, last-vote
epoch) is persisted to `nodes.conf` in the working directory. The format is
deliberately compatible with operator expectations from Redis's own
`nodes.conf`. Saves are atomic via tmpfile-rename.

The cluster bus listens on `client_port + 10000` (the standard Redis convention).
Bus protocol is RESP-based — KiviDB nodes can cluster with each other natively;
interop with vanilla `redis-server` would require implementing Redis's binary
cluster bus format.

Without `cluster-bus-secret`, anything that can reach the bus port can join
the cluster. With the same secret on every node, a node must prove it knows it
(an HMAC-SHA256 answer to a random challenge; the secret is not sent) before
anything it sends on the bus is read. `--cluster-bus-port-protected-mode yes`
starts a node that has a secret and refuses one that has not; the default
starts and logs a warning. Without `tls-cluster`, what nodes send each other is
in the clear, as in Redis: keep the bus on a private network, or turn on
`tls-cluster` (builds with TLS). A `nodes.conf` that exists but cannot be read is
fatal at startup rather than silently replaced by a new identity.

Beside `nodes.conf`, a node keeps, in the same directory and named after it:
`<cluster-config-file>.handovers` (a slot handover from this node under
way), `.followed-imports` (the imports into its master it knew of),
`.not-held` (a replica: the slots of its master it does not hold yet, and
the epoch of the newest claim of its master it read) and `.came-at` (when
each slot came to its owner, which votes are decided on). Each is written,
synced, before the `nodes.conf` save it belongs with (`.came-at`: see "When a
slot came to its master").

A cluster node has one keyspace: `SELECT` of any database but 0 is refused.

| Command | Syntax | Notes |
|---|---|---|
| `CLUSTER INFO` | `CLUSTER INFO` | Cluster state, slot counts, known nodes, current/my epoch, gossip stats. |
| `CLUSTER MYID` | `CLUSTER MYID` | Returns this node's 40-hex ID. Stable across restarts. Refused on a server that is not a cluster node (`ERR This instance has cluster support disabled`), as in Redis. |
| `CLUSTER MYSHARDID` | `CLUSTER MYSHARDID` | Returns this node's shard ID, as Redis keeps it: a replica has its master's, and a replica that takes over keeps it, so a shard's ID stays the same across failovers. |
| `CLUSTER NODES` | `CLUSTER NODES` | Full node table as a bulk string. Format matches Redis. |
| `CLUSTER SLOTS` | `CLUSTER SLOTS` | Slot-to-node mapping. Each entry: `[start, end, [master_ip, port, id], ...replicas]`. |
| `CLUSTER SHARDS` | `CLUSTER SHARDS` | Per-shard summary including slots and node descriptions. Every master that owns slots has an entry of its own; a failed master without slots is shown in the entry of the master of its shard that took over, as in Redis. |
| `CLUSTER KEYSLOT` | `CLUSTER KEYSLOT key` | CRC16/XMODEM mod 16384 with `{tag}` extraction. |
| `CLUSTER COUNTKEYSINSLOT` | `CLUSTER COUNTKEYSINSLOT slot` | Walks the current DB to count keys hashing to `slot`. Refused on a server that is not a cluster node (`ERR This instance has cluster support disabled`), as in Redis. |
| `CLUSTER GETKEYSINSLOT` | `CLUSTER GETKEYSINSLOT slot count` | Returns up to `count` keys in `slot`; a `count` of 0 returns an empty array, a negative one is `ERR Invalid slot or number of keys`. Refused on a server that is not a cluster node (`ERR This instance has cluster support disabled`), as in Redis. |

### Slot ownership

| Command | Syntax | Notes |
|---|---|---|
| `CLUSTER ADDSLOTS` | `CLUSTER ADDSLOTS slot [slot ...]` | Claim individual slots. All or nothing, as in Redis: a slot already assigned (`Slot n is already busy`) or named twice (`Slot n specified multiple times`) claims none. A claimed slot's `IMPORTING` state is cleared. |
| `CLUSTER ADDSLOTSRANGE` | `CLUSTER ADDSLOTSRANGE start end [start end ...]` | Claim contiguous ranges. All the ranges or none, as `ADDSLOTS`; overlapping ranges are `Slot n specified multiple times`. |
| `CLUSTER DELSLOTS` | `CLUSTER DELSLOTS slot [slot ...]` | Release individual slots. |
| `CLUSTER DELSLOTSRANGE` | `CLUSTER DELSLOTSRANGE start end [start end ...]` | Release contiguous ranges. |
| `CLUSTER FLUSHSLOTS` | `CLUSTER FLUSHSLOTS` | Give up every slot this node owns; other nodes' slots stay as they are. Refused with `ERR DB must be empty to perform CLUSTER FLUSHSLOTS.` while the node holds keys, as in Redis. |
| `CLUSTER SETSLOT` | `CLUSTER SETSLOT slot <IMPORTING\|MIGRATING\|NODE> node-id` or `CLUSTER SETSLOT slot STABLE` | Mark migration state or finalize ownership transfer. |

### Discovery and membership

| Command | Syntax | Notes |
|---|---|---|
| `CLUSTER MEET` | `CLUSTER MEET ip port [cluster-bus-port]` | Initiate handshake with a peer. Bus port defaults to `port + 10000`. A peer that cannot be reached leaves no entry behind. |
| `CLUSTER FORGET` | `CLUSTER FORGET node-id` | Remove a node from the routing table. Slots owned by the forgotten node become unassigned. The node is refused re-admission for 60 seconds, so gossip from a node that has not been told yet does not bring it back. |
| `CLUSTER LINKS` | `CLUSTER LINKS` | Report active bus links to peers. |
| `CLUSTER REPLICAS` / `CLUSTER SLAVES` | `CLUSTER REPLICAS master-id` | The replicas of a master: an array with one `CLUSTER NODES` line per replica (empty for a master without any). Aliases. |
| `CLUSTER COUNT-FAILURE-REPORTS` | `CLUSTER COUNT-FAILURE-REPORTS node-id` | Number of distinct nodes currently flagging this node as failing. Excludes the local node's own opinion. A node this one does not know is `ERR Unknown node <id>`. |

### Replication and failover

KiviDB cluster failover uses an epoch-voting algorithm: replicas of a `FAIL`'d
master race to claim its slots; each replica bumps the cluster's
`current_epoch`, requests votes from other masters, and on quorum (majority of
remaining masters) takes over. Higher-epoch claims always win during gossip
convergence, so even a recovering old master will accept its replacement.

| Command | Syntax | Notes |
|---|---|---|
| `CLUSTER REPLICATE` | `CLUSTER REPLICATE master-id` | Configure this node as a replica. Refuses if the candidate owns slots — `DELSLOTS` first. |
| `CLUSTER FAILOVER` | `CLUSTER FAILOVER [FORCE \| TAKEOVER]` | Manually promote this replica. By default the master pauses writes and the replica catches up before it stands for election, so nothing acknowledged is lost. `FORCE` skips that handshake (the master may be unreachable) but still wins an election; `TAKEOVER` skips the election too (dangerous: see below). |

Automatic failover triggers when a master is `FAIL`-flagged via the failure
detection algorithm: `node-timeout` (default 15000ms, configurable via
`--cluster-node-timeout`) without a PONG marks a peer `PFAIL` (local opinion);
when a quorum of masters concur via gossip, the flag escalates to `FAIL`
(cluster opinion).

When a master fails, its replicas do not race blindly: each asks the others
how far it has read, and waits an extra second for every one that has read
further, so the most up-to-date replica normally stands first and wins, as in
Redis. A replica in a full sync, from the transfer until it has loaded the
dataset and streamed since, never stands: it may hold part of the master's
data, or none of it, and the slots stay down until the master is back. A
replica that was last in step with its master (streaming, with everything it
had been sent applied) longer ago than
`cluster-node-timeout × cluster-replica-validity-factor` plus
`repl-ping-replica-period`, or not at all since it started, does not stand
either: its data is too old to take over with
(`cluster-replica-validity-factor 0` lets it stand anyway). The log says why
a replica does not stand. `CLUSTER FAILOVER` is not subject to either.

**What a vote checks.** A replica standing for election, automatic or by
`CLUSTER FAILOVER` (with or without `FORCE`), says in its request which slots
it would take over: those its master owns in its view that it holds, each at
the epoch it holds it as of: the config epoch of the newest claim of its
master it read in its replication stream (`KIVIDB.IMPORTS TAKEN`), or of an
import whose data it read (`ARRIVED`) at a newer one. A master that knows a newer owner of one of them refuses its
vote, as in Redis, and answers with that owner and the slots it last claimed
in its own heartbeat to that master, at the epochs it gave (Redis's
`UPDATE`). The replica takes that in as if the owner had told it itself, and
asks again for the slots its master still has; so a replica that cannot
reach the new owner (down, or cut off from it) is still elected within its
first election, provided the masters it asks have heard that owner directly
since they last started, and never takes the slots that moved. If its
master has no slots left, it follows their new owner instead. A request whose
claims are not valid claims is refused. Masters of 1.2 decide votes as
before: a manual failover's request reaches them without claims, in the form
they read.

**When a slot came to its master.** Each master keeps, per slot, the config
epoch of the claim that gave the slot to its current owner in its table (a
peer's claim it took in, or its own takeover: an import, `CLUSTER SETSLOT
<slot> NODE` to itself, `CLUSTER ADDSLOTS`, a promotion). It refuses its vote
to a replica that claims a slot of its master at an older epoch than the
one the slot came to the master at (the slot went away and came back since
the replica's stream last told it), and says which slots and when each came
(`UPDATE`), each as the master knows it: from a claim it took in or a
slot it gave to its owner, or from the owner's config epoch when it has no
entry for the slot (below). The replica gives a slot up at a refusal of the
first kind; at refusals of the second kind, once they leave too few masters,
of those not marked failing, for a quorum. It then holds the slot only if
its stream confirms it (a `TAKEN` at that epoch or later that lists it, or
an `ARRIVED` at that very epoch), and asks again for the others. A slot it
does not claim stays with its master, which keeps it on disk. A master that
first hears a claim of a slot from its owner after the owner's config epoch
rose (a `CLUSTER BUMPEPOCH` or a collision on the owner) notes the slot at
that later epoch: a replica that has not read its master's claim at that
epoch is not elected for the slot.

A master writes these epochs down, synced, with each slot's owner, in
`<cluster-config-file>.came-at` before its saves put `nodes.conf` in place (not the
save that takes slots over at the end of an import, which the source's
writes wait for), and reads them back when it starts. The file holds two
copies of the same size, each behind a line `came-at <number> <size>
<length> <sum>`: a save writes the older copy over, in place, synced, and a
copy a crash cut short does not pass its sum, so the other one is read. A
file written by a version that kept the text alone is read too, and written
in copies at its next save. A slot the file does not have with the owner `nodes.conf` has (no file; a file that does not
read; one written before the save that moved the slot) is taken to have
come at its owner's config epoch in `nodes.conf`, until the owner's next
claim of it says when: such a master refuses only a replica whose newest
claim read is older than its master's epoch, and votes for one that read
its master's newest claim. A slot given here to another node (`CLUSTER
SETSLOT <slot> NODE <other>`, the end of a handover from this node) is
noted above its previous owner's epoch until its new owner's claim says
when; the note is written down and read back as such.
A replica writes the epoch of the newest claim of its master it read in
`<cluster-config-file>.not-held`, so that it claims at that epoch after a
restart. Before it has read any claim of a master that sends them (one it
has just begun to follow), it claims at epoch 0, which every master that
knows when the slots came refuses; a replica started without the file claims
at its master's config epoch in `nodes.conf`, and one of a master whose
stream carries no claims at its master's config epoch.

**What each kind of failover guarantees.** The default `CLUSTER FAILOVER`
loses nothing the old master acknowledged: the master stops taking writes
and gives the replica the offset its stream ends at, and the replica stands
only once it has read that far. If the election is not won in time, the old
master keeps the slots and serves on, once it has made sure no replica took
them; the failover either completes or leaves the old master serving.
`FORCE` does not wait for the master: what the master acknowledged and the
replica had not received is lost, as in an automatic failover. `TAKEOVER`
skips the election as well: the replica picks a new epoch on its own and
claims its master's slots, as it sees them, without asking anyone. It gives
no guarantee about the old master's writes, and does not check whether its
master gave slots away that it has not heard of, nor when the slots came to
its master: it takes its master's slots without asking the other masters,
whatever this replica holds of them. Use `FORCE` where the vote should
decide; `TAKEOVER` only when no majority of masters can vote.

**Config epoch collisions.** Two masters at one config epoch are resolved as
in Redis: the one with the lower node id moves to a new epoch. A `TAKEOVER`
can pick the epoch its master had just taken without telling anyone (at the
end of a slot import, or by `CLUSTER BUMPEPOCH`) before it went down. When
that master comes back, its replica's claim of its slots at its own epoch is
taken as the later of the two: the old master gives the slots up and follows
it, and so does every node that knew the replica as its replica; on the
collision, it is the replica that moves to a new epoch, whatever the ids, so
its claim wins on every other node too. Which node took over from which is
kept across restarts of either: nodes.conf's `vars` line then carries
`tookOverFrom <id>` and `yieldedTo <id>,...` (an earlier version skips
them), until the collision is over.

A master that comes back after it has been replaced finds its slots claimed at
a higher epoch and becomes a replica of the node that took them. While a slot
is uncovered, or this node cannot see a majority of masters, keyed commands
are answered with `-CLUSTERDOWN` (`--cluster-require-full-coverage no` keeps
serving the slots that are covered).

### Migration

Two ways to move slots between masters.

**Atomic slot migration** (Redis 8.4) moves whole slot ranges in one operation,
run on the node that is to receive them:

| Command | Syntax | Notes |
|---|---|---|
| `CLUSTER MIGRATION IMPORT` | `CLUSTER MIGRATION IMPORT start-slot end-slot [start-slot end-slot ...]` | Import the ranges from the node that owns them (one source per command). Returns a task ID at once; the migration runs in the background. |
| `CLUSTER MIGRATION STATUS` | `CLUSTER MIGRATION STATUS [ID task-id \| ALL]` | The tasks this node knows of, as source or destination: `id`, `slots`, `source`, `dest`, `operation` (`import` / `migrate`), `state` (`in_progress`, `completed`, `failed`, `canceled`), `last_error`, `retries`, the three timestamps, `write_pause_ms` (how long client writes were held on the source, all told) and `capture_pause_ms` (the longest single hold while the source captured the slots). The source holds writes first while it lists the slots' key names (this hold grows with the number of keys), then for rounds of at most 1,024 keys or 4 ms of copying; one large key, or a time series with the series its compaction rules link it to, is copied in one hold, and each hold waits for the writes in flight, a long script included. When writes keep naming keys copied and keys not copied yet, one last hold copies every key left. |
| `CLUSTER MIGRATION CANCEL` | `CLUSTER MIGRATION CANCEL <ID task-id \| ALL>` | Cancel; returns the number of tasks cancelled. The source keeps the slots and the destination drops what it had received. |

The source sends a snapshot of the slots' keys and then the writes that arrive
for them meanwhile. When the destination is nearly caught up
(`--cluster-slot-migration-handoff-max-lag-bytes`, default 1 MiB) the source
pauses writes, sends the rest, and the destination takes ownership with a
single epoch bump; the source then deletes its copy. Clients see no `-ASK` and
no `-TRYAGAIN` — only, at the end, the `-MOVED` that tells them where the slots
now are — and no acknowledged write is lost or applied twice. If the
destination has not answered the takeover within
`--cluster-slot-migration-write-pause-timeout` (default 10000 ms), the source
asks it, every 200 ms, whether it took the slots, and keeps writes paused until
it knows: taken, and they are handed over; not taken, and the attempt is
abandoned and retried. A destination the cluster has marked FAIL may have
taken them and told its replicas, so the source first waits for its failover
(as long as a replica of it is up, for the time an election can take): a
replica elected with the slots keeps them, and the source gives them up.
Otherwise the destination is taken not to have them, and the source claims
them again at a newer epoch. `CLIENT
UNPAUSE` ends the pause early. During the pause all client
writes to the source wait, not only those for the moving slots. A source
that stops during the handover finds it in
`<cluster-config-file>.handovers` when it starts again, and holds writes
until it knows where the slots went, in the same way. A node whose
`.handovers` file cannot be read whole (cut short, a line that does not
read, not text, a read error) does not start: it logs `cluster handovers
file '...' is unreadable: ...` and leaves the file as it is. Check the
slots it lists (`CLUSTER SHARDS` on another node), then remove the file by
hand to start the node.

Until the takeover, what the destination has received is a copy: the source
still owns and serves the slots. If the destination goes down before taking
them over, the import is over (tasks are kept in memory), and when it starts
again it deletes the keys it had received in slots it does not own. It knows
which imports were under way from `<cluster-config-file>.imports`, which it
keeps next to its cluster config. The takeover itself is saved to the cluster
config before the source is told, and if that save fails the slots stay with
the source. Keys moved here with `MIGRATE`, key by key, are left alone: the
source deleted them as it sent them.

**The classical workflow**, which `redis-cli --cluster reshard` and
`rebalance` drive:

1. `CLUSTER SETSLOT <slot> IMPORTING <source-id>` on destination
2. `CLUSTER SETSLOT <slot> MIGRATING <dest-id>` on source
3. `MIGRATE <dest-host> <dest-port> "" 0 <timeout> KEYS key [key ...]` on source, for batches of the slot's keys
4. `CLUSTER SETSLOT <slot> NODE <dest-id>` on destination, then on source

During migration:
- Source serves keys it still has; returns `-ASK <slot> <dest>` for keys
  already migrated
- Destination accepts commands for the slot only when the client has issued
  `ASKING` on the connection
- `ASKING` is single-shot — it bypasses the importing-without-ownership check
  exactly once
- A multi-key command with some of its keys on each side is answered with
  `-TRYAGAIN`

| Command | Syntax | Notes |
|---|---|---|
| `MIGRATE` | `MIGRATE host port key\|"" db timeout [COPY] [REPLACE] [AUTH password \| AUTH2 username password] [KEYS key [key ...]]` | Serialise each key, `RESTORE` it on the destination with its TTL, and delete it here once the destination has acknowledged. Every data type that `DUMP` supports. |
| `ASKING` | `ASKING` | Per-connection single-shot flag. Required before each query against an `IMPORTING` slot. Refused on a server that is not a cluster node (`ERR This instance has cluster support disabled`), as in Redis. |
| `READONLY` | `READONLY` | Per-connection flag: read commands for slots this node replicates are served here instead of redirected to the master. Refused on a server that is not a cluster node (`ERR This instance has cluster support disabled`), as in Redis. |
| `READWRITE` | `READWRITE` | Clears the `READONLY` flag. Refused on a server that is not a cluster node (`ERR This instance has cluster support disabled`), as in Redis. |

A node that loses a slot to another master without having migrated its keys —
a bare `SETSLOT … NODE` on the other side, or the losing side of a partition —
deletes the keys it holds for that slot, as Redis does.

### Epoch and lifecycle

| Command | Syntax | Notes |
|---|---|---|
| `CLUSTER BUMPEPOCH` | `CLUSTER BUMPEPOCH` | Give this node a config epoch above every epoch it knows of and reply `BUMPED <epoch>`, or reply `STILL <epoch>` when its config epoch is already the highest (and not 0), as in Redis. |
| `CLUSTER SET-CONFIG-EPOCH` | `CLUSTER SET-CONFIG-EPOCH epoch` | Set this node's `config_epoch`, on a fresh node only, as in Redis: refused once the node knows any other node, when its config epoch is already non-zero, and for a negative epoch. |
| `CLUSTER SAVECONFIG` | `CLUSTER SAVECONFIG` | Force a write of `nodes.conf`. |
| `CLUSTER RESET` | `CLUSTER RESET [HARD \| SOFT]` | Clear topology: forget the other nodes and the slot assignments. `SOFT` (default) keeps the node ID and epochs, and is refused on a master that holds keys; `HARD` also resets the epochs, flushes the dataset and gives the node a new ID. |

### Statistics

| Command | Syntax | Notes |
|---|---|---|
| `CLUSTER SLOT-STATS` | `CLUSTER SLOT-STATS SLOTSRANGE start end` or `CLUSTER SLOT-STATS ORDERBY metric [LIMIT n] [ASC \| DESC]` | Per-slot stats. Only `key-count` carries real data; `cpu-usec` / `network-bytes-in` / `network-bytes-out` are reported as 0 (no per-slot instrumentation yet). `ORDERBY` only accepts `key-count`, and sorts descending (the busiest slots first) unless `ASC` is given, as in Redis. |

### Keys of slots a master does not serve

A master can be left holding keys of slots it does not serve: slots another
master owns, that are not being imported into it or migrating away from it.
The case that leaves them: a master crashes right after it hands slots over
in an atomic slot migration (`CLUSTER MIGRATION IMPORT`), before its
deletion of their keys has reached its replica; the replica, promoted, has
every key of the slots that moved away (#517). No client is served them
(every command for them gets `-MOVED`), but they take memory, count in
`DBSIZE`, `SCAN`, `KEYS`, `RANDOMKEY` and `INFO keyspace`, and are saved and
replicated to the node's replicas.

KiviDB never deletes them on its own. Deciding automatically that the keys
are stale, from what the cluster bus says, could not be made safe: there
are ways (`SETSLOT`/`MIGRATE` resharding, late heartbeats, restarts part way
through a handover) in which they are the only copy of the slot's data. So
the node reports them, and an operator deletes them:

- A master logs a warning when it finds any. It counts them in full at
  startup and after it is promoted, and after the slots it serves change it
  counts only the slots that became orphans (once the change has settled,
  and not more often than every few seconds). The line names the slots and
  the count of keys, and is repeated only when they change, or after ten
  minutes.
- `INFO cluster` reports `cluster_orphan_slots` and `cluster_orphan_keys`,
  as last counted. A replica reports 0: its keys are its master's.
- `CLUSTER ORPHANSLOTS` lists them, counted afresh, with their owners as
  this node's slot table names them.
- `CLUSTER DROPORPHANS` deletes those of them the owner has, and only
  those. This node's slot table can be out of date (a destination that
  crashed before its claim reached this node, a resharding left half done,
  a restart before the table was saved), and a key here can be the only
  copy of its data (written after the owner took the slot, or one a
  resharding never moved). So it asks each owner its table names, over a
  node-to-node connection: first whether it owns the slot in its own table
  and is not importing or migrating it, then, batch by batch, which of
  these keys it has. Keys it does not have are kept, counted, and still
  listed by `CLUSTER ORPHANSLOTS`; they are not this command's to delete.

One case is cleaned up on its own, because the node knows exactly which
keys are stale: a replica promoted after its master died part way through
a `CLUSTER MIGRATION IMPORT` (#741). A master tells the replicas that ask
for it (`REPLCONF capa slot-imports`) which imports it has under way, and
of which of their slots it held keys before each began. That message
(`KIVIDB.IMPORTS LIVE|SYNC [<task-id> <slots> <kept>] ...`) is not part of
the replication stream: no offset counts it, and no backlog, AOF or
snapshot holds it, and a replica of an earlier release never asks for it
and is never sent it. The replica notes its own keys of the slots at the
moment its master looked at its own, and writes the slots down beside the
cluster config (`<cluster-config-file>.followed-imports`; slots only, no
key names). Promoted with an import still listed:

- It deletes what the import brought: every key of a slot of which nothing
  was held before, and in the others the keys not held before. Never a
  key that was there before the import, and never one of a slot it owns.
- Only once nothing on this node is importing, migrating or deleting the
  slot, the slot's owner is a master it sees as up, and that owner, asked
  directly (`CLUSTER SYNCSLOTS ORPHANCHECK`), owns the slot and is not
  moving it. The owner is asked again before each batch of keys is
  deleted (`ORPHANKEYS`). The deletes go through the write path, so they
  reach its replicas and AOF; a replica never deletes on its own.
- It stops if the node becomes a replica, and tries again every second
  otherwise. A replica of it promoted next carries it on. The log says
  why it waits, and `INFO cluster` reports how many slots are left
  (`cluster_import_cleanup_slots`). Meanwhile a `CLUSTER MIGRATION IMPORT`
  of those slots is refused: kept beside what it brings, keys the source
  deleted since would be served again.
- A replica that did not see the import begin (attached part way, sent the
  dataset in full, or restarted) knows only which slots had keys before,
  and keeps every key of those.
- An import its master completed is not cleaned up once the replica has
  heard it end (the master's next marker no longer lists it), whatever the
  promoted node's slot table says: its keys may be the slots' only copy. If
  the master died after taking the slots but before that marker reached the
  replica, the owner check protects them: the source, told the slots were
  taken, no longer owns them and says so, and nothing is deleted; if it was
  never told, it still has them all.
- A slot that comes to the promoted node (`CLUSTER ADDSLOTS`, `SETSLOT
  IMPORTING` or `NODE`, an import, a failover) is left out of the cleanup
  for good, even once it leaves again: keys written to it meanwhile are
  acknowledged writes. After a restart, whether a slot was the node's
  before it is not known, so of an import read back from disk only the
  keys the owner has are deleted.
- `CLUSTER RESET` forgets the imports: the node is no longer that master's
  replica, nor in that cluster, and their keys are left as they are.
- If the owner runs an earlier release, which cannot be asked, or the
  replica or its master does, the keys are left as an earlier release
  left them, for `CLUSTER DROPORPHANS`.

| Command | Syntax | Notes |
|---|---|---|
| `CLUSTER ORPHANSLOTS` | `CLUSTER ORPHANSLOTS` | KiviDB's own. On a standalone server it answers `ERR This instance has cluster support disabled`, as every `CLUSTER` subcommand does there but `INFO`, `KEYSLOT` and `HELP`. An array with one entry per run of consecutive slots this master holds keys of, does not serve, and that have the same owner: `[start-slot, end-slot, key-count, owner-id]`, the owner `nil` for an unassigned slot (the owner as this node's slot table names it: `CLUSTER DROPORPHANS` asks the owner itself). Slots whose keys are already being deleted (a slot that left this node, an atomic migration's handover) are not listed. Empty on a replica. O(N) in the node's keys: the slots a master does not serve have keys in every shard; it walks them a few thousand buckets per hold of a shard's lock. In `@admin`, `@dangerous` and `@slow`; refused in scripts. |
| `CLUSTER DROPORPHANS` | `CLUSTER DROPORPHANS [SLOT slot [slot ...] \| SLOTSRANGE start end [start end ...]]` or `CLUSTER DROPORPHANS STATUS` | KiviDB's own. Deletes this master's keys of the slots given, or, without arguments, of every slot `CLUSTER ORPHANSLOTS` lists, that their owner says it has. Replies with the number of keys it is to look at, and does the rest on a thread of its own (no network wait on the command's thread, an I/O thread under io_uring): it asks each owner, then deletes in batches of up to 128 keys (and 1 MiB of key names), each batch's keys first put to their owner (`CLUSTER SYNCSLOTS ORPHANKEYS`, which looks at the keys without using them: no expiry, LRU or keyspace event), and only those it has deleted, through the write path, so the `DEL`s reach its replicas and its AOF. It stops, keeping the keys not reached, if an owner can no longer be asked, answers as another node, stops owning a slot or starts moving it, or is no longer the slot's owner in this node's table. `CLUSTER DROPORPHANS STATUS` gives `state` (`running`, `done`, `stopped`), `slots`, `deleted`, `kept` (keys their owner does not have) and `reason`; the log says the same. One run at a time. Before it starts, all the slots or none: it refuses, naming the slot and why, on a replica; for a slot this node owns, imports or migrates (`CLUSTER SETSLOT`); for a slot in an atomic slot migration here, running or ended in the last few seconds, or whose keys are already being deleted; while an atomic migration away from this node is handing slots over, or ended in the last few seconds; while this node does not know yet whether a replica of it took its slots over; unless the slot's owner is another master that this node sees as up (not `fail` or `fail?`, not in a handshake, and heard from since this node started); and the run stops before it deletes anything unless that owner, asked directly (`CLUSTER SYNCSLOTS ORPHANCHECK`, over the connection and with the credentials an atomic slot migration uses), answers as itself and says it owns the slot in its own table and is not importing or migrating it (`SETSLOT`, or an atomic slot migration running or ended in the last few seconds). An owner that cannot be asked, or runs a version without these subcommands, stops it too. There is no option to skip any of this. A slot that comes to this node while it runs (`CLUSTER ADDSLOTS`, `CLUSTER SETSLOT IMPORTING` or `NODE`, an atomic slot migration into it, a failover) keeps every key it still has: the run leaves that slot from then on, and ends `stopped`, saying so; what gives this node the slot does not delete them first, as it does the keys of a slot that left this node. The questions to each owner go over one connection per owner for the whole run. While it runs, `CLUSTER ORPHANSLOTS` and `INFO cluster` leave its slots out, kept keys included; they are counted again when it ends, and the kept keys are listed again. `STATUS` is kept in memory only: it is empty before the first run and after a restart, so a run cut short by a restart shows as no run at all; `CLUSTER ORPHANSLOTS` then lists the keys it had not deleted. In `@admin`, `@dangerous` and `@slow`; refused in scripts. Never run on its own. |

### Configuration flags

| Flag | Default | Purpose |
|---|---|---|
| `--cluster-enabled yes\|no` | `no` | Activate cluster mode. Standalone otherwise. |
| `--cluster-node-timeout <ms>` | `15000` | PFAIL threshold. Lower values detect faster, increase false positives under jitter. |
| `--cluster-config-file <path>` | `nodes.conf` | Where the topology is persisted. |
| `--cluster-require-full-coverage yes\|no` | `yes` | Stop serving keyed commands while any slot is unassigned or its owner has failed. |
| `--cluster-replica-validity-factor <n>` | `10` | A replica last in step with its master longer ago than this many node timeouts (plus `repl-ping-replica-period`), or not since it started, does not stand for election when the master fails. `0`: stand whatever the age. A replica in a full sync never stands. Settable at runtime. |
| `--cluster-announce-ip <addr>` | (observed) | The address this node tells the cluster to reach it on — for NAT, containers and Kubernetes. |
| `--cluster-announce-port <port>` / `--cluster-announce-bus-port <port>` | client port / +10000 | The ports announced with it. |
| `--cluster-announce-client-port <port>` | `0` (the client port) | The port *clients* are told: in `MOVED`/`ASK` and `CLUSTER SLOTS`, `SHARDS` and `NODES`. Nodes keep reaching each other at the client port. For a NodePort, or a load balancer that maps ports. Settable at runtime. |
| `--cluster-bus-port-protected-mode yes\|no` | `no` | Refuse to start as a cluster node while the bus is unauthenticated. |
| `--cluster-slot-migration-handoff-max-lag-bytes <n>` | `1048576` | Atomic slot migration: how close the destination must be before writes are paused for the handoff. |
| `--cluster-slot-migration-write-pause-timeout <ms>` | `10000` | Atomic slot migration: how long the source waits for the takeover's answer before it asks the destination; writes stay paused until it knows. |

---

## Persistence

KiviDB supports two persistence mechanisms:

**RDB snapshots** — triggered manually:
```bash
SAVE      # blocking
BGSAVE    # background
LASTSAVE  # Unix timestamp of last successful save
```

Snapshots are written to `dump.kdb`. KiviDB also loads `dump.rdb` (Redis RDB format) at startup if `dump.kdb` is absent.

**AOF (Append-Only File):**
```bash
kividb --aof
BGREWRITEAOF   # trigger background rewrite
```

Write commands are appended to `appendonly.aof` and flushed every second.

A TTL is logged — and replicated — as the moment the key expires, not as a
duration: `SET k v EX 100` is recorded as `SET k v PXAT <unix-ms>`, `EXPIRE`
as `PEXPIREAT`, `HEXPIRE` as `HPEXPIREAT`, and so on. A key therefore expires
when it was meant to, however much later the log is replayed.

**Online backup** (Redis 8.10):

| Command | Description |
|---------|-------------|
| `BACKUP START` | Open a backup: write a BASE snapshot of the dataset as of this instant into the backup directory, and start collecting the writes that follow |
| `BACKUP LIST` | The files that are complete and safe to copy: BASE; after `SEAL`, also INCR and the manifest |
| `BACKUP SEAL` | Freeze the backup: it now holds everything up to this moment |
| `BACKUP STATUS` | `state`, `error`, start and end time |
| `BACKUP ABORT` | Cancel a backup that has not been sealed |
| `BACKUP CLEANUP` | Remove a sealed or failed backup's files |

A sealed backup is three files — `appendonly.aof.N.base.kdb`,
`appendonly.aof.N.incr.aof` and `appendonly.aof.manifest` — in
`--backupdirname` (default `backupdir`, under the working directory).
Restoring it gives the dataset as it was at the seal, not at the start, so the
nodes of a cluster can be started one at a time and sealed together. It works
with AOF on or off, on a master or a replica. `--backup-sealed-ttl <seconds>`
cleans a sealed backup up automatically (0, the default, keeps it).

To start a server from a backup:

```bash
kividb --preload-file aof:/path/to/appendonly.aof.manifest   # a sealed backup
kividb --preload-file rdb:/path/to/dump.kdb                  # a single snapshot
```

The file is loaded instead of the usual `dump.kdb` and `appendonly.aof`; a
target that cannot be loaded is fatal. See [`docs/PERSISTENCE.md`](docs/PERSISTENCE.md).

---

## Replication

```bash
kividb --replicaof 127.0.0.1 6379   # start as replica
REPLICAOF NO ONE                     # promote to master at runtime
```

Full resync sends a KDB snapshot followed by a live command stream.

| Option | Default | Purpose |
|---|---|---|
| `--masterauth <password>` / `--masteruser <user>` | | Credentials the replica presents to a master with `requirepass` or ACLs |
| `--repl-timeout <seconds>` | `60` | A replica declares the link dead after this long without a byte from the master; also bounds each handshake step. A master drops a streaming replica after this long without a `REPLCONF ACK`, and a replica receiving a full sync after this long without taking any part of the payload (a replica that takes it slowly but steadily is kept) |
| `--repl-ping-replica-period <seconds>` | `10` | How often the master puts a `PING` on an idle replication stream |
| `--repl-replica-max-backlog-bytes <bytes>` | `256mb` | The most a master queues for a streaming replica that does not keep up; past it the replica is dropped and must full-sync. Settable at runtime |
| `--repl-replica-sync-max-backlog-bytes <bytes>` | `1gb` | The most a master queues for a replica during its full sync, from the cut until the replica has loaded the dataset and drained its queue to a quarter of `repl-replica-max-backlog-bytes`. The replica reads nothing of the stream while it loads, so it has to hold everything written meanwhile. The larger of the two applies. Settable at runtime |
| `--shutdown-timeout <seconds>` | `10` | How long a master that is shutting down waits for each streaming replica to acknowledge the end of its write stream before it saves and exits. A replica that has it all is continued after the restart, without a full sync. `0`, `SHUTDOWN NOW` and `SHUTDOWN NOSAVE` do not wait. Settable at runtime |
| `--replica-full-sync-guard off\|empty\|shrink` | `empty` | Refuse a full resync that would replace this replica's dataset with an empty one (`empty`), or with one below `--replica-full-sync-guard-ratio` percent of its key count (`shrink`) |

`INFO replication` on a master reports `connected_slaves`, one
`slaveN:ip=…,port=…,state=online,offset=…,lag=…,queued=…` line per replica
(`offset` is what that replica has acknowledged, `lag` the seconds since it
last did, `queued` the bytes of the stream waiting to be sent to it),
`master_replid` and `master_repl_offset`, and `master_lost_dataset:1` while a
cluster master that came back without its dataset waits for its replica
(see below). On a replica it reports
`master_link_status` — `up` only when the replica is synced and receiving —
`master_last_io_seconds_ago`, `master_link_down_since_seconds` while the link
is down, `master_sync_in_progress`, `slave_repl_offset`, `master_replid` (the
id of the stream the offset counts in; all zeros before a master has answered
a PSYNC), and the guard's state
(`replica_full_sync_guard`, `replica_full_syncs_refused`,
`replica_last_sync_refusal`).

In a cluster, a master that starts with neither an AOF nor a snapshot from a
clean shutdown (killed outright, with no persistence), and that has replicas,
may be behind them: they hold the data it lost. It serves none of its slots
(`CLUSTERDOWN`) and answers a replica's `PSYNC` with `+LOSTDATA <node id>`. A
replica that holds the data takes over (an election, as `CLUSTER FAILOVER
FORCE`) and the old master becomes its replica; one that holds nothing says
so, and once every replica has, the master serves what it has: no sooner than
`cluster-node-timeout` after it started, and not while a replica it told
`+LOSTDATA` within `max(30 s, 6 × cluster-node-timeout)` has not answered so,
nor while one has only just failed (either may be taking over). It also serves
once every replica has failed and the last of them to fail has been failed for
`max(30 s, 6 × cluster-node-timeout)`, counted from when this master saw it fail
(a replica that has just failed may be the one taking over, its promotion not
yet heard of), or after the same time if no replica that knows
`+LOSTDATA` has asked. A replica takes no full sync from its master while it
stands in an election to replace it, nor once the cluster has it a master.

A cluster replica offered a full sync by the master its dataset came from
(the one it followed, or for a replica restarted from its AOF the one its
`nodes.conf` names), under a replication id other than the one its own dataset
is a position in, holds that master to `--replica-full-sync-guard-ratio` even
in `empty` mode, however long it was cut off: a dataset with far fewer keys
than its own is refused, and `replica_last_sync_refusal` says why. The guard
compares key counts only, the replica's counted without its keys past their
time: a master that holds at least that share of the keys, however old they
are, is followed. When this replica was streaming from that master within
`repl-timeout`, and the master has been up for less than 30 s (the shortest
time a master back without its dataset serves none of its slots), it takes
over from it instead. A master that was fenced has served nothing by then; one
that was not (its AOF on but lost or cut short, or a preload file) serves from
its start, and what it acknowledged in its first seconds is given up by the
takeover. Otherwise the master may have served writes of its own, and an
operator decides: `CLUSTER FAILOVER TAKEOVER` on the replica
keeps the replica's dataset and gives up what the master took since its
restart; `CONFIG SET replica-full-sync-guard off` on the replica takes the
master's dataset (the guard stays off until it is set back). A master flushed
on purpose (`FLUSHALL`) keeps its replication id, and the replica goes on
following it, as long as it has not restarted since.

A replica that has loaded a full sync holds the master's snapshot and can be
promoted by hand (`CLUSTER FAILOVER`, `TAKEOVER`) even if the master is lost
before it streams, once the snapshot's search indexes are rebuilt (they answer
`LOADING` until then, and a promotion meanwhile is refused); it stands in an
automatic election only once it has streamed (the age rule). With
`repl-diskless-load` dropping the old dataset first, a load that does not
complete leaves the replica with part of the dataset or none, and every
promotion is refused ("it has not finished loading its last full sync"). Bring
the master back; or, to serve what the replica holds and accept that the rest
is gone, run `CONFIG SET replica-full-sync-guard off` and then `CLUSTER
FAILOVER TAKEOVER` on it: only `TAKEOVER` with the guard off promotes such a
replica (set the guard back afterwards). A
clean stop (`SHUTDOWN`,
SIGTERM) leaves `dump.kdb.clean` beside the final snapshot to say it is whole.

A replica loads its own `dump.kdb` and AOF at startup before it contacts its
master. What reaches a replica is the *effect* of each write: a random pop as
the members it removed, a relative TTL as the moment of expiry, a
consumer-group read as the pending-list changes it made.

---

## Pattern matching

`KEYS`, `SCAN`, `HSCAN`, `SSCAN`, `ZSCAN`, and `PUBSUB CHANNELS` support glob-style patterns:

| Pattern | Matches |
|---------|---------|
| `*` | Any sequence of characters |
| `?` | Any single character |
| `h?llo` | `hello`, `hallo`, `hxllo` |
| `h*llo` | `hllo`, `heeeello` |
| `h[ae]llo` | `hello`, `hallo` |

---

## Error responses

| Prefix | Meaning |
|--------|---------|
| `ERR` | General error — wrong argument count, invalid value, syntax error |
| `WRONGTYPE` | Command used against a key holding the wrong data type |
| `NOAUTH` | Command requires authentication |
| `WRONGPASS` | Invalid username-password pair |
| `NOPERM` | Authenticated user lacks permission to run the command |
| `BUSYKEY` | `RESTORE` target key exists and `REPLACE` was not specified |
| `ERR Protocol error: …` | What the client sent cannot be a request — a count or length that is not a number, an argument over 512 MB, a line over 64 KB, unbalanced quotes. The connection is closed after this reply |
| `BUSY` | A script has been running for longer than `lua-time-limit`; only `SCRIPT KILL`, `FUNCTION KILL` and `SHUTDOWN NOSAVE` are accepted until it ends |

---

## Scripting commands (Lua)

Lua scripting (`EVAL`, `EVALSHA`, `SCRIPT …`, library functions, `FCALL`, etc.) is **optional**. Build and run with the **`lua` Cargo feature**:

```bash
cargo build --release --features lua
./target/release/kividb
```

Binaries built **without** `--features lua` respond to scripting-related commands with a documented **`ERR`** (subsystem requires Lua).

When enabled, behaviour aims for **Redis compatibility**: sandboxed Lua 5.4 (`mlua`), `redis.call` / `redis.pcall`, script caching, read-only variants, shebang flags on libraries, RESP2/RESP3 script replies, `SCRIPT KILL`, and related semantics. Deeply nested or cyclic single-element table returns stream `*1` prefixes and terminate with `-ERR reached lua stack limit`, matching Redis test expectations.

| Command | Syntax | Description |
|---------|--------|-------------|
| `EVAL` | `EVAL script numkeys key [key ...] arg [arg ...]` | Execute a Lua script |
| `EVALSHA` | `EVALSHA sha1 numkeys key [key ...] arg [arg ...]` | Execute a script already in the cache by SHA1 |
| `EVAL_RO` | `EVAL_RO script numkeys key [key ...] arg [arg ...]` | Read-only script; mutating commands fail |
| `EVALSHA_RO` | `EVALSHA_RO sha1 numkeys key [key ...] arg [arg ...]` | Read-only `EVALSHA` |
| `SCRIPT EXISTS` | `SCRIPT EXISTS sha1 [sha1 ...]` | Test whether SHA1 digests are loaded |
| `SCRIPT FLUSH` | `SCRIPT FLUSH [ASYNC \| SYNC]` | Clear the script cache |
| `SCRIPT LOAD` | `SCRIPT LOAD script` | Load script body; returns SHA1 |
| `SCRIPT KILL` | `SCRIPT KILL` | Stop the running script, if it has not written; one that has is answered `UNKILLABLE`, as in Redis, and runs on (`SHUTDOWN NOSAVE` is the way out) |
| `SCRIPT DEBUG` | `SCRIPT DEBUG YES \| SYNC \| NO` | Accepted; there is no Lua debugger, and scripts run as usual |
| `FUNCTION LOAD` | `FUNCTION LOAD [REPLACE] library-code` | Load a function library (first line `#!lua name=<library>`). The code runs with only `redis.register_function`, `redis.log` and the version constants in reach — no `redis.call`, no `math` — and cannot set globals; it is stopped after 500 ms. A load is all of a library or none of it: an error leaves the library it was to replace as it was. A function's name belongs to one library. Library names are case-sensitive. Refused at the memory limit |
| `FUNCTION DELETE` | `FUNCTION DELETE library-name` | Delete a library and its functions |
| `FUNCTION FLUSH` | `FUNCTION FLUSH [ASYNC \| SYNC]` | Delete every library |
| `FUNCTION LIST` | `FUNCTION LIST [LIBRARYNAME pattern] [WITHCODE]` | Libraries with their functions, each with its description and flags |
| `FUNCTION STATS` | `FUNCTION STATS` | The running function, if any (name, command, duration), and the number of libraries and functions |
| `FUNCTION KILL` | `FUNCTION KILL` | Stop the running function, if it has not written; refused while a script started with `EVAL` is running (`SCRIPT KILL` stops that) |
| `FUNCTION DUMP` / `FUNCTION RESTORE` | `FUNCTION DUMP` / `FUNCTION RESTORE payload [FLUSH \| APPEND \| REPLACE]` | Serialise every library, and load such a payload. The format is KiviDB's own |
| `FCALL` | `FCALL function_name numkeys key [key ...] arg [arg ...]` | Call a registered library function. It is held to the flags it was registered with: with `no-writes` it cannot write; at the memory limit it runs only if it has `allow-oom` or `no-writes` |
| `FCALL_RO` | `FCALL_RO function_name numkeys key [key ...] arg [arg ...]` | Read-only `FCALL`: refused for a function not registered with the `no-writes` flag |

---

## Observability commands

### SLOWLOG

Tracks commands that exceed a configurable execution-time threshold. Stored in a fixed-size ring buffer — oldest entries are evicted when `slowlog-max-len` is reached. The slowlog is per-server (shared across all connections) and persisted only in memory (cleared on restart).

**Configuration** (set at startup via CLI flags):

| Flag | Default | Description |
|------|---------|-------------|
| `--slowlog-log-slower-than` | off (`-1`) | Threshold in microseconds. `0` logs every command, a negative value none. Commands faster than this are not recorded |
| `--slowlog-max-len` | `128` | Maximum number of entries to keep. Oldest entries are evicted when full |
| `--slowlog-entry-max-argc` | `32` | Arguments kept per entry (Redis 8.8); the rest are summarised as `... (N more arguments)` |
| `--slowlog-entry-max-string-len` | `128` | Bytes kept per argument (Redis 8.8); the rest are summarised as `... (N more bytes)` |

**Commands:**

| Command | Syntax | Description |
|---------|--------|-------------|
| `SLOWLOG GET` | `SLOWLOG GET [count]` | Return the last `count` entries (default 10, as in Redis; `slowlog-max-len`, 128, is how many are kept), newest first. Returns an empty array if no entries exist |
| `SLOWLOG LEN` | `SLOWLOG LEN` | Return the current number of entries in the log |
| `SLOWLOG RESET` | `SLOWLOG RESET` | Clear all entries. Returns `OK` |

**Entry format** — each entry is an 8-element array, as in Redis 8.10:

```
*8
:<id>                     ← monotonically increasing integer, unique across the server lifetime
:<unix-timestamp-seconds> ← when the command started (not when it was logged)
:<duration-microseconds>  ← wall-clock time of execute_command only; excludes network I/O
*<n>                      ← the command tokens as a nested array, truncated as configured above
  $<len> <arg>
  ...
$<len> <client-addr>      ← host:port of the client connection
$<len> <client-name>      ← CLIENT SETNAME value, or empty string if unnamed
:<argc>                   ← how many arguments the command had before truncation
:0                        ← Redis's estimate of the CPU time in microseconds; KiviDB does not measure it
```

**Design notes:**

- Timing wraps only `execute_command` — RESP parsing and network I/O are excluded, matching Redis semantics
- Both the fast path (GET/SET/INCR etc.) and the slow path (AUTH, MULTI/EXEC, SUBSCRIBE) are timed
- Commands queued inside a `MULTI` block are each timed individually when `EXEC` runs them
- The underlying `SlowLog` type uses a `parking_lot::RwLock<VecDeque<SlowLogEntry>>` and an `AtomicU64` ID counter — reads never block writes for long
- `SLOWLOG GET`, `SLOWLOG LEN`, and `SLOWLOG RESET` themselves are timed and may appear in the log when `slowlog-log-slower-than = 0`

---

### LATENCY

Tracks per-event latency samples in memory, as Redis's latency monitor does. With `latency-monitor-threshold` set (milliseconds; `0`, the default, is off), a command that takes at least that long is recorded as `fast-command` if Redis flags it fast (`GET`, `SET`, ...) and as `command` otherwise, and an expire cycle as `expire-cycle`. Up to 180 samples per event are retained (matching Redis), oldest evicted first.

| Command | Syntax | Description |
|---------|--------|-------------|
| `LATENCY LATEST` | `LATENCY LATEST` | Return the most recent sample for each tracked event as `[[event, timestamp_secs, latest_ms, max_ms], ...]`, as Redis does |
| `LATENCY HISTORY` | `LATENCY HISTORY event` | Return all stored samples for `event` in chronological order as `[[timestamp_secs, latency_ms], ...]`. Returns an empty array for unknown events |
| `LATENCY RESET` | `LATENCY RESET [event ...]` | Clear all events (no args) or the named ones. Returns the number of events that had samples to clear |
| `LATENCY GRAPH` | `LATENCY GRAPH event` | Return Redis's ASCII graph of the history of `event`: a header with the high and the low, a rule, and a sparkline of `_`, `o`, `#` and `|`. Returns an error if the event has no samples |
| `LATENCY HISTOGRAM` | `LATENCY HISTOGRAM [command ...]` | Per command, its number of calls and how many took less than each power of two of microseconds (`calls`, `histogram_usec`) — a map under RESP3. With no arguments, every command that has been called |
| `LATENCY DOCTOR` | `LATENCY DOCTOR` | Return a human-readable diagnostic report. Flags events whose latest sample exceeds warning (≥100ms) or critical (≥500ms) thresholds. Returns Redis's exact clean-bill-of-health message when no issues are detected |

**Design notes:**

- `command` and `fast-command` are recorded where `execute_command` times the command, by `latency-monitor-threshold`, not by `slowlog-log-slower-than`; `INFO latencystats` gives each command's percentiles (`latency-tracking-info-percentiles`) from the same histogram as `LATENCY HISTOGRAM`
- One lock guards all events: a sample is recorded only for a command over the threshold, never on the fast path
- `SLOWLOG` and `LATENCY` are independent subsystems — resetting one does not affect the other

### HOTKEYS

Find the keys that cost the most (Redis 8.6). While a tracking session runs,
every command's execution time and network bytes are charged to the keys it
names; with no session running the cost to a command is one atomic load.

| Command | Syntax | Description |
|---------|--------|-------------|
| `HOTKEYS START` | `HOTKEYS START METRICS count [CPU] [NET] [COUNT k] [DURATION seconds] [SAMPLE ratio] [SLOTS count slot [slot ...]]` | Start a session tracking the named metrics; `COUNT` is how many keys to report per metric, `DURATION` stops it automatically, `SAMPLE` tracks one command in `ratio`, `SLOTS` restricts it to those hash slots |
| `HOTKEYS STOP` | `HOTKEYS STOP` | Stop the session; its results stay available |
| `HOTKEYS GET` | `HOTKEYS GET` | The session's settings and totals, and the top keys `by-cpu-time-us` and `by-net-bytes`; nil if there is none |
| `HOTKEYS RESET` | `HOTKEYS RESET` | Discard a stopped session's results |

### MEMORY

- **`MEMORY USAGE` estimates are approximate.** Usage is computed by sampling up to `SAMPLES` elements (default 5) and extrapolating — it does not walk every element for large collections. Results will differ from Redis's estimates because Redis tracks allocator-level overhead per object (jemalloc metadata, sds header, dictEntry, etc.) which KiviDB does not model. Treat the output as an order-of-magnitude guide, not an exact byte count.
- **`MEMORY STATS`: `used_memory` is what the process has allocated**, counted by the allocator on every platform. The resident-set figures come from `/proc/self/status` on Linux and the process counters on Windows. The allocator's own fragmentation fields are always `1.0`/`0`: KiviDB does not read them from the allocator (the system allocator, or mimalloc on Linux in the builds with Lua).
- **`MEMORY PURGE` calls `malloc_trim(0)` on Linux only.** On other platforms it is a no-op that returns `OK`. Even on Linux, `malloc_trim` only works with glibc's allocator, so it has no effect on what the builds with Lua allocate through mimalloc.
- **`MEMORY MALLOC-STATS` returns a minimal stub XML.** Full `malloc_info` output is not implemented. Tools that parse the detailed allocator statistics from Redis will receive an empty placeholder.
- **`MEMORY USAGE` does not account for expiry metadata.** Keys with a TTL have an additional entry in the expiry store (a separate shard map) that is not included in the reported byte count.

## Not yet supported

| Command / Feature | Notes |
|-------------------|-------|
| `XIDMPRECORD` | Redis 8.8 internal command for setting IDMP metadata on an existing stream message. Documented as internal, with no client-facing contract to implement against — omitted deliberately rather than guessed at. Every other Redis 8.8 command is supported; see [`docs/REDIS_8_8_COMMANDS.md`](docs/REDIS_8_8_COMMANDS.md). |

| Compact hash encoding (Redis 8.10) | `HIMPORT` is implemented and creates ordinary hashes; there is no separate memory-saving encoding for hashes that share field names |
| Stemming in Armenian, Basque, Catalan, Chinese, Hindi, Indonesian, Irish, Lithuanian, Malay, Nepali, Serbian, Tagalog and Yiddish | These languages are accepted and their words are not stemmed (the other 18 Redis languages are stemmed). `LANGUAGE_FIELD` is read from hashes, not JSON documents |
| `SORTBY` on a `GEO` field, `EXPLAINSCORE` | Refused with an error — ignoring them would return documents the query does not ask for. `SUMMARIZE` is accepted and returns fields whole |
| `search-global-timeout` (Redis 8.10) | Not implemented. Query `TIMEOUT`, `search-timeout` and `search-on-timeout` cut a query short; `search-timeout` is `0`, no limit, by default (Redis: 500) |
| `FT.HYBRID` `EXPLAINSCORE` and `WITHCURSOR` (Redis 8.10) | Refused with an error. `SHARD_K_RATIO` is accepted and changes nothing on one node |
| Per-client and server parse-batch metrics in `CLIENT LIST` / `INFO` (Redis 8.8) | Not reported |
| `client-output-buffer-limit` | Configurable, as in Redis, for `normal`, `pubsub` and `replica`. A replica's hard limit is `repl-replica-max-backlog-bytes` under another name, and during a full sync a replica is held to `repl-replica-sync-max-backlog-bytes` and not to the soft limit. A replica has no soft limit by default (Redis: 64 MB for 60 s); one that is set holds once the replica's queue has been under it after a full sync or partial resync. The limits count the bytes waiting, not the allocator's rounding of them: under the default 32 MB limit, Redis drops a subscriber for a 31 MB message and KiviDB delivers it |
| A master's replication ID across a restart, without the AOF | A master restarted without the AOF has a new ID, so its replicas resync in full. With the AOF on, a master stopped cleanly keeps its ID and offset, and one restarted after a crash continues a replica that holds the same data. (A restarted *replica* continues by partial resync.) |

The full account of Redis 8.4 – 8.10 is in
[`docs/REDIS_8_4_TO_8_10_PARITY.md`](docs/REDIS_8_4_TO_8_10_PARITY.md).

## Not supported by design

These commands return a documented `ERR` response. They are not stubs —
the error message explains the design decision. Clients that depend on
them will fail loudly rather than silently receiving incorrect results.

Scripting (`EVAL`, `SCRIPT`, `FUNCTION`, `FCALL`, …) is **supported when built with `--features lua`** (see [Scripting commands (Lua)](#scripting-commands-lua)). Default release binaries without that feature return **`ERR`** for those commands.

| Command | Reason |
|---------|--------|
| `MODULE LOAD/LOADEX/UNLOAD` | Requires `dlopen`, ABI versioning, and runtime command-table mutation. The Redis Modules C ABI is incompatible with KiviDB's safety model. `MODULE LIST` names the built-in families clients check for (`search`, `ReJSON`, `timeseries`, `vectorset`, and `bf`, Redis 8's name for the Bloom, Cuckoo, Count-min, Top-K and t-digest commands) with Redis 8.10's versions and an empty path, as Redis lists its built-in `vectorset`. |
| `FAILOVER` | Only meaningful in a Sentinel topology, which KiviDB does not implement. |
| `CLUSTER SLAVES` | Deprecated by Redis in favour of `CLUSTER REPLICAS`. Use `CLUSTER REPLICAS` instead. |

---

## Functional but with known limitations

| Feature | Limitation |
|---------|-----------|
| `OBJECT REFCOUNT` | Always returns 1; does not reflect actual Arc strong_count |
| `CONFIG SET` | All documented parameters apply immediately at runtime. `loglevel` updates the global level but does not suppress existing log call sites — log filtering is best-effort |
| `OBJECT IDLETIME` under `noeviction` | `0`: when and how often keys are used is recorded only while a `maxmemory-policy` that goes by it is selected, so that the default costs a command nothing |
| RDB import from `dump.rdb` | Every core Redis type, streams and hash fields with their own TTLs included, LZF-compressed strings, RedisJSON documents and function libraries. Search index definitions and dictionaries are left out (run `FT.CREATE` again); Bloom and Cuckoo filters, Count-min sketches and Top-K sketches load; a file with other module data (TimeSeries, VectorSet, t-digest) is refused. HyperLogLogs are not in Redis's layout yet ([#62](https://github.com/kividbio/kividb/issues/62)). See [docs/MIGRATING_FROM_REDIS.md](docs/MIGRATING_FROM_REDIS.md) |
| `WAIT` | Blocks using async polling with 1ms sleep intervals via `tokio::time::sleep`; does not use kernel wakeup. Accuracy is sufficient for production but not sub-millisecond |
| `WAITAOF` | Local AOF fsync is triggered immediately on `WAITAOF` via a flush request channel; fsync granularity depends on how fast the AOF writer task is scheduled. Replica AOF ack tracking is not implemented — `replica_fsynced` always returns 0 |
| `maxmemory` enforcement | Measured against allocated memory, and checked on every write (the figure a thread compares with is refreshed every 32 commands). Every Redis policy is implemented, including the 8.6 `allkeys-lrm` / `volatile-lrm`. A replica does not enforce it on what its master sends, and `EXEC` and scripts are checked once, when they start |
| `CLIENT PAUSE` | Enforced at the async task level using tokio cooperative scheduling with 1ms polling. `WRITE`-only mode (reads pass through, writes block) is fully supported |