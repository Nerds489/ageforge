#!/usr/bin/env python3
"""A player for one seat at Ageforge's table that chooses at random within the rules.

It is the shortest complete program the protocol allows (tools/agents/PROTOCOL.md): it reads one JSON object a
line from standard input, answers each `turn` with an `orders` line on standard output, and writes anything else it
has to say to standard error, which the game keeps in the world's agents/<seat>.log. Copy it to start your own.

Its prompt can carry two words it understands: `bold` (it goes to war when it can) and `meek` (it never does).
"""

import json
import random
import sys


def say(msg):
    sys.stdout.write(json.dumps(msg) + "\n")
    sys.stdout.flush()


def log(text):
    sys.stderr.write(text + "\n")
    sys.stderr.flush()


def orders_for(you, temper, rng):
    """A turn's orders for the person in `you` (the game's hand_view)."""
    out = []
    options = you.get("options", {})
    hero = you.get("hero_view")
    if hero and options.get("deed"):
        # mostly the guild's best advice, now and then a whim
        advice = [d for d, _ in hero.get("guild_advice", [])]
        deed = advice[0] if advice and rng.random() < 0.7 else rng.choice(options["deed"])
        out.append({"do": "deed", "deed": deed})
    elif options.get("road") and rng.random() < 0.05:
        out.append({"do": "road"})
    ruler = you.get("ruler_view")
    if ruler:
        q = rng.choice(options.get("policy", []) or ["relief"])
        out.append({"do": "policy", "question": q, "lean": round(rng.uniform(-1, 1), 2)})
        wars = ruler.get("wars", [])
        for w in wars:
            if w.get("would_take_peace") and (temper == "meek" or rng.random() < 0.3):
                out.append({"do": "peace", "with": w["with"]})
        targets = [n for n in ruler.get("neighbours", []) if n.get("cause_for_war")]
        chance = {"bold": 0.5, "meek": 0.0}.get(temper, 0.08)
        if targets and not wars and rng.random() < chance:
            out.append({"do": "war", "on": rng.choice(targets)["id"]})
    if options.get("ambition") and rng.random() < 0.02:
        out.append({"do": "ambition", "ambition": rng.choice(options["ambition"])[0]})
    if rng.random() < 0.1:
        out.append({"do": "journal", "text": rng.choice(["Another year.", "The roads are long.", "I keep my own counsel.", "Fortune turns."])})
    return out


def main():
    rng = random.Random()
    temper = ""
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            msg = json.loads(line)
        except ValueError:
            log("not JSON: " + line[:200])
            continue
        kind = msg.get("type")
        if kind == "hello":
            prompt = (msg.get("prompt") or "").lower()
            temper = "bold" if "bold" in prompt else "meek" if "meek" in prompt else ""
            rng.seed(msg.get("seat", ""))
            log("seated as {} playing {}".format(msg.get("seat"), msg.get("person", {}).get("name")))
        elif kind == "turn":
            you = msg["you"]
            orders = orders_for(you, temper, rng)
            say({"type": "orders", "turn": msg.get("turn"), "orders": orders,
                 "say": "Year {}: {} order{}.".format(msg.get("year"), len(orders), "" if len(orders) == 1 else "s")})
        elif kind == "results":
            for r in msg.get("results", []):
                if not r.get("ok"):
                    log("refused: {}".format(r.get("error")))
        elif kind == "death":
            log("{} died ({}); next: {}".format(msg.get("name"), msg.get("cause"), msg.get("next")))
        elif kind == "bye":
            break


if __name__ == "__main__":
    main()
