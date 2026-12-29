#!/bin/bash
# x86_64 pair for the vector-set (VADD / VSIM) comparison: Garnet ships its
# DiskANN vector-set library for linux-x64 only. Server and client both get
# this; the server installs the three engines with install-x86.sh.
shutdown -h +300
export DEBIAN_FRONTEND=noninteractive
apt-get update -y
apt-get install -y curl xz-utils libicu-dev python3 python3-venv sysstat redis-tools
printf '* soft nofile 1000000\n* hard nofile 1000000\n' >> /etc/security/limits.conf
sysctl -w vm.overcommit_memory=1
sudo -u ubuntu -H bash -c 'python3 -m venv ~/venv && ~/venv/bin/pip install -q redis==5.2.1 numpy h5py'
touch /tmp/ud-done
