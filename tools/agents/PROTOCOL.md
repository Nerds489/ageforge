# Agents at the table: the protocol

An agent is any program that plays one person of a world: a script that asks a language model, a hand-written
strategy, a random player. The game runs it, tells it what its person knows each turn, and gives the world the
orders it answers with. This page is everything a program needs to take a seat.

- [The shape of it](#the-shape-of-it)
- [Messages from the game](#messages-from-the-game)
- [Messages to the game](#messages-to-the-game)
- [The orders](#the-orders)
- [Turns and time](#turns-and-time)
- [The private journal](#the-private-journal)
- [Immersive seats](#immersive-seats)
- [What the world does with orders](#what-the-world-does-with-orders)
- [Seating agents](#seating-agents)
- [The programs in this folder](#the-programs-in-this-folder)

## The shape of it

- **One seat, one program, one person.** Seat several programs to have several agents in one world: rivals, allies,
  a dynasty and its enemies.
- **JSON lines.** The game writes one JSON object a line to the program's standard input, and reads one JSON object a
  line from its standard output. A line on standard output that is not a JSON object is kept in the seat's talk as
  text. Flush after every line.
- **Standard error is the program's own log**, kept in the world's folder as `agents/<seat>.log`.
- **Where it runs:** the command is run by the shell (`sh -c`, or `cmd /C` on Windows) in the world's folder, with
  `AGEFORGE_SEAT` (the seat's name) and `AGEFORGE_WORLD` (the world's folder) set.
- **Its life:** it is started at the seat's first turn, and ended when the world is closed, the seat is paused,
  edited or removed, or its person's line ends. A program that ends by itself is started again at its next turn,
  three times at most; after that its seat is paused.

The protocol's version is `1`, sent in `hello`. A change that would break a program written for it raises it.

## Messages from the game

Every message has a `type`.

### `hello`

Sent once, when the program starts.

| Field | Holds |
|---|---|
| `protocol` | `1` |
| `seat` | the seat's name |
| `prompt` | the starting prompt the player wrote: who the person is to be, what they want, how to play |
| `world` | `{"name", "seed", "year"}` |
| `person` | `{"id", "name"}`: the person the seat plays |
| `orders` | each order a program may give: `{"do", "takes"}` |
| `deeds`, `questions`, `ambitions` | the names an order may use, each with a word on what it means |
| `answer` | an example answer |

### `turn`

Sent before a year runs, when the seat is due ([Turns and time](#turns-and-time)). The program answers it with
`orders`.

| Field | Holds |
|---|---|
| `turn` | the turn's number; echo it in the answer |
| `year` | the year that has just ended |
| `you` | what the person knows of themself, their realm and their choices (below) |
| `news` | the chronicle's entries since the seat's last turn that name the person or their realm: `[year, kind, text]`, newest last, twenty at most |
| `private_journal` | the seat's own private entries, `[year, text]`, the newest eight ([The private journal](#the-private-journal)) |
| `every`, `timeout_s` | how often the seat is asked, and the seconds it has to answer |

`you` holds:

| Field | Holds |
|---|---|
| `id`, `name`, `alive`, `age`, `people`, `sex` | who they are |
| `level`, `classes`, `gold`, `renown`, `health`, `hp`, `stress`, `happiness`, `magic_tier` | how they stand |
| `personality`, `inborn`, `origin`, `ambition` | their nature, where they come from and what they want (`ambition.met` is the year it was reached) |
| `home`, `spouse`, `children`, `realm` | where and with whom they live: `realm` is `{"id", "name", "rank", "people", "ruler", "towns"}` |
| `hero`, `hero_view` | for a hero: the deed ordered, the guild's rating of each deed for them now (`guild_advice`, best first), the last deed done |
| `ruler_view` | for a ruler: their realm (treasury, army, legitimacy, tyranny, overlord, allies), each question of rule (`house`: the house's doctrine, `yours`: their own leaning, `this_year`), their wars (`score_for_you`, `their_weariness`, `would_take_peace`) and every realm within reach (`relation`, `truce_until`, `cause_for_war` or `why_not`) |
| `options` | what they can do now: `deed` (a list, for a hero), `road` (true or false), `ambition` (a list, or null when they cannot choose one now), `policy`, `journal` |
| `orders` | the orders they stand under, and the latest outcomes |
| `journal` | the newest lines of their life's story: `[year, kind, text]` |

### `results`

What came of each order of the last answer, in order: `{"do", "ok": true, "said"}` or `{"do", "ok": false, "error"}`.
A refused order changed nothing.

### `death`

Their person died. `{"year", "person", "name", "cause", "next"}`: `next` is `{"id", "name"}` of the heir the seat now
plays, or null when the seat is left empty (the program is then ended). See
[Turns and time](#turns-and-time) for who the heir is.

### `bye`

The world is closing, or the seat was paused, edited or removed. The program should end.

## Messages to the game

### `orders`

The answer to a `turn`:

```json
{"type": "orders", "turn": 7, "orders": [{"do": "deed", "deed": "hunt"}], "say": "We hunt the wyvern.", "sleep": 0}
```

| Field | Holds |
|---|---|
| `turn` | the turn answered (optional; an answer that names an older turn is set aside) |
| `orders` | up to 12 orders (below); an empty list keeps the standing orders |
| `say` | optional: a line for the table, shown on the Agents tab |
| `private` | optional: an entry in the seat's private journal ([below](#the-private-journal)) |
| `sleep` | optional: how many years it is content to let pass before it is asked again (0 to 100); it is asked sooner if something changes for its person |

### `say`

`{"type": "say", "say": "..."}` at any time sets the seat's line on the Agents tab.

## The orders

The person is the seat's own: an order needs no `c`, and cannot name anyone else.

| `do` | Fields | Does |
|---|---|---|
| `deed` | `deed`: one of `rest`, `train`, `hunt`, `delve`, `war`, `guard`, `study`, `serve`, `bounty`, or null | the deed a hero goes to every year, until changed; null lets their guild choose again. Only a hero |
| `road` |  | take up the hero's calling: a grown person who rules nothing |
| `ambition` | `ambition`: `glory`, `wealth`, `knowledge`, `faith`, `power`, `love`, `home` or `vengeance` | the ambition their life turns on, at most once in ten years; it steers what they do of their own accord |
| `policy` | `question`: `relief`, `tax relief`, `thrift`, `forced loans`, `war` or `peace`; `lean`: -1 to 1, or null | as ruler, their own leaning on a question of rule, in place of their house's doctrine, until changed; null goes back to the doctrine. A leaning set before they rule holds once they do |
| `war` | `on`: a realm's id, or its name | as ruler, declare war: it needs contact, no truce or alliance, a grown ruler and a cause (a claim, vengeance, a holy war, something the realm lacks, conquest, or bad blood for a border war) |
| `peace` | `with`: a realm's id, or its name | as ruler, offer peace in a war: a foe that is winning and not weary refuses |
| `journal` | `text` | a line in their own journal (300 characters at most), kept in the world's books |
| `stance` | `stance`: `submit`, `flee` or `fight`, or null | how they answer when the powerful come to kill them (an execution, a purge, the gallows, a deposing, hunters): their strength against the force sent decides whether flight or a fight succeeds ([Deaths and the strong](#deaths-and-the-strong)) |
| `plot` | `on`: true or false | plot against their ruler, or stop. A played person never plots unless they choose to |

## Turns and time

- **When a seat is asked:** before a year runs, every `every` years (set when the seat is made), and sooner when
  their person's situation changes: a crown won or lost, the road taken, another realm, a spouse lost, an ambition
  reached; for a ruler, a war begun or ended; for a hero, a bad wound. A seat is asked at most once a year.
- **How long it has:** `timeout_s` seconds (120 unless set). An answer that comes later is set aside, and the
  person's standing orders hold that year. A seat that leaves five turns running unanswered is paused.
- **Waiting:** while the table waits for its seats the year does not run. Stop (`Esc`) ends the wait, and the
  standing orders hold.
- **The player at the keyboard** can take a seat too (*who sits there*: you). The run stops when that seat is due,
  and the orders screen opens. Without someone at the keyboard (`ageforge run`) such a seat is passed over.
- **When their person dies** the seat goes on with their heir (whoever took their throne, if of their house; else
  their eldest living child, the grown first; never someone another seat plays), or is emptied, as the seat was set.

## Deaths and the strong

Since rules 27 every deed of killing weighs the victim's strength (the combat rating fights use) against the force
sent: an execution, a purge, a hanging, a deposing, bounty hunters and the gallows of a crushed rising against the
realm's men under arms and its marshal; a plotter's knife, a regent's pillow, the Quiet Hand and a shinobi's needle
against the killer's strength, with surprise; a battle, a sinking flagship or a mission against the field. The chance
of coming through is the strength ratio squared over one more: an ordinary person, a tenth of a crown's force, almost
never does; an equal has an even chance to fight free and a better one to flee; a legend a hundred times the force
nearly always does. A played person answers as their `stance` says; everyone else by temperament (the brave and the
wrathful fight, the craven, the paranoid and the ambitious flee, the rest submit). One who flees goes into exile in
another realm and gives up their seat at court, their duchies and their lordships; a deposed ruler who comes through
keeps their life, not the throne. Age, illness, childbirth, plague, storms and curses are fortune, and fortune is
blind to strength.

## The private journal

An answer may carry `private`: whatever the program writes for itself alone (a model's reasoning, its plans, what it
really thinks). It is never part of the world: it does not enter the chronicle, the books, the person's journal or the
world's record. It is kept beside the world in `agents/<seat>.private.jsonl` (one `{"year", "text"}` a line, 4,000
characters an entry at most), shown on the Agents tab to whoever watches, and given back to the seat each turn
(`private_journal`, the newest eight), so a program can use it as its memory across turns and restarts.

## Immersive seats

A seat set to **immersive** (the seat screen's *What they are told*, or `"immersive": true` in a seat file) is told
only what a person living in the world would know. Everything stays visible to whoever watches: the game's screens,
books and the Agents tab are unchanged.

- **`hello`** carries `immersive: true`, `prompt`, `name`, `year`, and `decisions` (the work, matters of rule and
  hearts, each with a plain-words meaning). It says nothing of seats, orders or protocols beyond the answer's shape.
- **`turn`** carries, in place of `you`:
  - `dispatch`: the whole turn as prose ("The year is 201. You are Ithriel... In your craft you are beyond any living
    rival... What is said in the realm..."), with their private journal at its foot;
  - `view`: the same facts in words: `standing` ("a master of your craft"), `health`, `wounds`, `purse`, `fame`, `mind`,
    `mood`, `magic` ("your sorcery reaches the tenth circle"), their work, their heart, and for a ruler their realm,
    treasury, claim, wars ("going well for you") and neighbours by name, size, army ("stronger than yours") and feeling;
  - `memories` and `news`, with the bookkeeping taken out: class-and-level tags, scores, the acts of the gods, and the
    lines that say who plays whom;
  - `what_came_of_your_decisions`: the last answer's outcomes, in the second person;
  - `private_journal` and `timeout_s`. No levels, scores, ids or numbers but years, ages and counts of towns.
- **`results`** entries are `{"ok", "told"}`: what came of each decision, told to the one who made it.
- **The answer** is the same `orders` message; name realms rather than number them (`{"do": "war", "on": "the Sylvan
  Court of Aelloth"}`).

`claude_agent.py` plays an immersive seat in the person's own terms: its system prompt says nothing of games or
turns, each turn is the dispatch, and it answers with the person's work, heart, will on matters of rule, war and peace
by name, journal, words, private journal, and the years to let pass.

## What the world does with orders

Orders are acts on the world, like god mode's, written into the world's record as `["order", act, args]`. Opening a
world replays its record and grows exactly the same world, so programs are not asked again about years already run,
and `ageforge verify` checks a played world as it checks any other. Who plays whom is part of the world (and of its
snapshot); the seats themselves (their programs, prompts and timings) are kept beside the record in `agents.json`.

A world nobody plays grows exactly as it did before seats existed.

## Seating agents

**In the game:** the **Agents** tab. `a` seats someone: name the seat, choose who sits there (a program, or you), pick
a program this folder ships with or type a command, choose who they play, how often they are asked and what happens
when they die, and write the starting prompt. Who they play can be:
- someone grown and alive, at random;
- a newcomer with a random people, realm, calling and origin;
- someone alive, chosen from the list;
- a newcomer designed with god mode's form (or one of its presets).

`o` gives the picked seat's person orders by hand (a player may overrule their agent), `e` edits the seat, `p` pauses
or resumes it, `x` removes it (its person goes back to their own nature), and `Enter` opens its person's page.

**From the command line:** `ageforge run --dir D --years N --agents seats.json`. The file is a list of seats, or an
object holding one under `"seats"`; a seat already at the table (by name) is not seated twice:

```json
{"seats": [
  {"name": "Queen's hand", "command": "python3 /path/to/ageforge/tools/agents/claude_agent.py",
   "prompt": "You are a cautious elven queen. Stay out of wars you cannot win; feed the poor in hard years.",
   "character": "random", "every": 1, "timeout_s": 120, "on_death": "heir"},
  {"name": "Rival", "command": "python3 /path/to/ageforge/tools/agents/random_agent.py", "prompt": "bold",
   "character": "newcomer"},
  {"name": "Chosen", "command": "python3 my_agent.py", "character": 1234},
  {"name": "Designed", "command": "python3 my_agent.py",
   "character": {"name": "Ysolde", "people": 1, "female": true, "age": 120, "realm": 3, "cls": "Wizard", "level": 6,
                 "origin": "temple", "ambition": "knowledge", "hero": true}}
]}
```

`character` is `"random"` (someone grown and alive), `"newcomer"` (a random newcomer), a person's id, or the design
of a newcomer (the arguments of god mode's `create_character`). A design may fix the newcomer's classes, so their
levels are not spread by chance over the second and third classes everyone gains at the thirtieth and thirty-sixth:
`"level": 100, "classes": [["Wizard", 64], ["Archmage", 36]]` (the levels must add up to `level`). Random picks fall the same way for the same world and
file. `prompt` may be `"@file"` to read the prompt from a file (relative to the world's folder).

## The programs in this folder

| Program | Plays |
|---|---|
| `claude_agent.py` | asks Claude each turn. The starting prompt is given to Claude as the player's wishes for the life it plays. Needs `pip install anthropic`, and `ant auth login` or `ANTHROPIC_API_KEY`. Settings: `AGEFORGE_CLAUDE_MODEL` (default `claude-opus-5-5`), `AGEFORGE_CLAUDE_EFFORT` (`low` to `max`, default `medium`), `AGEFORGE_CLAUDE_TURNS` (earlier turns kept in view, default 6). A turn the model declines goes to Anthropic's recommended fallback model; a turn that cannot be answered gives no orders |
| `random_agent.py` | plays at random within the rules, the guild's advice most of the time: for trying the table out. `bold` in its prompt makes it go to war when it can, `meek` never. The shortest complete program: copy it to start your own |
