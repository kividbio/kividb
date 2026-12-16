#!/usr/bin/env bash
# waitdone.sh <ip> <marker-file>
until ssh -o ConnectTimeout=15 -o BatchMode=yes azureuser@$1 "test -e $2" 2>/dev/null; do sleep 120; done
echo "$1 $2 present"
