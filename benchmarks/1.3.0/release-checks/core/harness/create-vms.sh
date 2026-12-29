#!/usr/bin/env bash
# Create the three machines of the core benchmark on Azure with the team's VM
# helper (spotvm.sh): one server and two load generators, all arm64, in one
# region. The helper makes one resource group, network and security group per
# VM, so there is no proximity placement group and no private link between
# them: the load generators reach the server over its public address, with
# security-group rules that admit only the other two machines (see README).
#
#   HELPER=path/to/spotvm.sh REGION=centralindia bash create-vms.sh
#
# Sizes (vCPU quota needed: 64 of the DPSv5 family):
#   srv   Standard_D32ps_v5  32 vCPU Ampere Altra, 128 GB, 16 Gbps   (server)
#   cl1   Standard_D16ps_v5  16 vCPU, 64 GB, 12.5 Gbps               (memtier, drives the run)
#   cl2   Standard_D16ps_v5  16 vCPU, 64 GB, 12.5 Gbps               (memtier)
# Auto-shutdown is SHUTDOWN_H hours (10) from creation as a backstop.
# Delete everything with: spotvm.sh --delete <rg>   (once per group)
set -euo pipefail
REGION=${REGION:-centralindia}
P=${PREFIX:-core}
HELPER=${HELPER:?path of spotvm.sh}
for spec in srv:Standard_D32ps_v5 cl1:Standard_D16ps_v5 cl2:Standard_D16ps_v5; do
  SPOT=0 QUICK=1 SHUTDOWN_H=${SHUTDOWN_H:-10} bash "$HELPER" "$P-${spec%%:*}" arm64 "${spec##*:}" "$REGION" \
    > "create-${spec%%:*}.log" 2>&1 &
done
wait
# Then, with the public addresses of the three machines in SRV, CL1, CL2:
#   - server group:  allow all ports from CL1 and CL2 only
#   - cl2 group:     allow ssh (22) from CL1 only
#   - cl1 group:     allow all ports from SRV and CL2 only
#   - give CL1 a key of its own and add it to authorized_keys on SRV and CL2
#   - lift the image's per-user open-file limit (90-kividb-nofile.conf, 65535) to 1000000
