# Monitoring with Prometheus and Grafana

KiviDB has no metrics endpoint of its own. It answers `INFO` as Redis does,
so it is monitored the way Redis is: with
[redis_exporter](https://github.com/oliver006/redis_exporter), which reads
`INFO` and serves Prometheus metrics. The KiviDB operator runs the same
exporter as a sidecar.

## Running the exporter

Run one exporter for each node, next to it:

```bash
docker run -d --network host -e REDIS_ADDR=redis://127.0.0.1:6380 \
  -e REDIS_PASSWORD_FILE=/run/secrets/kividb-password.json \
  -v /etc/kividb/kividb-password.json:/run/secrets/kividb-password.json:ro \
  oliver006/redis_exporter:v1.66.0
```

The password file maps each address to its password:
`{"redis://127.0.0.1:6380": "change-me"}`.

It serves on port 9121. Prometheus scrapes it:

```yaml
scrape_configs:
  - job_name: kividb
    static_configs:
      - targets: ["10.0.0.1:9121", "10.0.0.2:9121"]
```

On Kubernetes with the KiviDB operator, set `spec.monitoring.enabled: true`
on the `KividbCluster`: the operator adds the exporter to each pod, and its
chart's `ServiceMonitor` (`metrics.serviceMonitor.enabled`) has Prometheus
scrape it.

## The dashboard

[`examples/monitoring/grafana/dashboards/kividb.json`](../examples/monitoring/grafana/dashboards/kividb.json)
is a Grafana dashboard for these metrics. Import it (Dashboards → New →
Import) and pick your Prometheus data source. It has:

- **Overview**: up, uptime, role, clients, keys, memory and hit ratio, per
  node;
- **Commands**: commands per second, in all and by command, mean time per
  call, p99 latency, errors by type, failed and rejected calls;
- **Memory and keys**: used memory and RSS against `maxmemory`, keys by
  database, expired and evicted keys;
- **Clients and network**: connected and blocked clients, connections
  accepted and rejected, bytes in and out;
- **Persistence and replication**: time since the last save and its
  result, the AOF, each replica's link, connected replicas and their lag.

To try it, [`examples/monitoring`](../examples/monitoring) runs a master and
a replica, an exporter for each, Prometheus and Grafana:

```bash
cd examples/monitoring
docker compose --profile load up -d    # Grafana on http://localhost:3000
docker compose --profile load down     # when done
```

The `load` profile runs `redis-benchmark` against the master, so the graphs
move. It runs flat out until it is stopped. The ports are published on
localhost only, and Grafana lets anyone in as a viewer.

## What the exporter reports

From 1.3.0, the exporter reports 130 of the 164 metrics it reports for
Redis 8.10.3. The other 34 have no `INFO` field in KiviDB yet and are listed
in [`known-gaps.txt`](../benchmarks/redis-exporter-compat/known-gaps.txt):
among them pub/sub channel and pattern counts, watched keys, the allocator's
fragmentation figures, Lua memory and the I/O thread figures. The dashboard
uses none of them.

The fields added for the exporter, and what each reports:

| `INFO` field | What it reports |
|---|---|
| `client_recent_max_input_buffer`, `client_recent_max_output_buffer` (clients) | The largest query buffer, and the most output waiting to be written, of one client among those connected when `INFO` runs. Redis reports the largest over the last few seconds; KiviDB reports the clients as they are. |
| `client_query_buffer_limit_disconnections` | Clients closed for sending more than `client-query-buffer-limit` allows. |
| `evicted_clients` | Always `0`: `maxmemory-clients` is accepted and kept, and no client is evicted for it. |
| `acl_access_denied_auth`, `_cmd`, `_key`, `_channel` | A failed `AUTH`, and a command, key or channel the user's rules refuse (the refusals `ACL LOG` lists, counted whether or not `acllog-max-len` keeps entries). |
| `rdb_current_bgsave_time_sec`, `aof_current_rewrite_time_sec` | Whole seconds the `BGSAVE` or the checkpoint running now has taken, `-1` when none runs. |
| `latest_fork_usec` | Always `0`: a save and a checkpoint run in the server process, and nothing is forked. |
| `total_net_repl_input_bytes`, `total_net_repl_output_bytes` | Bytes a replica received from its master, and bytes a master sent to its replicas, full syncs included. |
| `mem_total_replication_buffers` (memory) | The bytes the replication backlog holds, the same as `mem_replication_backlog`. Each replica's own queue is in `mem_clients_slaves`. |
| `expire_cycle_cpu_milliseconds`, `expired_time_cap_reached_count`, `expired_stale_perc` | The time the background expiry's cycles have taken (wall-clock, all threads), the cycles that stopped because their time was up, and a moving average of the share of the keys a cycle looked at that were past their time, as Redis computes it. |

`CONFIG RESETSTAT` clears the counters.

Every release, the compat workflow runs redis_exporter v1.66.0 against
KiviDB and Redis 8.10.3 under the same workload
([`benchmarks/redis-exporter-compat`](../benchmarks/redis-exporter-compat))
and checks:

- **the scrape:** `redis_up`, no scrape error, and no error or warning in
  the exporter's log;
- **values:** 11 metrics match the workload's exact numbers (keys and
  expiring keys per database, SET, GET and failed INCR calls, `ERR` errors,
  hits and misses, blocked clients, the role), and four are checked only to
  be there or above zero (connected clients, time in SET, used memory, SET
  latency percentiles);
- **names:** which of Redis's metrics it also reports for KiviDB, and that
  each name in `known-gaps.txt` is one of them.

It runs a standalone server, so the replication metrics (the replica link,
connected replicas and their lag), the dashboard's replication panels and
the `redis_master_link_up` alert below aren't covered.

The exporter knows only Redis's `INFO` fields, so it leaves out the ones
KiviDB adds (`kividb_version`, `kividb_variant` and the rest). Read those
with `INFO` directly.

## Fields KiviDB adds to `INFO`

`INFO` has Redis 8.10's sections and fields, and these as well (`mem_not_counted_for_evict` and
`mem_aof_buffer` are Redis's names, listed for what KiviDB counts in them). `kividb_version` and
`kividb_variant` (`default`, `lua`, `tls` or `full`) are in `INFO server`, with `valkey_version`
(`9.0.1`), for clients that gate on the Valkey release.

| Section | Field | What it reports |
|---|---|---|
| `memory` | `mem_not_counted_for_evict`, `mem_aof_buffer` | What `maxmemory` leaves out of its count, and the writes on their way to the AOF. See [`maxmemory`](CONFIGURATION.md#configuration) |
| `memory` | `value_slab_bytes`, `value_slab_live_bytes`, `value_slab_full_free_bytes`, `value_slab_pool_bytes`, `mem_tables_mapped_blocks`, `mem_tables_mapped_bytes`, `mem_tables_mapped_kept` | The slabs and the table blocks that hold values and collections, and what active defrag can get back from them. See [Active defrag](CONFIGURATION.md#active-defrag) and [Resident memory](CONFIGURATION.md#resident-memory) |
| `memory` | `allocator_trims`, `allocator_trims_skipped_busy` | Times free memory was given back to the system once what is allocated had fallen, and times that was put off because the server was busy. See [Resident memory](CONFIGURATION.md#resident-memory) |
| `stats` | `expired_keys_active` | Of `expired_keys`, those the background expiry removed, not a read that found them past their time |
| `stats` | `oom_refused_queues_behind` | The writes refused with OOM while the AOF and replica queues were over their cap. See [PERSISTENCE.md](PERSISTENCE.md) |
| `stats` | `client_output_buffer_limit_disconnections` | Clients closed for holding more output than `client-output-buffer-limit` allows |
| `replication` | `replica_full_sync_guard`, `replica_full_syncs_refused`, `replica_last_sync_refusal` | On a replica: the `replica-full-sync-guard` setting, how many full syncs it has refused, and why it refused the last one (shown once it has refused one) |
| `replication` | `slave0:...,queued=<bytes>` | On a master, each replica's line has the bytes of the stream waiting to be sent to it besides Redis's fields |
| `cluster` | `cluster_orphan_slots`, `cluster_orphan_keys` | The slots this master holds keys of but does not serve, and those keys. See [COMPATIBILITY.md](COMPATIBILITY.md) |
| `cluster` | `cluster_import_cleanup_slots` | The slots whose keys, brought by an import that did not finish into the replica's old master, the promoted node still has to delete |
| `replication` | `master_lost_dataset:1` | Shown on a cluster master that started without the dataset it held. It serves none of its slots until a replica takes over |

The cluster fields are reported when `cluster-enabled yes`.

## Alerts worth having

| Alert | Expression |
|---|---|
| A node is down | `redis_up == 0` |
| A replica's link to its master is down | `redis_master_link_up == 0` |
| The last save failed | `redis_rdb_last_bgsave_status == 0` |
| Memory close to `maxmemory` | `redis_memory_used_bytes / redis_memory_max_bytes > 0.9 and redis_memory_max_bytes > 0` |
| Connections refused at `maxclients` | `increase(redis_rejected_connections_total[5m]) > 0` |
