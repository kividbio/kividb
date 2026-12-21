#!/bin/bash
# Server: base packages, Redis from Redis's own apt repository (pinned), Docker
# (for the Valkey bundle with valkey-search only). Engines: install-engines.sh.
export DEBIAN_FRONTEND=noninteractive
shutdown -h +540
REDIS_DEB="6:8.12.2-1rl1~jammy1"
apt-get update -y
apt-get install -y curl wget gpg lsb-release git iproute2 sysstat python3 xz-utils libicu-dev docker.io
curl -fsSL https://packages.redis.io/gpg | gpg --dearmor -o /usr/share/keyrings/redis-archive-keyring.gpg
echo "deb [signed-by=/usr/share/keyrings/redis-archive-keyring.gpg] https://packages.redis.io/deb $(lsb_release -cs) main" > /etc/apt/sources.list.d/redis.list
apt-get update -y
apt-get install -y --allow-downgrades "redis=$REDIS_DEB" "redis-server=$REDIS_DEB" "redis-tools=$REDIS_DEB" || apt-get install -y redis
systemctl disable --now redis-server || true
usermod -aG docker ubuntu
printf '* soft nofile 1000000\n* hard nofile 1000000\n' >> /etc/security/limits.conf
sysctl -w net.core.somaxconn=65535
touch /tmp/ud-done
