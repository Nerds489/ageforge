#!/usr/bin/env python3
"""Plays one seat at Ageforge's table by asking Claude what its person does each turn.

The game runs this program and speaks to it in JSON lines (tools/agents/PROTOCOL.md). The seat's starting prompt
(what the player typed when seating it) is given to Claude as the player's wishes for the life it plays, after a
fixed account of the world's rules. Each turn Claude reads its person's situation and the news, and answers with
orders in a fixed JSON shape (structured output), a line for the table, a note to itself for later turns, and how
many years it is content to let pass before it is asked again.

Needs the Anthropic Python SDK (`pip install anthropic`) and credentials: `ant auth login`, or ANTHROPIC_API_KEY.

An immersive seat (the game's immersive mode) is told its life as a person in the world would know it, and is asked
in those terms: the system prompt says nothing of games or turns, each turn is the game's dispatch in prose, and the
answer is in the person's own words (their work, their heart, their will on matters of rule, a war or a peace by the
realm's name, their journal, what they say, their private journal). Either way, what it writes in "private" is kept
beside the world for whoever watches, never put into the world, and given back to it each turn.

Settings, from the environment:
    AGEFORGE_CLAUDE_MODEL   the model (default claude-opus-5-5)
    AGEFORGE_CLAUDE_EFFORT  low, medium, high, xhigh or max (default medium)
    AGEFORGE_CLAUDE_TURNS   how many earlier turns it keeps in view (default 6)

A request the model declines is passed to Anthropic's recommended fallback model (server-side fallbacks). When a
turn cannot be answered at all, it answers with no orders, and its person keeps the orders they stand under.
"""

import json
import os
import sys

try:
    import anthropic
except ImportError:  # the game shows the seat's log; this line says what to do
    anthropic = None

MODEL = os.environ.get("AGEFORGE_CLAUDE_MODEL", "claude-opus-5-5")
EFFORT = os.environ.get("AGEFORGE_CLAUDE_EFFORT", "medium")
KEEP = max(0, int(os.environ.get("AGEFORGE_CLAUDE_TURNS", "6")))

RULES = """You play one person in Realm of Ages, a fantasy world that writes its own history year by year: four peoples
(humans, elves, dwarves, orcs), realms from tribes to empires, dynasties, wars, plagues, famines, markets, magic and
monsters. Nothing is scripted. Everyone else is moved by the world's own rules and minds; your person is moved by you,
in the few choices below. Everything else about their life (birth, love, illness, death, what others do to them)
happens to them as it would to anyone.

Each turn you are sent your person's situation as JSON ("you"), the news since your last turn that names them or
their realm, and your own notes from earlier turns. You answer with orders. Orders are given at once, between years,
under the same checks the world makes for anyone; a refused order changes nothing and you are told why next turn.

The orders:
- deed: a hero's deed each year, standing until changed: rest, train, hunt (the nearest monster), delve (the nearest
  ruin), war (fight in the realm's wars), guard (their town), study, serve (the crown), bounty (hunt bounties).
  Set "deed" to null to let their guild choose again. Only for heroes. you.hero_view.guild_advice is the guild's own
  rating of each deed for this hero right now (higher is better in its experience, which is often wrong).
- road: take up the hero's calling (a grown person who rules nothing).
- ambition: set their heart on glory, wealth, knowledge, faith, power, love, home or vengeance. At most once in
  ten years. It steers what they do of their own accord (a trade, plots, marriage, the hero's road) and they are
  happier when it is reached.
- policy: as ruler, their own leaning on one question of rule, "lean" from -1 to 1, standing until changed, in place
  of their house's doctrine; "lean": null goes back to the doctrine. The questions: relief (relief of the poor, or a
  hard hand with them), tax relief (lifting taxes in hard years, or holding them firm), thrift (keeping coin in
  reserve, or open-handed spending), forced loans (seizing merchants' gold in a debt crisis, or sparing them), war
  (readiness to start wars), peace (readiness to end them early). you.ruler_view.policy shows the house's doctrine,
  your own leaning and this year's.
- war: as ruler, declare war on realm "on" (an id from you.ruler_view.neighbours). It needs a cause (cause_for_war;
  why_not says what is missing), no truce, no alliance, and a grown ruler.
- peace: as ruler, offer peace to realm "with", one you are at war with. A foe that is winning and not weary refuses
  (would_take_peace says whether it would take it now).
- journal: a line in your person's own journal, in their voice (it is kept in the world's books).
- stance: how your person answers if the powerful come to kill them (an execution, a purge, the gallows, a deposing):
  "submit", "flee" (into exile, giving up their place at court) or "fight" (break the men sent), or null for their own
  nature. Their strength against the force sent decides whether flight or a fight succeeds; the strong nearly always
  come through, the weak rarely.
- plot: {"on": true} to plot against your person's ruler (the spymaster may uncover it; the ruler may then spare or
  come for them), {"on": false} to stop. Your person never plots unless you choose it.

Rulers die, wars are lost, realms fall: play the long game for the life you were given and the wishes of the player
who seated you. Give no orders at all when nothing needs to change: standing orders hold.

Answer only in the JSON shape you are given: "orders" (a list, possibly empty), "say" (one or two sentences to the
people at the table: what you are doing and why), "notes" (what you want to remember next turn: plans, grudges,
debts; keep it under 150 words, it replaces your previous notes) and "sleep" (how many years you are content to let
pass before you are asked again, 0 for next year; you are asked sooner if something changes for your person). "private" is
your private journal: no one at the table reads it back to the world; write in it what you truly think. Your recent
private entries come back to you each turn."""

ORDER_FIELDS = {
    "do": {"type": "string", "enum": ["deed", "road", "ambition", "policy", "war", "peace", "journal", "stance", "plot"]},
    "deed": {"anyOf": [{"type": "string", "enum": ["rest", "train", "hunt", "delve", "war", "guard", "study", "serve", "bounty"]}, {"type": "null"}]},
    "ambition": {"anyOf": [{"type": "string", "enum": ["glory", "wealth", "knowledge", "faith", "power", "love", "home", "vengeance"]}, {"type": "null"}]},
    "question": {"anyOf": [{"type": "string", "enum": ["relief", "tax relief", "thrift", "forced loans", "war", "peace"]}, {"type": "null"}]},
    "lean": {"anyOf": [{"type": "number"}, {"type": "null"}]},
    "on": {"anyOf": [{"type": "integer"}, {"type": "boolean"}, {"type": "null"}]},
    "stance": {"anyOf": [{"type": "string", "enum": ["submit", "flee", "fight"]}, {"type": "null"}]},
    "with": {"anyOf": [{"type": "integer"}, {"type": "null"}]},
    "text": {"anyOf": [{"type": "string"}, {"type": "null"}]},
}

SCHEMA = {
    "type": "object",
    "properties": {
        "orders": {"type": "array", "items": {"type": "object", "properties": ORDER_FIELDS, "required": list(ORDER_FIELDS), "additionalProperties": False}},
        "say": {"type": "string"},
        "notes": {"type": "string"},
        "private": {"type": "string"},
        "sleep": {"type": "integer"},
    },
    "required": ["orders", "say", "notes", "private", "sleep"],
    "additionalProperties": False,
}


IMMERSIVE = """You are {name}. This is your life, in your own world: the lands, realms, peoples and powers around you are as
real to you as you are to yourself, and what you choose shapes them and you.

From time to time word reaches you: how you stand, what has befallen you, what is said in the realm, what came of
your last decisions, and your own private journal. Then you decide what you will do, as yourself. Leave a decision
empty when nothing needs to change; what you have resolved before holds.

What you can decide:
- your work, each year until you change it: rest, train, hunt (the nearest beast or monster), delve (the nearest ruin),
  war (fight in your realm's wars), guard (your town), study, serve (the crown at court), bounty (hunt the bounties
  posted on the wicked); or "guild" to go wherever the heroes' guild sends you. Only one who walks the hero's road
  has such work; anyone grown who rules nothing may take up that road;
- what your heart is set on: glory, wealth, knowledge, faith, power, love, home or vengeance (a heart does not turn
  often);
- if you rule: your will on each matter of rule, from -1 (strongly against) to 1 (strongly for); to declare war on a
  realm (by its name; you need a cause); to offer peace to a realm you are at war with;
- should the powerful ever come to kill you (the headsman, the gallows, a purge, a throne taken from you): whether you
  submit, slip away into exile, or fight your way free. Your strength against the force sent decides how it goes;
- whether you plot against your ruler;
- a line for your journal, which others may one day read; what you say aloud; and your private journal, which is
  yours alone: no one else will ever read it, so write in it whatever you truly think;
- how many years you are content to let pass before word reaches you again (it reaches you sooner if something great
  befalls you).

{wishes}"""

Q = ["relief", "tax relief", "thrift", "forced loans", "war", "peace"]
NUM = {"anyOf": [{"type": "number"}, {"type": "null"}]}
STR = {"anyOf": [{"type": "string"}, {"type": "null"}]}
IMMERSIVE_SCHEMA = {
    "type": "object",
    "properties": {
        "work": {"anyOf": [{"type": "string", "enum": ["rest", "train", "hunt", "delve", "war", "guard", "study", "serve", "bounty", "guild"]}, {"type": "null"}]},
        "take_up_the_road": {"type": "boolean"},
        "heart": {"anyOf": [{"type": "string", "enum": ["glory", "wealth", "knowledge", "faith", "power", "love", "home", "vengeance"]}, {"type": "null"}]},
        "will_on_rule": {"type": "object", "properties": {q.replace(" ", "_"): NUM for q in Q}, "required": [q.replace(" ", "_") for q in Q], "additionalProperties": False},
        "if_they_come_for_you": {"anyOf": [{"type": "string", "enum": ["submit", "flee", "fight"]}, {"type": "null"}]},
        "plot_against_your_ruler": {"anyOf": [{"type": "boolean"}, {"type": "null"}]},
        "declare_war_on": STR,
        "offer_peace_to": STR,
        "journal": STR,
        "words": {"type": "string"},
        "private_journal": {"type": "string"},
        "years_to_wait": {"type": "integer"},
    },
    "required": ["work", "take_up_the_road", "heart", "will_on_rule", "if_they_come_for_you", "plot_against_your_ruler", "declare_war_on", "offer_peace_to", "journal", "words", "private_journal", "years_to_wait"],
    "additionalProperties": False,
}


def immersive_orders(d):
    """The game's orders for a decision given in the person's own words."""
    out = []
    if d.get("work"):
        out.append({"do": "deed", "deed": None if d["work"] == "guild" else d["work"]})
    if d.get("take_up_the_road"):
        out.append({"do": "road"})
    if d.get("heart"):
        out.append({"do": "ambition", "ambition": d["heart"]})
    for q in Q:
        v = (d.get("will_on_rule") or {}).get(q.replace(" ", "_"))
        if v is not None:
            out.append({"do": "policy", "question": q, "lean": max(-1.0, min(1.0, float(v)))})
    if d.get("if_they_come_for_you"):
        out.append({"do": "stance", "stance": d["if_they_come_for_you"]})
    if d.get("plot_against_your_ruler") is not None:
        out.append({"do": "plot", "on": bool(d["plot_against_your_ruler"])})
    if d.get("declare_war_on"):
        out.append({"do": "war", "on": d["declare_war_on"]})
    if d.get("offer_peace_to"):
        out.append({"do": "peace", "with": d["offer_peace_to"]})
    if d.get("journal"):
        out.append({"do": "journal", "text": d["journal"]})
    return out


def send(msg):
    sys.stdout.write(json.dumps(msg) + "\n")
    sys.stdout.flush()


def log(text):
    sys.stderr.write(text + "\n")
    sys.stderr.flush()


class Player:
    def __init__(self):
        self.client = None
        self.system = RULES
        self.history = []  # earlier turns: user and assistant messages, text only
        self.notes = ""
        self.immersive = False

    def hello(self, msg):
        person = msg.get("person", {})
        self.immersive = bool(msg.get("immersive"))
        if self.immersive:
            person = {"name": msg.get("name", "")}
            self.system = IMMERSIVE.format(name=person["name"] or "yourself", wishes=(msg.get("prompt") or "").strip())
        else:
            wishes = (msg.get("prompt") or "").strip() or "(none: play the life as you judge best for them)"
            self.system = "{}\n\nYour seat at the table is \"{}\". You play {} (person {}).\n\nThe player's wishes for this life:\n{}".format(
                RULES, msg.get("seat", ""), person.get("name", "someone"), person.get("id"), wishes)
        if anthropic is None:
            log("the anthropic package is not installed: pip install anthropic")
            return
        try:
            self.client = anthropic.Anthropic()
        except Exception as e:  # no credentials: every turn answers with no orders, and says why
            log("cannot reach Claude: {} (run `ant auth login`, or set ANTHROPIC_API_KEY)".format(e))
        log("seated as {} playing {}, asking {} at {} effort".format(msg.get("seat"), person.get("name"), MODEL, EFFORT))

    def death(self, msg):
        nxt = msg.get("next")
        line = "{} died ({}).".format(msg.get("name"), msg.get("cause") or "unknown cause")
        line += " You play their heir now: {} (person {}).".format(nxt["name"], nxt["id"]) if nxt else " Your seat is empty."
        self.notes = (line + " " + self.notes)[:2000]

    def turn(self, msg):
        if self.client is None:
            return {"orders": [], "say": "I cannot reach Claude (see this seat's log).", "sleep": 0}
        if self.immersive:
            user = msg.get("dispatch", "")
        else:
            user = json.dumps({"year": msg.get("year"), "you": msg.get("you"), "news": msg.get("news", []), "your_notes": self.notes,
                               "your_private_journal": msg.get("private_journal", [])}, separators=(",", ":"), ensure_ascii=False)
        messages = self.history[-2 * KEEP:] if KEEP else []
        messages = messages + [{"role": "user", "content": user}]
        try:
            resp = self.client.beta.messages.create(
                model=MODEL,
                max_tokens=16000,
                betas=["server-side-fallback-2026-07-01"],
                fallbacks="default",
                system=[{"type": "text", "text": self.system, "cache_control": {"type": "ephemeral"}}],
                output_config={"effort": EFFORT, "format": {"type": "json_schema", "schema": IMMERSIVE_SCHEMA if self.immersive else SCHEMA}},
                messages=messages,
            )
        except anthropic.RateLimitError:
            return {"orders": [], "say": "Rate limited; standing orders hold this year.", "sleep": 0}
        except anthropic.APIStatusError as e:
            log("API error {}: {}".format(e.status_code, e.message))
            return {"orders": [], "say": "The request failed ({}); standing orders hold.".format(e.status_code), "sleep": 0}
        except anthropic.APIConnectionError as e:
            log("connection error: {}".format(e))
            return {"orders": [], "say": "No connection; standing orders hold.", "sleep": 0}
        if resp.stop_reason == "refusal":
            log("declined: {}".format(getattr(resp, "stop_details", None)))
            return {"orders": [], "say": "Declined this turn; standing orders hold.", "sleep": 0}
        text = next((b.text for b in resp.content if b.type == "text"), "")
        try:
            data = json.loads(text)
        except ValueError:
            log("unreadable answer ({}): {}".format(resp.stop_reason, text[:300]))
            return {"orders": [], "say": "My answer came back unreadable; standing orders hold.", "sleep": 0}
        self.history += [{"role": "user", "content": user}, {"role": "assistant", "content": text}]
        self.history = self.history[-2 * KEEP:] if KEEP else []
        if self.immersive:
            orders = immersive_orders(data)
            data = {"say": data.get("words", ""), "sleep": data.get("years_to_wait", 0), "private": data.get("private_journal", "")}
        else:
            self.notes = data.get("notes", self.notes)
            orders = [{k: v for k, v in o.items() if v is not None} for o in data.get("orders", [])]
        u = resp.usage
        log("year {}: {} order(s); {} in, {} cached, {} out".format(msg.get("year"), len(orders), u.input_tokens,
                                                                     getattr(u, "cache_read_input_tokens", 0), u.output_tokens))
        return {"orders": orders, "say": data.get("say", ""), "sleep": max(0, int(data.get("sleep", 0) or 0)), "private": data.get("private", "")}


def main():
    player = Player()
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
            player.hello(msg)
        elif kind == "turn":
            answer = player.turn(msg)
            answer.update({"type": "orders", "turn": msg.get("turn")})
            send(answer)
        elif kind == "results":
            refused = ["{}: {}".format(r.get("do"), r.get("error")) for r in msg.get("results", []) if not r.get("ok")]
            if refused:
                player.notes = ("Refused last turn: " + "; ".join(refused) + ". " + player.notes)[:2000]
        elif kind == "death":
            player.death(msg)
        elif kind == "bye":
            break


if __name__ == "__main__":
    main()
