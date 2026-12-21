#!/usr/bin/env bash
# swapbin.sh: source it. swap_bin <src> <dst>: stops every kividb server first (a running binary cannot be overwritten),
# installs the file with install(1) and checks it byte for byte; returns non-zero (and says why) when anything fails.
swap_bin() {
  local src=$1 dst=$2
  pkill -9 -x kividb 2>/dev/null
  for _ in $(seq 1 50); do pgrep -x kividb >/dev/null || break; sleep 0.2; done
  if pgrep -x kividb >/dev/null; then echo "swap_bin: kividb servers still running, binary not replaced" >&2; return 1; fi
  install -m 755 "$src" "$dst" || { echo "swap_bin: install $src -> $dst failed" >&2; return 1; }
  cmp -s "$src" "$dst" || { echo "swap_bin: $dst differs from $src after install" >&2; return 1; }
  echo "swap_bin: $dst is now $($dst --version 2>&1 | head -1)"
}
