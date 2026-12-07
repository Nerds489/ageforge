#!/usr/bin/env python3
"""Hands each turn to the one living it as a dispatch in plain words (dispatch-N.txt), and takes back their decree
(decree-N.json), translated into orders. The raw turns are kept beside them (turn-N.json) for those watching."""
import json, os, sys, time
d = sys.argv[1]; os.makedirs(d, exist_ok=True)
WORK = {"rest": "rest and mend", "train": "train", "hunt": "hunt the nearest beast or monster", "delve": "delve into the nearest ruin",
        "war": "fight in your realm's wars", "guard": "guard your town", "study": "study", "serve": "serve the crown at court", "bounty": "hunt bounties"}
QS = {"relief": "relief of the poor (against: a hard hand with them)", "tax relief": "lifting taxes in hard years (against: holding them firm)",
      "thrift": "keeping coin in reserve (against: open-handed spending)", "forced loans": "seizing merchants' gold in a debt crisis (against: sparing them)",
      "war": "readiness to start wars", "peace": "readiness to end wars early"}
pending = []
def put(name, text):
    tmp = os.path.join(d, name + ".tmp"); open(tmp, "w").write(text); os.rename(tmp, os.path.join(d, name))
def dispatch(msg):
    y = msg["you"]; L = []
    L.append("YEAR %s." % msg["year"])
    L.append("You are %s, %s years old, of the %s. Level %s (%s). Health %s of 10; wounds: %s of 100 vigour left. Gold %s. Renown %s. Stress %s." % (
        y.get("name"), y.get("age"), y.get("people"), y.get("level"), ", ".join(y.get("classes", [])), y.get("health"), y.get("hp"), y.get("gold"), y.get("renown"), y.get("stress")))
    L.append("Your magic reaches the %s circle." % ["no", "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth"][max(0, min(10, y.get("magic_tier", 0)))])
    r = y.get("realm") or {}
    L.append("You live in %s, in %s (a %s of the %s), ruled by %s, %s towns." % (y.get("home"), r.get("name"), r.get("rank"), r.get("people"), r.get("ruler"), r.get("towns")))
    if y.get("spouse"): L.append("You are wed to %s." % y["spouse"])
    if y.get("children"): L.append("Living children: %s." % y["children"])
    amb = (y.get("ambition") or {}).get("now")
    L.append("What your heart is set on: %s%s." % (amb or "nothing yet", " (achieved)" if (y.get("ambition") or {}).get("met") else ""))
    o = y.get("orders") or {}
    if y.get("hero"):
        h = y.get("hero_view") or {}
        L.append("You walk the hero's road. Your chosen work each year: %s." % (WORK.get(o.get("deed"), "whatever the guild asks of you")))
        adv = ", ".join("%s (%s)" % (WORK.get(a[0], a[0]), a[1]) for a in (h.get("guild_advice") or [])[:4])
        if adv: L.append("The guild of heroes would send you to: %s." % adv)
    rv = y.get("ruler_view")
    if rv:
        L.append("YOU RULE %s (%s, %s government): %s towns, treasury %s, army strength %s, legitimacy %s, tyranny %s." % (
            rv["name"], rv["rank"], rv["government"], rv["towns"], rv["treasury"], rv["army_power"], rv["legitimacy"], rv["tyranny"]))
        for q, p in rv["policy"].items():
            L.append("  On %s: your house's tradition %s, your own will %s." % (QS.get(q, q), p.get("house"), p.get("yours")))
        for w in rv.get("wars", []):
            L.append("  At war with %s (realm %s) since %s; the war stands %s for you; they %s accept peace." % (w["name"], w["with"], w["since"], w["score_for_you"], "would" if w["would_take_peace"] else "would not"))
        for n in rv.get("neighbours", [])[:25]:
            L.append("  Neighbour %s (realm %s, %s, %s towns, army %s, relations %s)%s." % (n["name"], n["id"], n["people"], n["towns"], n["army_power"], n["relation"],
                     ": you have cause for war (%s)" % n["cause_for_war"] if n.get("cause_for_war") else ""))
    L.append("")
    L.append("WHAT HAS HAPPENED TO YOU OF LATE:")
    for j in reversed(y.get("journal", [])): L.append("  %s: %s" % (j[0], j[2]))
    if msg.get("news"):
        L.append("WHAT IS SAID IN THE REALM:")
        for n in msg["news"]: L.append("  %s: %s" % (n[0], n[2]))
    if pending:
        L.append("WHAT CAME OF YOUR LAST DECREE:")
        L.extend("  " + p for p in pending); pending.clear()
    L.append("")
    opts = y.get("options") or {}
    L.append("WHAT YOU MAY DECIDE NOW:")
    if opts.get("deed"): L.append('  "work": your work each year, one of: %s; or "guild" to go where the guild sends you.' % "; ".join('"%s" (%s)' % (k, v) for k, v in WORK.items()))
    if opts.get("road"): L.append('  "take_up_the_road": true, to take up the hero\'s road.')
    if opts.get("ambition"): L.append('  "heart": what your heart is set on, one of: %s (once in ten years).' % ", ".join('"%s"' % a[0] for a in opts["ambition"]))
    if rv:
        L.append('  "leanings": your will on each matter of rule, from -1 (strongly against) to 1 (strongly for), or null to follow your house\'s tradition; keys: %s.' % ", ".join('"%s"' % q for q in QS))
        L.append('  "war_on": a realm number, to declare war (you need a cause); "peace_with": a realm number, to offer peace.')
    else:
        L.append('  "leanings": your will on matters of rule should you ever rule (same keys as a ruler: %s), from -1 to 1.' % ", ".join('"%s"' % q for q in QS))
    L.append('  "journal": a line in your own journal.')
    L.append('  "words": what you say aloud, if anything.')
    L.append('  "wait_years": how many years may pass before you are next consulted (0 for next year; you are consulted sooner if something great befalls you).')
    return "\n".join(L) + "\n"
def orders(dec):
    out = []
    w = dec.get("work")
    if w: out.append({"do": "deed", "deed": None if w == "guild" else w})
    if dec.get("take_up_the_road"): out.append({"do": "road"})
    if dec.get("heart"): out.append({"do": "ambition", "ambition": dec["heart"]})
    for q, v in (dec.get("leanings") or {}).items(): out.append({"do": "policy", "question": q, "lean": v})
    if dec.get("war_on") is not None: out.append({"do": "war", "on": dec["war_on"]})
    if dec.get("peace_with") is not None: out.append({"do": "peace", "with": dec["peace_with"]})
    if dec.get("journal"): out.append({"do": "journal", "text": dec["journal"]})
    return out
for line in sys.stdin:
    try: msg = json.loads(line)
    except ValueError: continue
    k = msg.get("type")
    if k == "turn":
        n = msg["turn"]
        put("turn-%d.json" % n, json.dumps(msg, indent=1))
        put("dispatch-%d.txt" % n, dispatch(msg))
        path = os.path.join(d, "decree-%d.json" % n)
        while not os.path.exists(path): time.sleep(1)
        time.sleep(0.2)
        try: dec = json.load(open(path))
        except ValueError: dec = {}
        sys.stdout.write(json.dumps({"type": "orders", "turn": n, "orders": orders(dec), "say": str(dec.get("words") or "")[:600],
                                     "sleep": int(dec.get("wait_years") or 0)}) + "\n"); sys.stdout.flush()
    elif k == "results":
        for r in msg.get("results", []):
            if r.get("ok") and r.get("said"): pending.append(r["said"])
            elif not r.get("ok"): pending.append("It could not be done: %s" % r.get("error"))
        put("results-%d.json" % msg.get("turn", 0), json.dumps(msg, indent=1))
    elif k == "death":
        put("death.json", json.dumps(msg, indent=1)); put("END.txt", "Your life is over: %s.\n" % msg.get("cause"))
    elif k == "bye":
        put("END.txt", "The chronicle closes.\n"); break
