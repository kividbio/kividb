#!/usr/bin/env bash
# Records the device and filesystem under a path. Read-only: it changes no setting and writes nothing.
# Without root it records what sysfs shows; with root it also reads the NVMe controller's identify data
# and its volatile write cache feature (nvme-cli), and the ext4 superblock.
#
#   device.sh PATH            # key=value lines, then the raw output they came from
set -u
P=${1:?usage: device.sh <path on the filesystem under test>}
kv() { printf '%s=%s\n' "$1" "$2"; }
val() { [ -r "$1" ] && tr -s ' \n' ' ' < "$1" | sed 's/ $//' || echo n/a; }

SRC=$(findmnt -no SOURCE -T "$P" 2>/dev/null)
MNT=$(findmnt -no TARGET -T "$P" 2>/dev/null)
FSTYPE=$(findmnt -no FSTYPE -T "$P" 2>/dev/null)
# The device as linux-bench/run.sh finds it, so this records the device whose counters the runs read.
DEV=$(lsblk -no PKNAME "${SRC%%\[*}" 2>/dev/null | head -1 || true)
[ -n "$DEV" ] || DEV=$(basename "${SRC%%\[*}")
[ -f "/sys/class/block/$DEV/stat" ] || DEV=""
B=/sys/class/block/${DEV:-none}

kv time "$(date -u +%FT%TZ)"
kv kernel "$(uname -r)"
kv path "$P"
kv source "$SRC"
kv mountpoint "$MNT"
kv fstype "$FSTYPE"
kv mount_options "$(findmnt -no OPTIONS -T "$P" 2>/dev/null)"
kv device "${DEV:-unknown}"
kv model "$(val "$B/device/model")"
kv firmware "$(val "$B/device/firmware_rev")"
# "write back": the kernel sends flushes and FUA writes to the device; "write through": it sends none,
# so an fdatasync reaches no device cache flush.
for f in write_cache fua rotational logical_block_size physical_block_size scheduler nr_requests max_hw_sectors_kb; do
  kv "queue_$f" "$(val "$B/queue/$f")"
done
# Counters since boot (Documentation/block/stat.rst). They cover the whole device, every process and
# every partition on it. Flushes and flush_ms need Linux 5.5 or later; "n/a" is not reported, not zero.
if read -r -a st < "$B/stat" 2>/dev/null; then
  kv stat_fields "${#st[@]}"
  kv stat_write_ios "${st[4]:-n/a}"
  kv stat_write_sectors "${st[6]:-n/a}"
  kv stat_flushes "${st[15]:-n/a}"
  kv stat_flush_ms "${st[16]:-n/a}"
fi

NVME_ID=""
NVME_VWC=""
case "$DEV" in
  nvme*)
    CTRL=/dev/${DEV%n[0-9]*}
    if ! command -v nvme >/dev/null; then
      kv nvme "nvme-cli not installed"
    elif NVME_ID=$(nvme id-ctrl "$CTRL" 2>&1); then
      kv nvme_mn "$(echo "$NVME_ID" | sed -n 's/^mn *: *//p' | sed 's/ *$//')"
      kv nvme_fr "$(echo "$NVME_ID" | sed -n 's/^fr *: *//p' | sed 's/ *$//')"
      # Bit 0: the controller has a volatile write cache.
      kv nvme_vwc "$(echo "$NVME_ID" | sed -n 's/^vwc *: *//p' | sed 's/ *$//')"
      if NVME_VWC=$(nvme get-feature "$CTRL" -f 0x06 2>&1); then
        kv nvme_vwc_feature "$(echo "$NVME_VWC" | sed -n 's/.*Current value: *//p' | head -1)"
      else
        kv nvme_vwc_feature "not readable: $(echo "$NVME_VWC" | head -1)"
      fi
    else
      kv nvme "id-ctrl not readable without root: $(echo "$NVME_ID" | head -1)"
      NVME_ID=""
    fi
    ;;
  *) kv nvme "not an NVMe namespace" ;;
esac

printf '\n## findmnt\n'
findmnt -T "$P" 2>&1
printf '\n## filesystem\n'
case "$FSTYPE" in
  xfs) xfs_info "$MNT" 2>&1 || echo "(xfs_info not available)" ;;
  ext4) dumpe2fs -h "$SRC" 2>/dev/null | grep -E '^(Filesystem features|Default mount options|Journal (features|size)|Block size|Inode size)' || echo "(dumpe2fs needs root)" ;;
esac
if [ -n "$NVME_ID" ]; then
  printf '\n## nvme id-ctrl\n'
  echo "$NVME_ID" | grep -E '^(vid|mn|fr|vwc|oncs|fuses|awun|awupf|nn) '
fi
if [ -n "$NVME_VWC" ]; then
  printf '\n## nvme get-feature 0x06 (volatile write cache)\n'
  echo "$NVME_VWC"
fi
exit 0
