#!/usr/bin/env bash
# cl3_drive.sh: the cluster rows on both builds, alternating. Per (build, cycle): swap the binary into /opt/kv/kividb, check
# INFO server kividb_version of every node against the label (abort on a mismatch), redis-cli --cluster create + prefill
# (p1_create.sh), kill -9 of a master under load (p3 f1), manual CLUSTER FAILOVER (p3 f2), three reshards of 1200 slots (p2a).
# Cycle 1 runs 1.3.0 then 1.2.2, cycle 2 runs 1.2.2 then 1.3.0, cycles 3 and 4 repeat that order (CYCLES="1 2 3 4"). Results of each pass: ~/res-<label>-c<cycle>/
export PATH=$HOME/shim:$PATH
ulimit -n 65535
cd ~
. ~/swapbin.sh
C1=10.92.1.11; C2=10.92.1.12; C3=10.92.1.13
check_versions() { # expected
  local v hp
  for hp in $C1:7001 $C2:7001 $C3:7001 $C1:7002 $C2:7002 $C3:7002; do
    v=$(redis-cli -h ${hp%:*} -p ${hp#*:} INFO server | tr -d '\r' | awk -F: '$1=="kividb_version"{print $2}')
    echo "$hp $v"
    [ "$v" = "$1" ] || { echo "VERSION MISMATCH at $hp: got '$v' want '$1'"; return 1; }
  done
}
order_for() { case $1 in 1) echo "130 122";; 2) echo "122 130";; 3) echo "130 122";; 4) echo "122 130";; esac; }
for cyc in ${CYCLES:-1 2}; do
  for v in $(order_for $cyc); do
    if [ $v = 130 ]; then src=/opt/kv130/kividb; want=1.3.0-rc5; else src=/opt/kv122/kividb; want=1.2.2; fi
    d=res-$v-c$cyc
    [ -e ~/$d ] && continue
    swap_bin $src /opt/kv/kividb || exit 1
    /opt/kv/kividb --version | head -1 > ~/version-$v-c$cyc.txt
    sha256sum /opt/kv/kividb >> ~/version-$v-c$cyc.txt
    [ -e ~/res ] && mv ~/res ~/res-old-$(date +%s%N); mkdir -p ~/res
    bash h/p1_create.sh > ~/p1-$v-c$cyc.log 2>&1
    check_versions $want > ~/versions-$v-c$cyc.txt 2>&1 || { echo "ABORT $v c$cyc: $(tail -n 1 ~/versions-$v-c$cyc.txt)" >> ~/cl3-failed.txt; exit 3; }
    TAG=-$v-c$cyc ONLY=f1 bash h/p3_failover.sh > ~/p3f1-$v-c$cyc.log 2>&1
    TAG=-$v-c$cyc ONLY=f2 bash h/p3_failover.sh > ~/p3f2-$v-c$cyc.log 2>&1
    TAG=-$v-c$cyc bash h/p2a_reshard.sh > ~/p2a-$v-c$cyc.log 2>&1
    check_versions $want > ~/versions-after-$v-c$cyc.txt 2>&1 || echo "version changed after run $v c$cyc" >> ~/cl3-failed.txt
    mv ~/res ~/$d
    pkill -9 -x kividb; sleep 3
  done
done
echo done > ~/CL3-DONE
