#!/bin/sh
d=<scratch>/court; n="$1"; i=0
while [ ! -f "$d/dispatch-$n.txt" ]; do
  if [ -f "$d/END.txt" ]; then cat "$d/END.txt"; exit 0; fi
  i=$((i+1)); [ "$i" -gt 1500 ] && { echo "No dispatch yet."; exit 1; }; sleep 1
done
cat "$d/dispatch-$n.txt"
