#!/usr/bin/env bash
# setup-client.sh: Azure D32s_v5 load generator VM (Ubuntu 24.04 x86_64): memtier_benchmark 2.5.2 and redis-cli.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
sudo apt-get update -qq
sudo apt-get install -y -qq build-essential autoconf automake libpcre3-dev libevent-dev pkg-config zlib1g-dev libssl-dev git redis-tools python3 sysstat > /dev/null
printf '* soft nofile 1000000\n* hard nofile 1000000\n' | sudo tee /etc/security/limits.d/bench.conf > /dev/null
sudo sysctl -qw net.core.somaxconn=65535
mkdir -p ~/kivi-benchmark/scripts ~/results
if ! command -v memtier_benchmark > /dev/null; then
  cd ~ && git clone -q https://github.com/RedisLabs/memtier_benchmark && cd memtier_benchmark && git checkout --quiet 2.5.2 && autoreconf -ivf > /dev/null 2>&1 && ./configure > /dev/null && make -j"$(nproc)" > /dev/null 2>&1 && sudo make install > /dev/null
fi
memtier_benchmark --version | head -n 1
echo CLIENT-SETUP-DONE
