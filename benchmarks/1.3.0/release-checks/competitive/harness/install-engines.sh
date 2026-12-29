#!/usr/bin/env bash
# On the server, as ubuntu: every engine of the session, at pinned versions,
# release artifacts only (nothing is compiled). Prints what was installed.
set -euo pipefail
KIVIDB_VERSION=1.3.0
DRAGONFLY_VERSION=v2.2.0
VALKEY_VERSION=9.2.2
GARNET_VERSION=v2.2.15
VALKEY_BUNDLE=valkey/valkey-bundle:9.2.2-trixie
mkdir -p ~/bin ~/bin-full ~/src && cd ~/src
base=https://github.com/kividbio/kividb/releases/download/v$KIVIDB_VERSION
curl -fsSL "$base/SHA256SUMS.txt" -o SHA256SUMS.txt
for v in "" "-full"; do
  f=kividb$v-linux-aarch64.tar.gz
  curl -fsSL "$base/$f" -o "$f"
  want=$(grep " \./$f\$\| $f\$" SHA256SUMS.txt | awk '{print $1}')
  got=$(sha256sum "$f" | awk '{print $1}')
  [ "$want" = "$got" ] || { echo "checksum mismatch $f: $want vs $got"; exit 1; }
  echo "$f sha256 $got (matches SHA256SUMS.txt)"
  rm -rf x && mkdir x && tar -xzf "$f" -C x
  install -m 0755 "$(find x -type f -name kividb | head -1)" ~/bin$v/kividb
done
curl -fsSL "https://github.com/dragonflydb/dragonfly/releases/download/$DRAGONFLY_VERSION/dragonfly-aarch64.tar.gz" -o df.tgz
tar -xzf df.tgz && install -m 0755 dragonfly-aarch64 ~/bin/dragonfly && rm -f dragonfly-aarch64
curl -fsSL "https://download.valkey.io/releases/valkey-$VALKEY_VERSION-jammy-arm64.tar.gz" -o valkey.tgz
tar -xzf valkey.tgz && install -m 0755 "valkey-$VALKEY_VERSION-jammy-arm64/bin/valkey-server" ~/bin/valkey-server
curl -fsSL https://dot.net/v1/dotnet-install.sh -o dotnet-install.sh
bash dotnet-install.sh --runtime dotnet --channel 10.0 --install-dir ~/dotnet > /dev/null
curl -fsSL "https://github.com/microsoft/garnet/releases/download/$GARNET_VERSION/linux-arm64-based.tar.xz" -o garnet.tar.xz
rm -rf g && mkdir g && tar -xJf garnet.tar.xz -C g
rm -rf ~/garnet && mv "$(dirname "$(find g -name GarnetServer -type f | head -1)")" ~/garnet
chmod +x ~/garnet/GarnetServer && echo "$GARNET_VERSION" > ~/garnet/VERSION
sudo docker pull -q "$VALKEY_BUNDLE"
echo "$VALKEY_BUNDLE" > ~/valkey-bundle-image
dpkg -L redis redis-server redis-tools 2>/dev/null | grep -E '\.so$' > ~/redis-modules.txt || true
echo "KiviDB:    $(~/bin/kividb --version | head -1) / $(~/bin-full/kividb --version | head -1)"
echo "Dragonfly: $(~/bin/dragonfly --version 2>&1 | head -1)"
echo "Valkey:    $(~/bin/valkey-server --version)"
echo "Redis:     $(redis-server --version)"
echo "Garnet:    $(cat ~/garnet/VERSION) on $(~/dotnet/dotnet --list-runtimes | head -1)"
echo "Bundle:    $(sudo docker image inspect "$VALKEY_BUNDLE" --format '{{.Id}}')"
echo "Redis modules:"; cat ~/redis-modules.txt
echo INSTALL-OK
