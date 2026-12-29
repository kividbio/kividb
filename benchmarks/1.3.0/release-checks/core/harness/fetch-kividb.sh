#!/usr/bin/env bash
# Put a published KiviDB arm64 release binary (default variant) on the server
# as ~/bin/kividb-<name>, checking its SHA-256.
#
#   fetch-kividb.sh <release tag> <name>          download the GitHub release asset
#   fetch-kividb.sh --file <tarball> <sha256> <name>   a tarball already on the server
#
# The release's SHA256SUMS.txt is the reference for a download. Writes
# ~/bin/kividb-<name>.source with where the binary came from.
set -euo pipefail
REPO=https://github.com/kividbio/kividb
mkdir -p ~/bin ~/src && cd ~/src
if [ "${1:-}" = --file ]; then
  tgz=$2; want=$3; name=$4; from="file $(basename "$tgz")"
  echo "$want  $tgz" | sha256sum -c -
else
  tag=${1:?release tag}; name=${2:?name}; tgz=k-$name.tgz
  curl -fsSL "$REPO/releases/download/$tag/kividb-linux-aarch64.tar.gz" -o "$tgz"
  curl -fsSL "$REPO/releases/download/$tag/SHA256SUMS.txt" -o "sums-$name.txt"
  want=$(awk '$2 ~ /kividb-linux-aarch64.tar.gz$/ {print $1}' "sums-$name.txt")
  echo "$want  $tgz" | sha256sum -c -
  from="release asset $tag"
fi
rm -rf "k-$name" && mkdir "k-$name" && tar -xzf "$tgz" -C "k-$name"
install -m 0755 "$(find "k-$name" -type f -name kividb | head -1)" ~/bin/kividb-"$name"
echo "from=$from sha256=$want" > ~/bin/kividb-"$name".source
cat ~/bin/kividb-"$name".source
~/bin/kividb-"$name" --version
