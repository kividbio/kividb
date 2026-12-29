#!/usr/bin/env bash
# install.sh: on a VM: 1.3.0 binaries from ~/rel/*.tar.gz (the four published linux-x86_64 variants: default, lua, tls, full),
# 1.2.2 release binaries (default and full, SHA256SUMS checked) -> ~/bin, ~/bin122, /opt/kv, /opt/kv122, /opt/kv130
set -eu
sudo mkdir -p /opt/kv /opt/kv122 /opt/kv130; sudo chown azureuser /opt/kv /opt/kv122 /opt/kv130
mkdir -p ~/bin ~/bin122 ~/dl122 ~/x130 ~/x122
cd ~/dl122
for f in kividb-linux-x86_64.tar.gz kividb-full-linux-x86_64.tar.gz SHA256SUMS.txt; do [ -f $f ] || curl -fsSLO https://github.com/kividbio/kividb/releases/download/v1.2.2/$f; done
sha256sum -c --ignore-missing SHA256SUMS.txt | tee ~/sha-1.2.2.txt
for v in default lua tls full; do
  case $v in default) t=kividb-linux-x86_64.tar.gz;; *) t=kividb-$v-linux-x86_64.tar.gz;; esac
  mkdir -p ~/x130/$v
  tar xzf ~/rel/$t -C ~/x130/$v
  install -m 755 $(find ~/x130/$v -type f -name kividb | head -1) ~/bin/kividb-$v
  case $v in default|full) mkdir -p ~/x122/$v; tar xzf ~/dl122/$t -C ~/x122/$v; install -m 755 $(find ~/x122/$v -type f -name kividb | head -1) ~/bin122/kividb-$v;; esac
done
install -m 755 ~/bin/kividb-default /opt/kv/kividb; install -m 755 ~/bin/kividb-default /opt/kv130/kividb; install -m 755 ~/bin122/kividb-default /opt/kv122/kividb
sha256sum ~/rel/*.tar.gz ~/bin/* ~/bin122/* | tee ~/sha-binaries.txt
for b in ~/bin/kividb-* ~/bin122/kividb-*; do echo "$b: $($b --version 2>&1|head -1)"; done
