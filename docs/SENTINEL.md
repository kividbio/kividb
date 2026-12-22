# Redis Sentinel

KiviDB has no Sentinel of its own, but Redis Sentinel can watch a KiviDB
master and its replicas and fail over between them. Sentinel tells a replica
to take over (`REPLICAOF NO ONE`), points the others at it, and turns the
old master into a replica when it comes back. Clients that find the master
through Sentinel follow it.

This is tested by `scripts/sentinel/run.sh`, which the
[Sentinel workflow](../.github/workflows/sentinel.yml) runs on each release
and by hand. Three KiviDB nodes run under three Sentinels from Redis 8.10.3,
the nodes and the Sentinels each with a password. The master fails over
four ways:

- **killed** (SIGKILL), once with each of redis-py, ioredis and Lettuce, and
  started again after;
- **by hand**, with `SENTINEL FAILOVER`, the master up throughout;
- **paused** (SIGSTOP) until a replica has been promoted, then let go: it
  comes back as a master, and Sentinel turns it into a replica;
- **killed after the passwords are changed at run time** on every node
  (see "Changing the passwords" below) and an ACL user is added with
  `ACL SETUSER`, and started again from the file `CONFIG REWRITE` wrote:
  the user is there after the restart.

Each time, the test checks these things:

1. a replica is promoted, and the other replica follows it;
2. the client goes on writing to the new master without a restart;
3. the old master comes back as a replica, with the client's writes;
4. the new master's config file names no master;
5. the others' config files name the new master;
6. all three nodes hold the client's last write, and a write the master
   acknowledged with `WAIT 1` before the failover;
7. each node's config file has `dir` its own directory, and `CONFIG GET
   dir` gives the same.

With `down-after-milliseconds 2000`, a replica is promoted 4 to 9 seconds
after the master dies or stops.

## Setting it up

**Start each node from a config file, named with `--configfile`.** After
every `REPLICAOF` it sends, Sentinel sends `CONFIG REWRITE`, so a node that
restarts keeps the role Sentinel gave it. A node started without a config
file refuses `CONFIG REWRITE`, and the failover still works, but a node
restarted that way comes back with the role on its command line.

Sentinel is tested with KiviDB 1.3.0 and later.

A node, the master and both replicas alike (`replicaof` only on the
replicas):

```
port 6380
dir /var/lib/kividb
requirepass change-me
masterauth change-me
replicaof 10.0.0.1 6380
```

Give every node the same `requirepass` and `masterauth`: any of them may
become the master.

A Sentinel (`redis-sentinel sentinel.conf`, three or more of them, on
separate hosts):

```
port 26379
requirepass sentinel-password
sentinel sentinel-pass sentinel-password
sentinel monitor kividb 10.0.0.1 6380 2
sentinel auth-pass kividb change-me
sentinel down-after-milliseconds kividb 5000
sentinel failover-timeout kividb 60000
```

Sentinel adds the replicas and the other Sentinels to its file itself, once
it sees them. `requirepass` protects the Sentinel itself, and
`sentinel-pass` is what it uses with the other Sentinels: give them all the
same one. The clients need it too (below).

**Changing the passwords.** Without a restart: on every node set the new
`masterauth` first, then the new `requirepass` (`CONFIG SET`); give the
Sentinels the new one (`SENTINEL SET <master-name> auth-pass <password>`);
then `CONFIG REWRITE` on every node. Links already up stay up, and
`CONFIG REWRITE` writes the current `requirepass`, `masterauth` and
`masteruser`, quoted as Redis quotes them, so a node restarted from its
file uses the new ones. ACL users made with `ACL SETUSER` are written as
`user` lines too, unless an `aclfile` is set (then `ACL SAVE` keeps them).

**Choosing the replica to promote.** `replica-priority` works as in Redis:
Sentinel promotes the replica with the lowest priority first, and never one
with priority `0`. `replica-announced no` hides a replica from Sentinel.
See [CONFIGURATION.md](CONFIGURATION.md).

## Addresses

Sentinel learns each replica's address from its master's `INFO
replication`, which gives the address the replica connected from, or the
one it announces with `replica-announce-ip`. Sentinel and the clients must
be able to reach each replica at that address.

- **They can** on one network, with host networking, or with Sentinel and
  the clients inside the same Kubernetes cluster (pod IPs).
- **They can't** behind NAT or Docker's port mapping. There, the master
  reports a replica at its container address, with the port
  `replica-announced-port` gives, for example `172.22.0.3:17602`, and no
  one outside reaches that.

Behind NAT or port mapping, set `replica-announce-ip` and
`replica-announced-port` on each replica to the address and port the others
reach it on. The replica sends them to its master when it connects; after a
`CONFIG SET replica-announce-ip`, the master lists the new address once the
replica reconnects, as in Redis. An address with a comma or a control
character in it is refused, which Redis does not do: the replica logs the
refusal and replicates all the same, listed by the address it connects from.

`replica-announced-port` (or `replica-announce-port`, Redis's name for it)
is read only when the server starts. `CONFIG SET replica-announce-port`
answers `OK` but does not change the port the replica announces, even when
it reconnects. To change it, set it in the configuration file, or run
`CONFIG REWRITE` after the `CONFIG SET`, and restart the replica.

## Clients

Point the client at the Sentinels and the master's name, not at a node:

- **redis-py**: `Sentinel([("10.0.0.5", 26379), ...], password=..., sentinel_kwargs={"password": ...})`,
  then `master_for("kividb")`, or `slave_for("kividb")` for reads from a
  replica;
- **ioredis**: `new Redis({ sentinels: [{ host, port }, ...], name: "kividb", password, sentinelPassword })`;
- **Lettuce**: `RedisURI.Builder.sentinel(host, port, "kividb", sentinelPassword).withSentinel(host, port, sentinelPassword).withPassword(...)`.

These three are the ones tested. A write sent while the master is down
fails, and the client gets the error. Once the client has found the new
master through the Sentinels, its writes go there. Replication is
asynchronous, as in Redis, so a write acknowledged just before the master
died may not have reached the replica that took over. `min-replicas-to-write`
limits how many such writes there can be.

## Running the test

On Linux, with Docker, Python 3, Node and Maven:

```bash
KIVIDB_IMAGE=kividb/kividb:v1.3.0 scripts/sentinel/run.sh
```

Or with binaries, on Linux or macOS:

```bash
KIVIDB_BIN=target/release/kividb SENTINEL_BIN=$(which redis-sentinel) scripts/sentinel/run.sh
```

`CLIENTS="redis-py"` runs the kill round with that client only, and the
other two rounds with the first one listed. `NODE_KIND=redis` runs the same test
with Redis nodes (`KIVIDB_BIN` then names a `redis-server`), to tell a
problem in the test from one in KiviDB.
