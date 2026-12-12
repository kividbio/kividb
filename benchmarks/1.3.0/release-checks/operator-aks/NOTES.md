# Notes (AKS operator end-to-end, 1.3.0 on the distroless image base, operator master 5f6ab4f)

- Resource group `kividb-...-opaks-17934` in centralindia (tagged with its purpose), Basic ACR, AKS free tier, 4 x Standard_D4s_v5, Azure CNI overlay, `--attach-acr`. Created 12:22 UTC on 2026-12-11, deletion started about 14:05 UTC. The AKS node resource group `MC_kividb-...-opaks-17934_aks5_centralindia` went with it. Both groups were checked with `az group exists` after the deletion (see the end of this file). Scenarios ran from an in-cluster runner pod (cluster-admin through in-cluster RBAC).
- Rerun: create the group, ACR and AKS; build the operator (`Dockerfile`, `Dockerfile.agent`, `Dockerfile.gui`), `harness/loader` and `harness/fakes3` with `az acr build` (a push can fail once on a transient error: run it again); replace `<acr>` in the yaml files and `start.sh`; `kubectl apply -f ns.yaml -f nd.yaml -f runner.yaml`; label one node `e2e-infra=true`; apply the operator CRDs server-side; `helm install` with `values-operator.yaml`; copy `harness/` to `/h` in the runner (set `MSYS_NO_PATHCONV=1` in Git Bash or `-C /` is rewritten) and the chart to `/h/chart`, then run `runner-setup.sh`; apply `rep.yaml shd.yaml loader-rep.yaml loader-shd.yaml` and reset the loaders' errors once both clusters are Running; with `D=/work A=<acr login server>` exported run `start.sh`, then `run-c3-rep.sh` and `run-c3-shd.sh` together (with `dirhold.sh check1`, `check6`, `check2`, `check4`, `check5` in sequence beside them), then `run-c3-seq.sh`. Then `scen-gui.sh` again, a last `chk2` on both loaders, and `dh071c.sh` (`clean`, `old`, `make`, `new`, `holdstep`, `dist`, `check8 dh8`, `back3`, `deny`; `make1 dh3c dh3c-acl 1` then `c3c` for a fresh pod).
- Order and times (UTC, 2026-12-11): tracks 12:32-12:57, seq 12:57-13:20, data-dir checks 1, 2, 4, 5, 6 beside the tracks (12:32-12:51), GUI again 13:20, variants (standalone `-lua`, `-full`) 12:58-13:02, checks 3 and 8 13:27-14:00.

## Deviations from the previous run's method

- The engine images are the published 1.3.0 images (the 1.2.2 start image is the same as in the previous run). The operator is the same master commit `5f6ab4f` as the previous run, so the numbers compare; 0.7.1 has no released successor and the data-dir hold is only in master.
- A completed backup Job pod carries the label the reshard script counts, so the second cycle waited; the Job `shd-bk-131208` was deleted (archive already in S3 and verified).
- B8 ran twice. In the sequence the sign-in step failed on the chart path that is not in the runner (as in the previous run), so no promote ran under load. It ran again after the sequence with the chart copied to `/h/chart`: sign-in, promote 202, loader checked. The files `res/B8-gui-*` and the table are the second run.
- Data-dir checks 3 and 8 are now one script (`dh071c.sh`) instead of hand steps. The operator is swapped to the released 0.7.1 images with `helm upgrade --reuse-values` and back to the images under test. `dh3c` was added to reproduce the CONFIG-denied case on a pod that had not been recreated; `deny` (on `dh3b`) ran after the disturbances. The `deny` and `c3c` steps wait on a condition value that is empty once the hold ends, so they ran to their time limits; the first was stopped by hand after its result line (`after +config allowed: //`) and the final state of `dh3c` was read by hand (line appended to `evidence/dh071/deny-fresh.txt`). `dh3b` was deleted by the `clean` step before its final-state line.
- `clean` (start of the `dh071c.sh` sequence) deleted all clusters, so the key figures of `rep` and `shd` are from before it.
- Harness `rm` calls inside pods in `scen-backup.sh` were replaced by `mv` (as in the previous run).
- The laptop's API-server link was not a problem this time; the runner pod was still used for every scenario.

## Harness changes

New: `dh071c.sh`. Changed: `env.sh` (engine image tag, group name), `README-harness.md`. The scripts of earlier plans that this run does not use are still in the folder.

## Not run

- Data-dir check 2 with a leftover `/data/sub`; check 7 with a real kubelet Secret delay (only the restart right after the release ran).
- TLS image and TLS-enabled clusters (no certificate setup in the harness), the AOF-off sharded cluster, operator 0.6.1 upgrade, SIGSTOP of a replica.

Nothing pushed or posted. Images lived only in the private ACR (deleted with the group); the kubeconfig stayed in the session scratch folder.

Cleanup: `az group exists` returned false for the resource group and for its AKS node group after the deletion (2026-12-11, about 14:15 UTC); no group of this run is left.
