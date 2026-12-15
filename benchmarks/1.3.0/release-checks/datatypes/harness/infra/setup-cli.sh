#!/usr/bin/env bash
# Load-generator VM (Azure Standard_D16ps_v5, arm64): memtier_benchmark 2.5.2 built from source.
set -u
sudo apt-get install -y -qq build-essential autoconf automake libpcre3-dev libevent-dev pkg-config zlib1g-dev libssl-dev git sysstat > /dev/null
echo "* soft nofile 65535" | sudo tee -a /etc/security/limits.conf > /dev/null
echo "* hard nofile 65535" | sudo tee -a /etc/security/limits.conf > /dev/null
(cd /tmp && rm -rf memtier && git clone -q --depth 1 --branch 2.5.2 https://github.com/RedisLabs/memtier_benchmark memtier && cd memtier && autoreconf -ivf > /dev/null 2>&1 && ./configure > /dev/null && make -j16 > /tmp/mt-build.log 2>&1 && sudo make install > /dev/null)
mkdir -p ~/out
/usr/local/bin/memtier_benchmark --version | head -n1
echo CLI-DONE
