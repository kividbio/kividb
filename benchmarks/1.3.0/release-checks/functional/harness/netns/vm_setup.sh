#!/usr/bin/env bash
# vm_setup.sh: client + emulated server VMs on one host: the harness in ~/h, python client libraries as in the earlier
# runs (redis 5.2.1, hiredis 3.0.0), Redis 8.10.3 binaries (sentinel / comparison) from the official image, namespaces.
set -eu
export DEBIAN_FRONTEND=noninteractive
mkdir -p ~/h; cp -r ~/harness/replication/. ~/h/; cp -r --update=none ~/harness/cluster/. ~/h/; cp -r ~/harness/netns ~/h/netns
sed -i "s/10\.82\.1\./10.92.1./g" ~/h/lib.sh ~/h/p5_churn.sh
[ -d ~/venv.img ] || mv ~/venv ~/venv.img
python3 -m venv ~/venv && ~/venv/bin/pip install -q redis==5.2.1 hiredis==3.0.0
sudo mkdir -p /opt/redis && sudo chown azureuser /opt/redis /opt/kv /opt/kv122 2>/dev/null || true
if [ ! -x /opt/redis/redis-server ]; then
  sudo docker pull -q redis:8.10.3 >/dev/null
  cid=$(sudo docker create redis:8.10.3)
  sudo docker cp $cid:/usr/local/bin/redis-server /opt/redis/redis-server
  sudo docker cp $cid:/usr/local/bin/redis-cli /opt/redis/redis-cli
  sudo chown azureuser /opt/redis/*
fi
/opt/redis/redis-server --version
cp ~/h/node.sh ~/node.sh
cat > ~/h/hosts.env <<'EOT'
FO1=10.92.1.11
FO2=10.92.1.12
FO3=10.92.1.13
EOT
true
echo '* soft nofile 65535' | sudo tee -a /etc/security/limits.conf >/dev/null
sudo mkdir -p /data/s26379 /data/s26380 /data/s26381; sudo chown -R azureuser /data/s26379 /data/s26380 /data/s26381
bash ~/h/netns/setup_ns.sh
echo VM-SETUP-DONE
