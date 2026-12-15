# Harness: operator end-to-end on AKS (1.3.0)

Everything ran from a workstation with `az`, `kubectl`, `helm` and Python 3, and from an in-cluster runner pod. Nothing is built
locally: images are built in Azure Container Registry with `az acr build`, engine images come from GHCR.

| File | What it does |
|---|---|
| `build.sh` | builds the operator (manager, agent, GUI) from a kividb-operator checkout, the loader and the in-cluster S3 in ACR |
| `env.sh` | shell helpers (`k`, `q`, `mark`, `begin`, `chk2`, `hsig`, `masters`, `views`, `rinfo`, `cond`, `cpcli`, ...). Set `D` (work dir) and `A` (ACR login server); `ENG` is the engine image under test |
| `ns.yaml`, `nd.yaml`, `runner.yaml` | namespace, in-cluster S3, `cli`/`curl` pods (pinned to the node labelled `e2e-infra=true`), the privileged hostPID DaemonSet that signals an engine by its host PID, the runner pod |
| `values-operator.yaml` | Helm values: the ACR images of the operator under test |
| `rep.yaml`, `shd.yaml` | the replicated cluster (1 master + 2 replicas) and the sharded cluster (3 x (1+1)), both on 1.2.2 at first |
| `loader-*.yaml`, `loader/`, `fakes3/` | the acked-write loader for each cluster (Go, go-redis v9; open loop, 5 s deadline per SET, every ack in a bitset, `/verify` reads every acked key back) and an in-memory S3 |
| `run-c3-rep.sh`, `run-c3-shd.sh`, `run-c3-seq.sh` | the replicated track, the sharded track (run side by side) and the sequential part (drain, bulk load, reshards, GUI, backups, second reshard cycle) |
| `scen-*.sh` | one scenario each: `upgrade`, `dbops`, `stop` (SIGSTOP), `kill2` (in-place SIGKILL or force delete), `del`, `drain`, `reshard`, `roll`, `c1`, `gui`, `backup`, `mem` |
| `dirhold.sh` | data-dir hold checks 1, 2, 4, 5, 6 (and 7 in part): `bash dirhold.sh check1` |
| `dh071.sh`, `dh071b.sh`, `dh071c.sh` | checks 3 and 8: functions for clusters made by the released 0.7.1 operator in a hand-made `/data/sub`; `dh071c.sh` drives the whole sequence (`clean`, `old`, `make`, `new`, `holdstep`, `dist`, `back3`, `deny`, `c3c`, `check8`) |
| `postdrain.sh` | state of the held clusters after the node drain |
| `rinfo.sh`, `mon.sh`, `monshd.sh`, `pingall.sh`, `repcheck.sh` | monitors run inside the `cli` pod |
| `capture.sh`, `start.sh`, `runner-setup.sh` | Events, operator log and pod watch appended to files for the whole run; start of the capture; tools in the runner pod |
| `build_results.py`, `summarize.py`, `charts.py`, `titles.json` | turn the marks, Events and loader output into tables and charts |
| other `scen-*.sh`, `run-*.sh`, `guard.yaml`, `fx.yaml` | scripts of earlier plans that this run does not use |

Order: create RG, ACR and AKS (4 x Standard_D4s_v5, Azure CNI overlay, `--attach-acr`), build the images, replace `<acr>` in the yaml files,
`kubectl apply -f ns.yaml -f nd.yaml -f runner.yaml`, label one node `e2e-infra=true`,
`kubectl apply --server-side -f <checkout>/charts/kividb-operator/crds/`, `helm install kividb-operator <checkout>/charts/kividb-operator -n kividb-system --create-namespace -f values-operator.yaml`,
copy `harness/` to `/h` in the runner and the chart to `/h/chart`, run `runner-setup.sh`, apply `rep.yaml shd.yaml` and the loaders, then `start.sh`, the two tracks together, `run-c3-seq.sh`, the data-dir checks.
