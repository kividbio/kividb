#!/usr/bin/env bash
# cl3_setup.sh: one D16s_v5: the cluster harness in ~/h, three network namespaces (n1-n3) as the three server VMs, binaries:
# ~/rc3/kividb-default (1.3.0, from the Actions artifact) and the v1.2.2 release tarball in ~/rc122 (SHA256SUMS checked).
set -eu
mkdir -p ~/h; cp -r ~/harness/replication/. ~/h/; cp -r --update=none ~/harness/cluster/. ~/h/; cp -r ~/harness/netns ~/h/netns
cp ~/harness/run/swapbin.sh ~/swapbin.sh
sed -i "s/10\.82\.1\./10.92.1./g" ~/h/lib.sh ~/h/p5_churn.sh
[ -d ~/venv.img ] || mv ~/venv ~/venv.img
python3 -m venv ~/venv && ~/venv/bin/pip install -q redis==5.2.1 hiredis==3.0.0
sudo mkdir -p /opt/kv /opt/kv122 /opt/kv130; sudo chown azureuser /opt/kv /opt/kv122 /opt/kv130
cd ~/rc122; sha256sum -c --ignore-missing SHA256SUMS.txt | tee ~/sha-1.2.2.txt
mkdir -p ~/x122 && tar xzf kividb-linux-x86_64.tar.gz -C ~/x122
install -m 755 ~/x122/kividb/kividb /opt/kv122/kividb
install -m 755 ~/rc3/kividb-default /opt/kv130/kividb
sha256sum /opt/kv122/kividb /opt/kv130/kividb | tee ~/sha-binaries.txt
cp ~/h/node.sh ~/node.sh
echo '* soft nofile 65535' | sudo tee -a /etc/security/limits.conf >/dev/null
bash ~/h/netns/setup_ns.sh
echo VM-SETUP-DONE
