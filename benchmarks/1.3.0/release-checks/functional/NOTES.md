# 1.3.0 functional release checks: notes

Rerun: create the VMs with `spotvm.sh` (sizes in `README.md`), copy the release tarballs to the staging directory named in `harness/run/install.sh` and run `harness/run/install.sh`, which installs the four 1.3.0 variants and 1.2.2 (default, full) into
`~/bin`, `~/bin122`, `/opt/kv`, `/opt/kv130` and `/opt/kv122`. Then per area: expiry `idle.py`, `load.py`; persistence
`drive.sh`, `powerloss_rounds.sh`; replication `fo_run.sh`, `sen_run.sh`, `mixed.sh`, `mixed_fexp.sh`, `eq.sh`; cluster
`harness/run3/cl3_drive.sh` (after `cl3_setup.sh`); snapshot `snapcompat.sh`; Tcl suite `harness/run/tcl_all.sh`.

Method notes:
- `persistence/drive.sh` expects the persistence files flat in `~/harness`.
- `node.sh` has the engines `kv130` (`/opt/kv130/kividb`), `kv122` (`/opt/kv122/kividb`) and `kividb` (`/opt/kv/kividb`);
  `fo_run.sh` and `sen_run.sh` compare `kividb_version` of every server with the label and stop with exit 3 on a mismatch.
- `cl3_drive.sh` checks the version of every node before the failover and after the pass; it wants `1.3.0`.
- Scripts need LF line ends; normalize before copying from a Windows checkout.
- 1.3.0 is started with `--enable-debug-command yes` where `DEBUG` is used; 1.2.2 has no such option.
- The replication and cluster VMs run the three servers as network namespaces (`harness/netns/`).
