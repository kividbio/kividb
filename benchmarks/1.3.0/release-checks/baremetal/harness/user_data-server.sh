#!/bin/bash
export DEBIAN_FRONTEND=noninteractive
shutdown -h +180
apt-get update -y && apt-get install -y redis-tools curl
printf '* soft nofile 1000000\n* hard nofile 1000000\n' >> /etc/security/limits.conf
sysctl -w net.core.somaxconn=65535
touch /tmp/ud-done
