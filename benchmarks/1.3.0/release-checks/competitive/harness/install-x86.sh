#!/usr/bin/env bash
# x86_64 server: KiviDB 1.3.0 (release tarball), Redis 8.12.2 (packages.redis.io
# .debs, SHA-256 checked against the repository index), Garnet v2.2.15 (linux-x64).
set -euo pipefail
mkdir -p ~/bin ~/src && cd ~/src
base=https://github.com/kividbio/kividb/releases/download/v1.3.0
curl -fsSL "$base/SHA256SUMS.txt" -o S && curl -fsSL "$base/kividb-linux-x86_64.tar.gz" -o k.tgz
want=$(grep "kividb-linux-x86_64.tar.gz" S | awk '{print $1}'); got=$(sha256sum k.tgz | awk '{print $1}')
[ "$want" = "$got" ] && echo "kividb-linux-x86_64.tar.gz $got (matches SHA256SUMS.txt)"
mkdir -p x && tar -xzf k.tgz -C x && install -m 0755 "$(find x -type f -name kividb | head -1)" ~/bin/kividb
curl -s https://packages.redis.io/deb/dists/jammy/main/binary-amd64/Packages > P
python3 - << 'PY'
import hashlib, urllib.request
blocks = open("P").read().split("\n\n")
for name in ["redis-tools", "redis-server", "redis"]:
    for b in blocks:
        d = dict(l.split(": ", 1) for l in b.splitlines() if ": " in l and not l.startswith(" "))
        if d.get("Package") == name and d.get("Version") == "6:8.12.2-1rl1~jammy1":
            data = urllib.request.urlopen("https://packages.redis.io/deb/" + d["Filename"]).read()
            assert hashlib.sha256(data).hexdigest() == d["SHA256"], name
            open(d["Filename"].split("/")[-1], "wb").write(data)
            print(name, d["Filename"])
            break
PY
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq ./*.deb > /dev/null
sudo systemctl disable --now redis-server || true
curl -fsSL https://dot.net/v1/dotnet-install.sh -o di.sh && bash di.sh --runtime dotnet --channel 10.0 --install-dir ~/dotnet > /dev/null
curl -fsSL https://github.com/microsoft/garnet/releases/download/v2.2.15/linux-x64-based.tar.xz -o g.txz
rm -rf g && mkdir g && tar -xJf g.txz -C g && rm -rf ~/garnet && mv "$(dirname "$(find g -name GarnetServer -type f | head -1)")" ~/garnet
echo v2.2.15 > ~/garnet/VERSION
echo "KiviDB: $(~/bin/kividb --version | head -1)"; echo "Redis: $(redis-server --version)"; echo "Garnet: v2.2.15 $(ls ~/garnet | grep diskann)"
echo X86-OK
