#!/usr/bin/env bash
# Records the machine and the storage under a path. Read-only; every tool is optional.
P=${1:?usage: env.sh <path on the filesystem under test>}
section() { printf '\n## %s\n' "$1"; }
run() { echo "\$ $*"; "$@" 2>&1 || echo "(failed or not available)"; }

section time; run date -u
section system
run uname -a
run cat /etc/os-release
run cat /proc/cmdline
run nproc
run lscpu
run free -g
run cat /proc/loadavg
for g in /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor; do [ -f "$g" ] && run cat "$g"; done
run systemd-detect-virt

section "filesystem under $P"
run findmnt -T "$P"
run df -hT "$P"
SRC=$(findmnt -no SOURCE -T "$P" 2>/dev/null)
echo "source: $SRC"

section "block devices"
run lsblk -o NAME,MODEL,SIZE,ROTA,TYPE,FSTYPE,MOUNTPOINT,LOG-SEC,PHY-SEC,MIN-IO,OPT-IO,DISC-GRAN,SCHED
DEV=$(lsblk -no PKNAME "$SRC" 2>/dev/null | head -1)
[ -n "$DEV" ] || DEV=$(basename "$SRC")
echo "device: $DEV"
for f in scheduler nr_requests write_cache logical_block_size physical_block_size max_hw_sectors_kb rotational fua dax; do
  [ -f "/sys/block/$DEV/queue/$f" ] && echo "queue/$f: $(cat "/sys/block/$DEV/queue/$f")"
done
[ -f "/sys/block/$DEV/device/model" ] && echo "model: $(cat "/sys/block/$DEV/device/model")"
[ -f "/sys/block/$DEV/device/firmware_rev" ] && echo "firmware: $(cat "/sys/block/$DEV/device/firmware_rev")"

section nvme
if command -v nvme >/dev/null; then
  run nvme list
  CTRL=/dev/${DEV%n[0-9]*}
  case "$DEV" in nvme*) run nvme id-ctrl "$CTRL" -H | grep -E '^(mn|fr|vwc|awun|awupf|nn|oncs)|Volatile' ;; esac
  case "$DEV" in nvme*) run nvme id-ns "/dev/$DEV" | grep -E '^(nsze|lbaf|flbas|nawun|nawupf)' ;; esac
else
  echo "nvme-cli not installed (optional): apt install nvme-cli / dnf install nvme-cli"
fi

section "direct I/O alignment"
if command -v xfs_io >/dev/null; then
  T=$(mktemp -p "$P" .ab-statx.XXXXXX 2>/dev/null) && { run xfs_io -c 'statx -r -m 0x2000' "$T"; rm -f "$T"; }
else
  echo "xfs_io not installed (optional): STATX_DIOALIGN not recorded"
fi

section toolchain
run rustc --version
run cargo --version
