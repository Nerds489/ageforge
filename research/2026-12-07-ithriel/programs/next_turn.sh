#!/bin/sh
# Waits (up to 25 minutes) for the next turn the game hands the seat, then prints it. Usage: next_turn.sh N
d=<scratch>/relay; n="$1"; i=0
while [ ! -f "$d/turn-$n.json" ]; do
  if [ -f "$d/bye.json" ]; then echo "THE GAME HAS ENDED (bye). Stop."; exit 0; fi
  i=$((i+1)); [ "$i" -gt 1500 ] && { echo "no turn $n after 25 minutes"; exit 1; }; sleep 1
done
for f in "$d"/results-*.json "$d"/death-*.json; do [ -f "$f" ] && [ ! -f "$f.seen" ] && { echo "== $(basename "$f")"; cat "$f"; touch "$f.seen"; }; done
echo "== turn-$n.json"; cat "$d/turn-$n.json"
