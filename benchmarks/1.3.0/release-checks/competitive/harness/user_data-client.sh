#!/bin/bash
# Load generator: memtier_benchmark 2.5.2, redis-cli, Python (redis, numpy, h5py)
# and the two redis/vector-db-benchmark pins the vector suite uses.
shutdown -h +540
export DEBIAN_FRONTEND=noninteractive
apt-get update -y
apt-get install -y build-essential autoconf automake libpcre3-dev libevent-dev pkg-config zlib1g-dev libssl-dev git redis-tools python3 python3-pip python3-venv sysstat libhdf5-dev dpkg-dev
printf '* soft nofile 1000000\n* hard nofile 1000000\n' >> /etc/security/limits.conf
sudo -u ubuntu -H bash -c 'cd /home/ubuntu && git clone -q https://github.com/RedisLabs/memtier_benchmark && cd memtier_benchmark && git checkout --quiet 2.5.2 && autoreconf -ivf >/dev/null 2>&1 && ./configure >/dev/null && make -j$(nproc) >/dev/null'
cd /home/ubuntu/memtier_benchmark && make install
sudo -u ubuntu -H bash -c 'python3 -m venv ~/venv && ~/venv/bin/pip install -q redis==5.2.1 numpy h5py'
touch /tmp/ud-done
