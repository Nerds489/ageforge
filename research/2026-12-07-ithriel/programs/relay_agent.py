#!/usr/bin/env python3
"""A seat's program that hands each turn to an agent outside the game: it writes turn-N.json into a folder and waits
for answer-N.json there. hello.json, results and deaths are written for the agent to read."""
import json, os, sys, time
d = sys.argv[1]
os.makedirs(d, exist_ok=True)
def put(name, msg):
    tmp = os.path.join(d, name + ".tmp"); open(tmp, "w").write(json.dumps(msg, indent=1)); os.rename(tmp, os.path.join(d, name))
for line in sys.stdin:
    try: msg = json.loads(line)
    except ValueError: continue
    k = msg.get("type")
    if k == "hello": put("hello.json", msg)
    elif k == "turn":
        n = msg["turn"]; put("turn-%d.json" % n, msg)
        path = os.path.join(d, "answer-%d.json" % n)
        while not os.path.exists(path): time.sleep(1)
        time.sleep(0.2)
        try: ans = json.load(open(path))
        except ValueError: ans = {"orders": [], "say": "unreadable answer"}
        ans.update({"type": "orders", "turn": n})
        sys.stdout.write(json.dumps(ans) + "\n"); sys.stdout.flush()
    elif k in ("results", "death"): put("%s-%d.json" % (k, int(time.time()*1000)), msg)
    elif k == "bye": put("bye.json", msg); break
