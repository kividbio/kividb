#!/usr/bin/env bash
# setup-server.sh: Azure D32s_v5 server VM (Ubuntu 24.04 x86_64). Installs the engines the harness starts, pinned versions.
# KiviDB binaries (1.3.0 default build, 1.2.2 default build) are copied to ~/bin130 / ~/bin122 by the driver.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
REDIS_VERSION=${REDIS_VERSION:-8.10.3}
VALKEY_VERSION=${VALKEY_VERSION:-9.1.3}
DRAGONFLY_VERSION=${DRAGONFLY_VERSION:-v2.0.2}
GARNET_VERSION=${GARNET_VERSION:-v2.2.5}
DOTNET_CHANNEL=${DOTNET_CHANNEL:-10.0}
sudo apt-get update -qq
sudo apt-get install -y -qq build-essential pkg-config libssl-dev git curl jq sysstat python3 xz-utils libicu-dev numactl > /dev/null
sudo sysctl -qw net.core.somaxconn=65535 net.ipv4.tcp_max_syn_backlog=65535
printf '* soft nofile 1000000\n* hard nofile 1000000\n' | sudo tee /etc/security/limits.d/bench.conf > /dev/null
sudo mkdir -p /etc/systemd/system.conf.d && printf '[Manager]\nDefaultLimitNOFILE=1000000\n' | sudo tee /etc/systemd/system.conf.d/nofile.conf > /dev/null
mkdir -p ~/bin ~/src ~/logs ~/kivi-benchmark/scripts
cd ~/src
if [ ! -x ~/bin/redis-server ]; then
  curl -fsSL "https://github.com/redis/redis/archive/refs/tags/${REDIS_VERSION}.tar.gz" -o redis.tgz
  tar -xzf redis.tgz
  (cd "redis-${REDIS_VERSION}" && make -j"$(nproc)" > ~/src/redis-build.log 2>&1)
  install -m 0755 "redis-${REDIS_VERSION}/src/redis-server" "redis-${REDIS_VERSION}/src/redis-cli" ~/bin/
fi
sudo install -m 0755 ~/bin/redis-server ~/bin/redis-cli /usr/local/bin/
if [ ! -x ~/bin/valkey-server ]; then
  curl -fsSL "https://download.valkey.io/releases/valkey-${VALKEY_VERSION}-noble-x86_64.tar.gz" -o valkey.tgz
  tar -xzf valkey.tgz
  install -m 0755 "valkey-${VALKEY_VERSION}-noble-x86_64/bin/valkey-server" ~/bin/valkey-server
fi
if [ ! -x ~/bin/dragonfly ]; then
  curl -fsSL "https://github.com/dragonflydb/dragonfly/releases/download/${DRAGONFLY_VERSION}/dragonfly-x86_64.tar.gz" -o df.tgz
  tar -xzf df.tgz
  install -m 0755 dragonfly-x86_64 ~/bin/dragonfly
fi
if [ ! -x ~/garnet/GarnetServer ]; then
  curl -fsSL https://dot.net/v1/dotnet-install.sh -o dotnet-install.sh
  bash dotnet-install.sh --runtime dotnet --channel "$DOTNET_CHANNEL" --install-dir ~/dotnet > /dev/null
  curl -fsSL "https://github.com/microsoft/garnet/releases/download/${GARNET_VERSION}/linux-x64-based.tar.xz" -o garnet.txz
  rm -rf g && mkdir g && tar -xJf garnet.txz -C g
  rm -rf ~/garnet && mv "g/net${DOTNET_CHANNEL}" ~/garnet
  chmod +x ~/garnet/GarnetServer
  echo "$GARNET_VERSION" > ~/garnet/VERSION
fi
echo "redis:     $(~/bin/redis-server --version)"
echo "valkey:    $(~/bin/valkey-server --version)"
echo "dragonfly: $(~/bin/dragonfly --version 2>&1 | head -1)"
echo "garnet:    $(cat ~/garnet/VERSION)"
uname -r; nproc
echo SERVER-SETUP-DONE
