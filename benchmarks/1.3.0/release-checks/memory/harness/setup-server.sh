#!/bin/bash
# Engine VM. Formats and mounts the local NVMe disk for data files and prepares the two KiviDB builds, both
# binaries that .github/workflows/release.yml built (default variant, x86_64), neither rebuilt here:
#   kividb-1.2.2  kividb-linux-x86_64.tar.gz from the v1.2.2 GitHub release, checked against its SHA256SUMS.txt
#   kividb-1.3.0  kividb-linux-x86_64.tar.gz of the 1.3.0 build, copied to this VM and checked against the
#                 SHA-256 given on the command line
# Each binary is wrapped in the same minimal image (ubuntu:24.04 + the binary, ENTRYPOINT kividb, run as root)
# so that eng.sh and warefeats' compose files start both the same way.
#   setup-server.sh /var/tmp/kividb-linux-x86_64.tar.gz <its sha256>
# Writes /var/tmp/<name>-image (the tag eng.sh runs), -version, -sha256 (binary), -tarball-sha256, -kividb.
# Nothing is deleted: directories are created fresh and named by the build.
set -euxo pipefail
NEW_TGZ=$1; NEW_SHA=$2
# the v5 engine VM's local disk is the Azure temp disk, already formatted and mounted at /mnt (ext4); /mnt/nvme is a
# directory on it. On a VM with a bare NVMe disk the disk is formatted and mounted at /mnt/nvme instead.
if ! mountpoint -q /mnt/nvme && ! mountpoint -q /mnt; then
  DEV=$(lsblk -dpno NAME,TYPE | awk '$2=="disk"{print $1}' | while read -r d; do
    [ "$(lsblk -no NAME "$d" | wc -l)" = 1 ] && ! findmnt -S "$d" >/dev/null && echo "$d"; done | sed -n 1p)
  mkfs.ext4 -F -q -E nodiscard "$DEV"
  mkdir -p /mnt/nvme && mount -o noatime "$DEV" /mnt/nvme
fi
mkdir -p /mnt/nvme && chmod 777 /mnt/nvme
mkdir -p /mnt/nvme/data && chmod 777 /mnt/nvme/data
df -h /mnt/nvme

# 1.2.2: the release tarball, checked against the release's SHA256SUMS.txt
mkdir -p /var/tmp/rel122 && cd /var/tmp/rel122
U=https://github.com/kividbio/kividb/releases/download/v1.2.2
curl -fsSLO "$U/kividb-linux-x86_64.tar.gz"
curl -fsSLO "$U/SHA256SUMS.txt"
grep -E ' \*?(./)?kividb-linux-x86_64.tar.gz$' SHA256SUMS.txt | sed 's/^\([0-9a-f]*\) .*/\1  kividb-linux-x86_64.tar.gz/' | sha256sum -c - | tee /var/tmp/kividb-1.2.2-tarball-check
tar xzf kividb-linux-x86_64.tar.gz
cp "$(find . -type f -name kividb -perm -u+x | head -1)" /var/tmp/kividb-1.2.2-kividb
sha256sum kividb-linux-x86_64.tar.gz | awk '{print $1}' > /var/tmp/kividb-1.2.2-tarball-sha256

# 1.3.0: the tarball given, checked against the SHA-256 given
mkdir -p /var/tmp/rel130 && cd /var/tmp/rel130
cp "$NEW_TGZ" kividb-linux-x86_64.tar.gz
echo "$NEW_SHA  kividb-linux-x86_64.tar.gz" | sha256sum -c - | tee /var/tmp/kividb-1.3.0-tarball-check
tar xzf kividb-linux-x86_64.tar.gz
cp "$(find . -type f -name kividb -perm -u+x | head -1)" /var/tmp/kividb-1.3.0-kividb
sha256sum kividb-linux-x86_64.tar.gz | awk '{print $1}' > /var/tmp/kividb-1.3.0-tarball-sha256

for NAME in kividb-1.2.2 kividb-1.3.0; do
  D=/var/tmp/img-$NAME; mkdir -p "$D"
  cp "/var/tmp/$NAME-kividb" "$D/kividb"
  printf 'FROM ubuntu:24.04\nCOPY kividb /usr/local/bin/kividb\nENTRYPOINT ["kividb"]\nCMD ["--protected-mode", "no"]\n' > "$D/Dockerfile"
  docker build -q -t "kividb/kividb:bin-$NAME" "$D"
  echo "kividb/kividb:bin-$NAME" > "/var/tmp/$NAME-image"
  docker run --name "ver-$NAME-$(date +%s)" "kividb/kividb:bin-$NAME" --version > "/var/tmp/$NAME-version" 2>&1 || true
  sha256sum "/var/tmp/$NAME-kividb" | awk '{print $1}' > "/var/tmp/$NAME-sha256"
done
docker images --digests > /var/tmp/engine-images.txt
uname -a > /var/tmp/kernel.txt; lscpu > /var/tmp/lscpu.txt; free -g > /var/tmp/free.txt
touch /var/tmp/engine-ready
