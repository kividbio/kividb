#!/bin/bash
set -e
shutdown -h +180
export DEBIAN_FRONTEND=noninteractive
apt-get update -y
apt-get install -y build-essential autoconf automake libpcre3-dev libevent-dev pkg-config zlib1g-dev libssl-dev git redis-tools python3
printf '* soft nofile 1000000\n* hard nofile 1000000\n' >> /etc/security/limits.conf
sudo -u ubuntu -H bash -c 'cd /home/ubuntu && git clone https://github.com/RedisLabs/memtier_benchmark && cd memtier_benchmark && git checkout --quiet 2.5.2 && autoreconf -ivf && ./configure && make -j$(nproc)'
cd /home/ubuntu/memtier_benchmark && make install
touch /tmp/ud-done
