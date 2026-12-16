#!/usr/bin/env bash
# drive.sh: on the server VM. Every build x io model: fsync counting, then persist.py (all checks).
# Data dirs on /data (the VM's premium SSD OS disk). env: BINDIR (default ~/bin), OUTROOT (default /data/out)
ulimit -n 65535
BINDIR=${BINDIR:-$HOME/bin}; OUTROOT=${OUTROOT:-/data/out}
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -q redis-tools bc > /dev/null 2>&1
mkdir -p $OUTROOT
for b in default full; do for io in uring tokio; do
  o=$OUTROOT/$b-$io; rm -rf $o; mkdir -p $o
  timeout 900 bash ~/harness/fsynccount.sh $BINDIR/kividb-$b $io $o/fsync.txt > $o/fsync-console.log 2>&1 < /dev/null
  pkill -9 -f "^$BINDIR/kividb" 2>/dev/null
  (cd /tmp && timeout 3000 ~/venv/bin/python -I ~/harness/persist.py $BINDIR/kividb-$b $io $o > $o/console.log 2>&1 < /dev/null)
  pkill -9 -f "^$BINDIR/kividb" 2>/dev/null
  echo "$b $io: $(tail -1 $o/console.log)"
done; done
for b in default full; do
  echo "== fieldttl_drift $b"; timeout 300 bash ~/harness/fieldttl_drift.sh $BINDIR/kividb-$b
  echo "== hdigest_repro $b"; timeout 300 bash ~/harness/hdigest_repro.sh $BINDIR/kividb-$b
done > $OUTROOT/drift-digest.txt 2>&1 < /dev/null
echo DRIVE-DONE
