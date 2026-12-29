#!/usr/bin/env bash
# setup_ns.sh: three network namespaces (n1..n3) stand in for the three server VMs of the earlier runs; the root
# namespace is the client VM. A bridge (10.92.1.10) joins them; each namespace has its own eth0 (10.92.1.11-13),
# its own /data (bind-mounted from /vm/nN) and its own CPU set (n1 0-3, n2 4-7, n3 8-11; the client keeps 12-15).
set -eu
sudo mkdir -p /data; grep -q " vm$" /etc/hosts || echo "127.0.1.1 vm" | sudo tee -a /etc/hosts >/dev/null
sudo sysctl -q -w net.ipv4.ip_forward=1
sudo ip link add br0 type bridge 2>/dev/null || true
sudo ip addr add 10.92.1.10/24 dev br0 2>/dev/null || true
sudo ip link set br0 up
for i in 1 2 3; do
  sudo ip netns add n$i 2>/dev/null || continue
  sudo ip link add v$i type veth peer name eth0 netns n$i
  sudo ip link set v$i master br0 up
  sudo ip netns exec n$i ip addr add 10.92.1.1$i/24 dev eth0
  sudo ip netns exec n$i ip link set eth0 up
  sudo ip netns exec n$i ip link set lo up
  sudo mkdir -p /vm/n$i; sudo chown azureuser /vm/n$i
done
mkdir -p ~/shim; cp ~/h/netns/ssh ~/shim/ssh; chmod +x ~/shim/ssh
ping -c1 -W1 10.92.1.11 >/dev/null && ping -c1 -W1 10.92.1.13 >/dev/null && echo NS-OK
