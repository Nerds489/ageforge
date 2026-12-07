#!/bin/sh
d=<scratch>/study; k="$1"; i=0
while [ ! -f "$d/word-$k.txt" ]; do
  if [ -f "$d/END.txt" ]; then cat "$d/END.txt"; exit 0; fi
  i=$((i+1)); [ "$i" -gt 3000 ] && { echo "No word has come yet."; exit 1; }; sleep 1
done
cat "$d/word-$k.txt"
