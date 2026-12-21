#!/usr/bin/env bash
# envsnap.sh <before|after> <label>: CPU governor, frequency and throttling info on the server
echo "== $1 $2 $(date -u +%FT%TZ)"
echo "nproc: $(nproc)"
echo "taskset of kividb: $(taskset -cp $(pgrep -x kividb | head -1) 2>&1)"
echo "-- governors (cpu0-63):"
cat /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor 2>/dev/null | sort | uniq -c
echo "-- scaling_cur_freq kHz, cpus 0-31 (min/max/mean):"
cat /sys/devices/system/cpu/cpu{0..31}/cpufreq/scaling_cur_freq 2>/dev/null | awk 'NR==1{mn=$1;mx=$1} {if($1<mn)mn=$1; if($1>mx)mx=$1; s+=$1} END{if(NR)print NR" cpus min="mn" max="mx" mean="s/NR; else print "no cpufreq sysfs"}'
echo "-- cpuinfo_max_freq cpu0: $(cat /sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq 2>&1)"
echo "-- thermal zones:"
cat /sys/class/thermal/thermal_zone*/temp 2>/dev/null | head -4 || true
echo "-- /proc/pressure/cpu:"
cat /proc/pressure/cpu 2>/dev/null
echo "-- loadavg: $(cat /proc/loadavg)"
echo "-- lscpu:"
lscpu | grep -i -E "mhz|model name|max|min"
echo "-- throttle counters:"
grep -r . /sys/devices/system/cpu/cpu0/thermal_throttle 2>/dev/null | head -4
echo "-- INFO stats total_commands_processed: $(redis-cli -p 6379 info stats 2>/dev/null | grep -a total_commands_processed | tr -d '\r')"
