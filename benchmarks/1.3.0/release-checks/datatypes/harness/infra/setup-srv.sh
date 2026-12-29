#!/usr/bin/env bash
# Server VM (Azure Standard_D32ps_v5, arm64, Ubuntu 24.04): Redis 8.10.3 from source and the engine images.
# The VM comes from spotvm.sh (Docker, redis-cli and a Rust toolchain are in its image). KiviDB 1.3.0 and 1.2.2 are the
# published linux-aarch64 release tarballs, copied to ~/bin/kividb-1.3.0 and ~/bin/kividb-1.2.2.
set -u
REDIS_VER=8.10.3
sudo apt-get update -qq
sudo apt-get install -y -qq build-essential pkg-config libssl-dev python3-matplotlib sysstat > /dev/null
sudo systemctl start docker
echo "* soft nofile 65535" | sudo tee -a /etc/security/limits.conf > /dev/null
echo "* hard nofile 65535" | sudo tee -a /etc/security/limits.conf > /dev/null
echo 'vm.overcommit_memory = 1' | sudo tee /etc/sysctl.d/99-perf.conf > /dev/null
echo 'net.core.somaxconn = 65535' | sudo tee -a /etc/sysctl.d/99-perf.conf > /dev/null
sudo sysctl -q --system
(cd /tmp && curl -sSfL "https://github.com/redis/redis/archive/refs/tags/$REDIS_VER.tar.gz" -o r.tgz && tar xzf r.tgz && cd "redis-$REDIS_VER" && make -j32 > /tmp/redis-build.log 2>&1 && cp src/redis-server src/redis-cli "$HOME/bin/") 
~/bin/redis-server --version
for img in valkey/valkey:9.1.3 docker.dragonflydb.io/dragonflydb/dragonfly:v2.0.2 apache/kvrocks:2.17.0; do sudo docker pull -q "$img" || echo "PULL FAIL $img"; done
sudo mkdir -p /mnt/kvrocks && sudo chmod 777 /mnt/kvrocks
echo SETUP-DONE
