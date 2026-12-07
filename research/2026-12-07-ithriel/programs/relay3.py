#!/usr/bin/env python3
"""Hands an immersive seat's turns to the one living them, numbered 1, 2, 3 in the order they come: word-K.txt is
the game's own dispatch; decision-K.json is the answer, in the person's own terms (as tools/agents/claude_agent.py
asks for them), translated here into orders."""
import json, os, sys, time
d = sys.argv[1]; os.makedirs(d, exist_ok=True)
Q = ["relief", "tax relief", "thrift", "forced loans", "war", "peace"]
def put(name, text):
    tmp = os.path.join(d, name + ".tmp"); open(tmp, "w").write(text); os.rename(tmp, os.path.join(d, name))
def orders(x):
    out = []
    if x.get("work"): out.append({"do": "deed", "deed": None if x["work"] == "guild" else x["work"]})
    if x.get("take_up_the_road"): out.append({"do": "road"})
    if x.get("heart"): out.append({"do": "ambition", "ambition": x["heart"]})
    for q in Q:
        v = (x.get("will_on_rule") or {}).get(q.replace(" ", "_"))
        if v is not None: out.append({"do": "policy", "question": q, "lean": max(-1.0, min(1.0, float(v)))})
    if x.get("declare_war_on"): out.append({"do": "war", "on": x["declare_war_on"]})
    if x.get("offer_peace_to"): out.append({"do": "peace", "with": x["offer_peace_to"]})
    if x.get("journal"): out.append({"do": "journal", "text": x["journal"]})
    return out
# a restarted relay carries the numbering on, so the one living it is never told the same word twice
import glob, re
k = max([int(re.search(r"word-(\d+)\.txt$", f).group(1)) for f in glob.glob(os.path.join(d, "word-*.txt"))] or [0])
# a word already sent and not yet answered is answered by the next decision written for it
carry = k if k and not os.path.exists(os.path.join(d, "decision-%d.json" % k + ".used")) and os.path.exists(os.path.join(d, "word-%d.txt" % k)) and not os.path.exists(os.path.join(d, "decision-%d.json" % k)) else 0
for line in sys.stdin:
    try: msg = json.loads(line)
    except ValueError: continue
    t = msg.get("type")
    if t == "turn":
        if carry: carry = 0
        else:
            k += 1
            put("raw-%d.json" % k, json.dumps(msg, indent=1)); put("word-%d.txt" % k, msg.get("dispatch", ""))
        path = os.path.join(d, "decision-%d.json" % k)
        while not os.path.exists(path): time.sleep(1)
        time.sleep(0.2)
        try: x = json.load(open(path))
        except ValueError: x = {}
        wait = 0  # asked every year: each year of the life is lived
        sys.stdout.write(json.dumps({"type": "orders", "turn": msg["turn"], "orders": orders(x), "say": str(x.get("words") or "")[:600],
                                     "private": str(x.get("private_journal") or ""), "sleep": wait}) + "\n"); sys.stdout.flush()
    elif t == "death":
        put("death.json", json.dumps(msg, indent=1)); put("END.txt", "Your life is over.\n")
    elif t == "bye":
        put("END.txt", "No more word comes.\n"); break
