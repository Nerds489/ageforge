# Ageforge

**A world that forges its own history.**

Ageforge runs *Realm of Ages*, a fantasy world that writes itself. Four peoples begin as scattered tribes. Over the
centuries they become chiefdoms, kingdoms and empires, with dynasties, wars, plagues, famines, markets, magic,
monsters and legends, and none of it is scripted. You set a world going, run it a year or a thousand at a time,
read everything that happened, and reach in as a god whenever you like. You can also play someone in it, or seat
agent programs (a language model, a strategy of your own) to play its people against each other.

```sh
bin/realm-tui
```

That is the whole install. The first run builds the game, which needs a Rust toolchain from
[rustup.rs](https://rustup.rs), then opens it in your terminal.

- [Quick start](#quick-start)
- [What lives in a world](#what-lives-in-a-world)
- [Playing](#playing)
- [Agents at the table](#agents-at-the-table)
- [Worlds on disk](#worlds-on-disk)
- [Running without the interface](#running-without-the-interface)
- [Measured against history](#measured-against-history)
- [For developers](#for-developers)
- [Licence](#licence)

---

## Quick start

1. Run `bin/realm-tui`. Any terminal of at least 72 x 20 will do; a bigger one shows more.
2. Choose **Start new world**, give it a name, and keep the default seed and size or pick your own.
3. Press `3` to run a hundred years, or `Space` to let time run until something worth stopping for happens.
4. Read: the **Chronicle** tab for what happened, **Realms** for who holds what, **People** for anyone in particular.
   Press `Enter` on any name to open its page.
5. Press `g` for god mode when you want to change the world's course.

Close the game whenever you like. The world is saved, and opening it again brings back exactly the same world.

---

## What lives in a world

**People and dynasties.** Thousands of named characters are born, grow up, marry (and, widowed, marry again), love,
grieve, scheme and die. Royal houses carry lineages, claims, heirs, regencies, cadet branches and inherited legacies.
Genetic traits and rare power bloodlines run in families. Personality drives every decision, and stress, happiness and
health are tied together.

**Lives with a reason.** Every child is born with an origin drawn from the world around them: a famine year, a
plague, a war, a ruling house, a hero parent, a temple, a workbench, a harbour, the poorest street. Coming of age,
they form an ambition from it (glory, wealth, knowledge, faith, power, love, a quiet home, or vengeance on whoever
orphaned them), and the ambition steers what they do.

**Politics.** Titles run from county to empire. There are factions, succession wars, breakaway realms, vassals who
want a seat on the council, and opinion built from traits, memories and hooks. Courts have positions and amenities,
rulers have legitimacy and tyranny, and realms have governments, laws, casus belli and tributaries. Culture moves
through eras and innovations from tribal times to the late middle ages, and great decisions forge empires.

**War.** Armies march on the map. There are sieges, field battles, levies, garrisons and regiments, fleets and naval
battles, colonies across the sea, and pirates with careers of their own. A realm can field only as many soldiers as
its people can spare.

**An economy that works the way economies do.**
- **Work:** every town has jobs in farming, mining, crafts, trade, the clergy, service and the arcane. Skill comes
  from a people's gifts, their learning and the masters who live there.
- **Wealth:** lower, middle and upper classes own land, houses, stock and coin. Poverty is measured against what
  bread and a roof cost.
- **Coin:** coin is gold, from mines and trade surpluses. A crown that overspends borrows, raises taxes, seizes the
  merchants' gold or defaults.
- **Trade:** it grows from the roads between neighbours to coastal shipping to a world market.
- **Markets:** every town is a market for twenty-seven goods, from grain, salt and timber to silk, mana crystals
  and dragonbone. Each has a price in every town. A town short of a good sends for it along roads and sea lanes
  to the cheapest seller it has heard of, as far as eight links away, and wars, sieges, blockades, pirates and
  tolls stand in the way. Trade pays what it moved: a town gains from what it sold and bought, its market is as
  busy as the goods that pass through it, merchants live on the dealers' share of those goods, ports on the
  carriage their ships earn, and crowns on the tolls at their gates. What is bought is used: grain bought eases a
  famine, iron, horses, mana crystals and timber bought arm a realm that has none of its own, and comforts and building
  materials lift the towns they reach.
- **Rule:** rulers manage all of it through stewards, buildings, court officers and poor relief, and a realm that is
  badly run pays for it.

**Climate and famine.** Every region has its own warmth and rain, from latitude, height, the sea and the mountains'
rain shadow.
- Warm and cold ages drift over centuries.
- Eruptions take summers away, and wet and dry years come in runs.
- Locusts and blight follow, and soils wear out under too many mouths.
- Grain reaches the hungry only as far as a realm's carts and clerks can carry it.

Famines come out of all of that, not from a dice roll.

**Plague.** Great pestilences sweep the world and return in waves to those they missed, a generation apart. A
sickness goes where people and goods go: between neighbours on a road, along the roads the year's trade used and by
ship along the sea lanes it sailed, so ports catch it first, busy market towns catch it most often, and a town whose
roads and harbour are shut is spared.

**Art, books, heirlooms and monuments.** Only the gifted make them: the artistic trait comes in about one birth in
seventy and runs in families.
- **What they make:** paintings, carvings, tapestries, songs, chronicles, epics and treatises.
- **What happens to it:** each work records what the world really lived through. It changes hands, is copied, is
  carried off as plunder, burns with its town and is found again in ruins.
- **What it does:** a treatise teaches its trade wherever a copy is kept, and an epic carries a hero's name into
  their line's legacy.
- **Heirlooms and monuments:** the great leave heirlooms that pass down their house. Rich realms raise monuments to
  their victories and their dead, and the conquered sometimes pull them down.

**Magic, with real limits.** There are six schools, with tiers from cantrips to the tenth.
- **Who reaches which tier:** most casters never pass the third tier, and the fourth to sixth belong to the rare
  masters of an age. No ordinary mortal goes past the seventh. Higher magic belongs to characters you create.
- **Other arts:**
  - rare innate gifts;
  - battle arts for those who fight without magic;
  - the four tongues of the elements, a bloodline art;
  - shinobi clans and their techniques;
  - beast taming, which can end in a bloodline merged with a beast.
- **The champion:** one returns when the world needs one.

**Monsters as part of the world.** Mythic species live as an ecosystem.
- **The monsters:** they breed and age, and dungeons have bosses. Dragons hoard gold and wield wild magic at the cost
  of their own lives, and calamities can doom a continent.
- **Their effect on the world:** monsters shadow the fields near their lairs, frighten trade away and drive refugees
  into crowded towns. They also supply the hides, ash, horn and scale that high scrolls are written on.
- **The hunters:** the heroes who hunt them hold seals from the Wardens' Hall, from Ash to Sun.

**Legends.** Relics are forged in legendary ways, and curses are born of great deeds and great crimes. A foe may
swear as it dies to come back, and then returns in every age. It stays until a blade sworn against it, a child born
with the Oath-Scar and a seer of the royal blood put it down again.

**Minds.** Small neural networks lean the world's choices. Each is shown a situation and answers with how much it
favours each thing it could do.
- **Heroes' guilds:** each people's guild learns what each deed is worth from what its heroes earned.
- **Ruling houses:** each house carries a doctrine on relief, taxes, saving, war, peace, its council and its
  marriages. It never learns; it is inherited.
  - A reign hands the doctrine on a little changed, and a cadet branch carries a changed copy away.
  - Houses that rule badly lose their thrones, so the doctrines that last are the ones that kept them.
- **Peoples:** each people's ambitions shift towards the ones its young actually reach.
- **In plain words:** every mind says what it sees, what it leans towards and why, and what it has learnt. A house's
  page tells its mind, a realm's page how its ruling house leans this year, and a person's page why they hold their
  ambition and what their guild would have them do.

---

## Playing

### The screen

A world opens on the **Realms** tab. Along the top is a row of buttons: the time controls, **Stop**, **God mode**,
**End world** and **Close**. Below them are the tabs. Everything can be clicked, and everything can be reached from
the keyboard.

### Time

| Key | Does |
|---|---|
| `1` to `9` | run 1, 10, 100, 500, 1,000, 5,000, 10,000, 50,000 or 100,000 years |
| `Space` | run with no end set, until something you have chosen to stop for happens; `Space` again stops it |
| `Esc` | stop a run at the end of the current year |
| `n` | choose what stops a watched run |
| `-` / `+` (or `=`) | slow time down or speed it up: full speed, 20, 10, 4 or 2 years a second, a year a second, a year every 2 seconds or every 5 |

The pace can change while years run, and the status bar shows it when time runs slower than full speed. It changes only
how long you wait: a world grows the same years at any pace.

While years run, the news desk's vital signs update every year and the newest headline shows beside the progress
bar. When `Space` stops a run by itself, it says why. You can stop a watched run when:
- someone you follow dies or takes a throne;
- an empire is proclaimed;
- a dark age falls;
- a new era begins;
- the Concord dies or returns;
- a cold age begins or a kind of creature dies out;
- a realm falls.

### The news desk

Press `l` to open it. It shows the world's vital signs, the headline, the letters (everything important since you
last looked) and a digest of the last run. A run of 10 years or more ends on the digest, and a world you reopen
starts there too, with "Last time: years A to B".

### Moving around

| Key | Does |
|---|---|
| `←` `→` | previous and next tab |
| `Tab`, `Shift+Tab` | move between controls |
| `↑` `↓`, `PgUp` `PgDn`, `Home` `End` | move the cursor line in a table or log |
| `Enter` | press a button, or open the page of whatever the cursor line names |
| `Esc` or `Backspace` | on a page, go back the way you came |
| `/` (`Ctrl+f` anywhere, even in a search box) | find any person, house, town or realm by name |
| `f` | on a house's page, follow the house; on a person's page, follow the life; on the **Tracked** tab, the row picked. `f` again stops following |
| `g` (`Ctrl+g` on Chronicle and People) | god mode |
| `Ctrl+q` | quit |

A mouse works too. Click a row to put the cursor on it, and click it again to open it.

### The map

The **Map** tab fills its pane at any window size. Seats are named on the map where their names fit, and under it a
line tells what is under the cursor: the land and what it is, the realm that holds it, what `Enter` opens, the nearest
town and how far it is when `Enter` opens something else, and the row and column (the Wars tab gives a host's place
the same way). Below that, a
legend of realm colours lists the realms holding the most land first; click one to open its page.

| Key | Does |
|---|---|
| `↑` `↓`, or a click on the map | take the map: from then on the arrows move the cursor |
| `←` `↑` `↓` `→` | move the cursor a cell (`Shift` with an arrow: eight) |
| `PgUp` `PgDn`, `Home` `End` | half the map up or down, to the left or right edge |
| `Enter`, or a click on the cursor | open the town there or next to it; on open land, the realm that holds it |
| a click on a seat's name | put the cursor on that seat; a second click opens it, even where another seat shares its cell |
| `Esc` or `Tab` | let go of the map: `←` `→` change tab again. While years run, `Esc` stops them and `Tab` lets go |

Until you take the map, `←` and `→` change tab there as everywhere else. Looking at the map changes nothing in the
world.

### Tabs

| Tab | Shows |
|---|---|
| **Realms** | every realm: ruler, house, titles, towns, people, gold, wars |
| **Chronicle** | everything that happened, filtered by kind, searched, or major events only |
| **Transactions** | every crown's books and notable dealings |
| **Economy** | output, debt, poverty, the classes and what they own, the richest people |
| **Guild** | heroes, their ranks and their deeds |
| **Wars** | wars and battles, past and present |
| **People** | anyone, living or dead, with **Track**, **Untrack** and **Edit (god)** |
| **Tracked** | everything you follow: houses and lives on the left, the story of the one picked on the right |
| **Map** | the world, its realms and their seats; a cursor opens any town or realm on it |
| **Books** | the books the world has written about itself (see below) |
| **Minds** | each guild, ruling house and people: what it sees, what it leans towards and why, what it has learnt |
| **Trade** | every good's price, where it is cheapest and dearest, the busiest lanes, and what each realm sells, buys and lacks |
| **Agents** | the seats at the table: who plays whom, how each stands, what it said, and the talk both ways ([Agents at the table](#agents-at-the-table)) |
| **Live** | every played person, followed without being asked as their years run: how they stand, whether their agent is thinking, what it said, its private journal, their life and what the chronicle says of them |

On the **Trade** tab, choose a good at the top left to see every town's price for it, the lanes it travels and its
price through the ages. The **Map** tab then marks the towns that sell it (`$`) and the towns that go without (`!`).
A town's page has a **MARKET** section and a realm's a **TRADE** section.

### Pages

Every realm, house, town and person has a page, built from what the world holds: rulers and reigns, members, towns,
wars, allies, kin, and the chronicle lines that name them. Names on a page link to their own pages, and a crumb trail
shows the way you came. `Enter` on a line that names several opens a short list to choose from.

### Following a house

A life ends in fifty years or so; a house lasts five hundred. Press `f` on a house's page to follow it. Its head is
tracked: a living member who holds a throne, else the eldest of its blood. When the head dies, leaves the house, or a
kinsman takes a throne, the tracking passes to the next head (their heir of the house, else its eldest) and a letter
says so, on the news desk and in the house's saga. With "someone I follow" ticked, a run stops there.

The **Tracked** tab lists the houses you follow first, then the lives you follow. For a house, the right side holds its
saga: the reigns of its blood, oldest first, then each head you followed, the letter that brought them in, and their
life as it was told while you followed it. `Enter` on a row opens its page. `f` stops following. A house stops following
its head when you stop following the house, unless you followed that person yourself.

Every hand-over is written into the world's record as a tracking act, so a reopened world tracks the same people, line
by line. A house whose last member dies stays on the list, with "the line has ended".

### Finding anything

Press `/` (or `Ctrl+f`) from any tab or page and type any part of a name. The finder looks through every realm, house
and town, and every person living or worth a page. Each find says what it is, with one fact to tell namesakes apart,
for example `Inggerd I  (person: Dwarves, born -52, of Dwarves of Barhold; rules the Chiefdom of Barhold)`. `↑` `↓` choose, `Enter` opens
the page, and `Esc` closes the finder.

### Searching and travelling the chronicle

| On | Type | To |
|---|---|---|
| **Chronicle** | any words | find the lines that contain them |
| **Chronicle** | `year:412` | jump to the year 412 |
| **Chronicle** | `[` `]` | move a decade back or on |
| **Chronicle** | `{` `}` | move a century back or on |
| **People** | a name or an id | find them |
| **People** | `dead:` before a name | include the dead |

On these two tabs, typing a letter anywhere goes straight into the search box.

### God mode

God mode has every act as a button, with the realms, continents and peoples to pick from:
- calamities, monsters, plague, famine and plenty;
- gold, war and peace;
- governments, eras and golden ages;
- breaking realms, curses and smiting;
- the markets: an embargo between two realms, a town's roads shut, a glut of a good in a town's market, and a
  blight that halves what a continent or the shores of a sea make of a good. Pick the town, the good and the sea
  from their lists; the amount box gives the years (or, for a glut, the loads).

**Make a person** creates anyone. You can set their:
- name, people, sex, age, realm and class;
- level, stats, prowess, talent and gold;
- personality, inborn traits and bloodlines (shown or hidden);
- whether they are a hero, their origin, ambition and story.

Traits and bloodlines are checklists that say what each does. A preset (Warrior, Knight, Ranger, Thief, Wizard,
Priest, Ruler-in-waiting, Scholar, Artist, Merchant, Runesmith, Hero of legend) fills everything in for you to change.

**Edit (god)**, on the People tab, changes anyone:
- stats and skills, traits, classes and relics;
- marriages and loves;
- tracking, heroes and crowns;
- agelessness, the Concord, death and return.

Every act is written into the world's record, so a reopened world replays your interventions too.

### Ending a world

A world never ends until you end it. **End world** closes its chronicle for good. **Close** goes back to the worlds
list, and the world waits there as you left it.

---

## Agents at the table

People of the world can be played from outside it: by you, or by agent programs. A played person lives by the same
rules as everyone else; what changes is who makes a handful of their choices:

| Choice | Made otherwise by |
|---|---|
| a hero's deed each year (rest, train, hunt, delve, war, guard, study, serve, bounty) | their people's guild |
| taking up the hero's calling | chance, pushed by their ambition |
| the ambition their life turns on | their people's mind, at coming of age |
| a ruler's leaning on relief, tax relief, thrift, forced loans, war and peace | their house's doctrine |
| a ruler's war on a neighbour, and peace | the ruler's urges and the realm's relations |
| how they answer when the powerful come to kill them: submit, flee into exile, or fight | their temperament |
| whether they plot against their ruler | their nature (a played person never plots unless they choose to) |

A war still needs a cause, contact and no truce, and a foe that is winning refuses peace: orders go through the same
checks the world makes for anyone.

**Seating someone.** On the **Agents** tab press `a`. Give the seat a name, choose who sits there (an agent program,
or you at the keyboard), pick a program the game ships with or type any command, and choose who they play:
- someone grown and alive, at random;
- a newcomer with a random people, realm, calling and origin;
- someone alive, chosen from a list;
- a newcomer you design, with god mode's form and presets.

Then say how often they are asked (every year, or every few), how long a program has to answer, and whether the seat
goes on with their heir when they die. Last, write the **starting prompt**: who they are to be, what they want, how to
play. A program is given it when it sits down; `@file` reads it from a file.

**Immersive seats and private journals.** A seat can be **immersive**: it is told its life as a person in the world
would know it, in a dispatch of plain words, with no levels, scores, ids or game words, and what came of its
decisions told in the second person. The screens still show you everything. Any seat may also keep a **private
journal**: what it writes there (a model's reasoning, its real plans) never enters the world or its record, is given
back to it each turn as its memory, and is shown to you on the Agents tab and in `agents/<seat>.private.jsonl`.

**Playing.** Before each year the seats that are due are asked for their orders, and sooner when something changes
for their person (a crown, a war, a wound, the road). A seat that is yours stops the run and opens the orders screen;
give your orders and move the world on. `o` opens the orders of any seat's person, so you can overrule an agent; `e`
edits a seat, `p` pauses it, `x` removes it.

| Key (Agents tab) | Does |
|---|---|
| `a` | seat someone |
| `o` | give the picked seat's person orders |
| `e` | edit the seat: its program, prompt, timing and what happens at death |
| `p` | pause or resume the seat (a paused seat's person keeps their standing orders) |
| `x` | remove the seat; its person goes back to their own nature |
| `Enter` | open the person's page |

**The programs.** `tools/agents/claude_agent.py` asks Claude each turn: it needs `pip install anthropic`, and
`ant auth login` or `ANTHROPIC_API_KEY`. `tools/agents/random_agent.py` plays at random within the rules, for trying
the table out, and is the shortest program to copy for your own. Any program in any language can take a seat: it
reads and writes JSON lines, as [tools/agents/PROTOCOL.md](tools/agents/PROTOCOL.md) sets out.

**Replay.** Orders are written into the world's record, so a reopened world grows the same and its agents are not
asked again about years already run. A world nobody plays grows exactly as it did before.

---

## Worlds on disk

Each world lives in `worlds/<name>/`, next to the game. Set `AGEFORGE_WORLDS` to keep them somewhere else. A world's
folder holds:

| File | What it is |
|---|---|
| `meta.json` | the record: the seed, the size, every run of years and every act of the gods |
| `world.snap` | the whole world at its last save, so it reopens in a fraction of a second |
| `chronicle.md` and the other books | what the world has written about itself |
| `maps/` | a map of the world every century for the last thousand years, one a millennium before that, and the latest |
| `metrics.json` | the world's numbers, for comparing worlds |

**A world is deterministic.** The same seed and the same record always grow the same world, bit for bit.

**The record is the authority.** Reopening reads the snapshot and replays only what the record holds since it. A
snapshot that is missing, damaged, or belongs to another world is set aside, and the whole record is replayed
instead. While that happens the screen shows "Replaying its record: year X of Y", and `Esc` calls it off with nothing
written.

**Rules versions.** When a new version of the game changes the rules of the world, a world grown under the old rules
opens from its snapshot as it was and grows on under the new ones. Its old record is kept. A world from older rules
with no snapshot is refused, because replaying its record under new rules would grow a different world from the one
its chronicle tells.

### The books

Every world writes nineteen books:

| Book | Tells |
|---|---|
| `chronicle.md` | the year-by-year history, as far back as the world remembers |
| `details.md` | the lesser events behind the chronicle |
| `summary.md` | the world at a glance |
| `world.md` | the land, the climate and the peoples |
| `realms.md` | every realm and its story |
| `dynasties.md` | the ruling houses and their lines |
| `society.md` | guilds, classes, wealth and work |
| `tracked.md` | the lives of the people you track |
| `legends.md` | the greatest names of the age |
| `myths.md` | myths, curses and the curses of return |
| `magic.md` | the casters and their arts |
| `works.md` | the art, books, heirlooms and monuments |
| `bestiary.md` | the creatures of the world |
| `dungeons.md` | the dungeons and their bosses |
| `seas.md` | fleets, colonies and the sea |
| `pirates.md` | the pirates and their careers |
| `trade.md` | the goods and their prices through the ages, the busiest lanes, the great markets, the leagues and merchant houses, the year's lots (items, soulstones, monster parts and books sold or copied between realms), the gods' hand on the markets, and each realm's trade |
| `minds.md` | the minds in plain words: what each sees, leans towards and has learnt |
| `calibration.md` | the world's numbers beside the historical record |

**A world remembers a thousand years.** A world can run for many thousands of years, and it cannot keep everyone
who ever lived in it. People dead more than a thousand years, things made that long ago that no one holds, and chronicle
entries that old pass out of its memory; realms and towns gone that long give up their place on the rolls. So do
houses whose last member is forgotten, beasts dead that long, works lost that long, and ruins no one has reached the
bottom of in a thousand years, which fall in and grow over with whatever lay in them. The
living, their forebears to the third generation, the rulers of every realm that still stands and everything
anyone still holds are kept whatever their age. The books say how much came before them, and the totals in
`summary.md` and `metrics.json` still count it all. Forgetting is part of the rules, so a world replays exactly.

---

## Running without the interface

The game can grow worlds from the command line, for long runs, scripts and experiments.

```sh
cargo build --release -p ageforge
target/release/ageforge run --years 1000 --seed 7 --dir my-world
```

| Option | Default | Meaning |
|---|---|---|
| `--years N` | 1000 | years to run |
| `--seed S` | 1 | the world's seed |
| `--width W`, `--height H` | 480 x 270 | map size, 16 to 4096 each way |
| `--dir D` | `realm_run` | the world's folder |
| `--fresh` | off | start the world in `D` again |
| `--nudge N` | 0 | found the world with one town a part in a billion larger or smaller (see below) |
| `--agents SEATS.json` | none | seat agent programs before the years run ([tools/agents/PROTOCOL.md](tools/agents/PROTOCOL.md#seating-agents)) |

- **Resuming:** run again on the same `--dir` and the world picks up where it left off.
- **`--fresh`:** clears only a folder that holds a world, and then only the world's own files. A folder that holds
  anything else is refused.
- **Bad input:** a value that is not a number, a number below its floor, and an unknown command are all refused with
  exit code 1 and the reason.
- **Followed people:** the game stops a run when someone you follow dies or takes a throne; here nobody is looking, so
  the run goes on to the years asked for (it says each such stop as it passes).

Two more commands:

```sh
ageforge stats A B                 # compare two folders of worlds, paired by seed (B against A)
ageforge stats --spread BASE CAND  # judge a change against the drift of the baseline's nudged worlds
ageforge verify --dir D            # open a world from its snapshot and by replaying its record, and compare every byte
```

### Judging a change to the rules

Every world writes `metrics.json` beside its books: its key numbers, its calibration bands (growth, food per head,
clergy, people in large towns, the demographic rates and the rest of `calibration.md`, by short key), its counts of
chronicle events, and what identifies it (seed, size, year, nudge).

**Nudges.** A world drifts by chance alone: found the same seed with one town a part in a billion larger and after a
few decades it is another world. `--nudge N` founds the world that way, straight after it is made: nudge 1 gives
the first town one part in a billion more people, nudge 2 the second town one part in a billion fewer (nudge N
names town N - 1, up for odd N, down for even). It draws nothing. The nudge is kept in `meta.json` and applied again
on every replay, so `ageforge verify` passes on a nudged world. It is given when a world is founded and at no other
time: resuming a world with another nudge is refused, and `--fresh` starts it again under the new one.

A nudge acts on a continuous number, and until that difference reaches a draw the nudged world tells exactly the
plain world's events. That can take a long time on a small or short world: at 240 x 135 over 100 years, nudge 1
parted from the plain world in none of four seeds and nudge 2 in three. A world that has not parted adds nothing to
the spread, so the spread report counts, for each nudge, the worlds that told other events than their plain twin,
and warns when some have not.

**The usual measurement:** twelve seeds at 480 x 270 for 300 years, plain and under nudges 1 and 2, for the
baseline build and for the candidate. Run at most two worlds at a time on a shared machine:

```sh
for n in 0 1 2; do for s in $(seq 1 12); do
  echo "$s $n"
done; done | xargs -P 2 -L 1 sh -c \
  'timeout 3600 ageforge run --years 300 --seed $0 --nudge $1 --dir base/n$1/s$0 > /dev/null'
# the same with the candidate's build into cand/
ageforge stats --spread base cand
```

A set is every `metrics.json` in the folder, one or two levels down, so any layout will do; the nudge is read from
each file. Worlds of other sizes or years in the same folders (seeds 1 and 2 at 1,000 years, say) are reported in a
section of their own.

`stats --spread` prints, for each measure and each size and year:
- the median of each baseline nudge (`base n0`, `base n1`, `base n2`), and the spread they make, from the lowest to
  the highest;
- the median of each candidate nudge;
- **seeds**: how many seeds those medians are over. Only seeds that every nudge of both sets holds, with this
  measure, are counted. Seeds differ far more than nudges do, so a median over a seed one column lacks would read
  as a move. The report names any seed left out;
- **moved**: `above` when every candidate median lies above the spread, `below` when every one lies below it;
- each candidate world against its baseline twin (same seed, size, year and nudge): the mean change (**on**, below),
  its 95% interval and "higher in n of N";
- last, `no measure moved`, or the measures that did.

Chance alone flags some measures. With three baseline and three candidate medians of the same rules, the candidate's
all land on one side of the baseline's for 1 measure in 10, so among a hundred measures about ten are flagged with
nothing changed. The report prints that rate for each size and year. Read a flag together with its paired interval,
or grow more nudges a side: four and four make it 1 in 35, five and five 1 in 126.

`stats A B` pairs every world in A with its twin in B and prints for each measure:
- the mean change, its 95% interval and its range, and `up` or `down` when the whole interval lies above or below
  no change;
- the totals;
- in how many worlds B is higher, lower or the same.

**What is compared (on).** The mean change can be one of three things:
- `x`: the geometric mean of B over A, where every world has a number above nought;
- `x+1`: the same of one more than each, where some world has none of the measure. A count that fell to nought has
  fallen, and leaving that pair out would hide it;
- `b-a`: the mean of B less A, where a measure can fall below nought (growth), so a ratio would say nothing.

A kind of event a world never told counts as nought of it. Any other measure a world lacks, such as a band with no
value yet or a number newer than its rules, leaves that pair out.

**How the interval is drawn.** The interval is a bootstrap that resamples seeds: a seed's plain and nudged worlds
are drawn together, 4,000 times, and the 2.5% and 97.5% points of the resampled means are taken. A nudged world is
not another seed, and a nudge that never parted is the same world again. Counting it as one would narrow the
interval. It draws from a generator of its own with a fixed seed, never from a world's, so the same folders always
give the same report. With fewer than eight seeds it is too narrow, and the report says so.

---

## Measured against history

Every world writes `calibration.md`, which sets its numbers beside ranges taken from the historical record of
pre-modern societies. A measure that falls outside its range is marked.
- **Births and deaths:** infant deaths, deaths before 15, age at death, children per woman, remarriages and deaths in
  childbirth.
- **People and land:** growth, food grown per head, the share of people on the land, people in large towns, and
  clergy.
- **Plague, famine and unrest:** pestilence deaths and returns, famines and risings.
- **Crowns:** bankrupt crowns, forced loans, rulers murdered and the size of armies.
- **Wealth:** poverty, the classes, and how wealth is held.

A test keeps three full-size worlds inside the demographic ranges. A change that pushes them out fails the build.

---

## For developers

### Building and testing

```sh
cargo build --release -p ageforge             # the game
cargo test --workspace --release              # every test
cargo clippy --workspace --release --all-targets -- -D warnings
cargo deny check                              # the dependencies' licences, sources and advisories (deny.toml)
python3 tools/third_party_notices.py          # write THIRD-PARTY-NOTICES.md again after a dependency changes
tools/ci-local.sh                             # everything CI runs, in CI's order, ending in a RESULT line
```

The Rust is pinned in `rust-toolchain.toml` (rustup fetches it on the first build), and `cargo deny` comes from
`cargo install cargo-deny --locked`.

The tests check that:
- **Determinism:** one seed grows one world, bit for bit. A world run in steps equals one run at once, in one process
  or across two.
- **Snapshots:** a world reopened from its snapshot and run on is the same, byte for byte, as one that was never
  closed. The snapshot's layout is pinned, so changing it without a new format number fails.
- **Books:** the nineteen books of a short world are pinned by hash under the rules version, so any change to what a
  world writes is caught and named.
- **Golden fingerprint:** one fingerprint of a whole world's history is pinned under the rules version.
- **God mode:** hundreds of malformed acts cannot bring a world down, and hundreds of well-formed ones give the same
  world every time.
- **Command line:** every refusal exits 1, says why and changes nothing on disk, and every success exits 0.
- **World invariants:** every id, index and owner, and every population and amount of gold, is checked after every
  year in test builds. A small world runs a millennium with every number finite.
- **History:** three full-size worlds stay inside the calibration ranges.
- **Speed:** a century of processor time is held to a budget measured against fixed arithmetic on the same thread,
  so the test does not depend on how busy the machine is. The markets are held to a share of the year the same way.
- **Markets:** no load is made from nothing or lost, the markets are bounded by the living towns, prices hold still
  in a still world and rise beyond a shut road, and a town gains from trade only what its own market sold and
  bought (a world with its markets asleep gains nothing from trade).
- **Interface:** every screen draws at twelve window sizes, from 0 x 0 up.

**Changing the rules.** A change to what the world does raises `RULES_VERSION` in `core/src/lib.rs`, then re-stores
the golden fingerprint in `core/tests/world.rs` and the books in `game/tests/cli.rs`. Each failing test prints the
value to store. Read the changed books before storing them. Judge the change on at least twelve paired seeds with
`ageforge stats --spread`.

### CI

The `ci` workflow runs:
- **`rust`:** clippy with warnings as errors, then the tests (which run even if clippy fails), a check that
  `THIRD-PARTY-NOTICES.md` is current, and a full-size world grown, closed, opened again and checked with
  `ageforge verify`;
- **`deny`:** `cargo deny` on the dependencies' licences, bans and sources, then on RustSec advisories as a step of its
  own (an advisory can fail a tree nobody changed; that is meant);
- **`scripts`:** shellcheck on the shell scripts, and a compile check of the Python tools and the frozen reference
  engine.

Markdown-only changes skip the build, and Python-only changes skip the Rust jobs. What CI builds with is pinned: the Rust comes from
`rust-toolchain.toml`, every action is pinned to a commit with its release in a comment, the runners are
`ubuntu-24.04`, and cargo runs `--locked`. `tools/ci-local.sh` runs the same checks locally. Add `--reference` to
include the reference check below.

### The reference engine

`realm_of_ages/` is the original Python engine, kept as the reference the Rust world was ported from. The game does
not use it. **It is frozen at the tag `python-twin-final`:** nothing in it changes, and `core/src/tables.rs`, once
generated from its data by `core/gen_tables.py`, is now edited by hand. It is to be deleted at rules 22, the second
rules version after the freeze (`core/PORT.md`, "The Python twin is frozen").

`tools/reference_check.py` grows the same seeds in both engines and sets their numbers side by side. Since the freeze
it measures how far the Rust world has moved from the engine it was ported from (population, towns and realms, war,
plague, famine, risings and the calibration table), not whether a rule is right. It runs by hand only, and needs
`pip install -r requirements.txt` (exact versions) and the built game:

```sh
python3 tools/reference_check.py --seeds 1 4 7 --years 300 --out realm_run/reference-check
```

`core/PORT.md` records the method, the numbers and the bugs the port found.

### Layout

| Path | Holds |
|---|---|
| `core/` | the world (crate `ageforge_core`) |
| `core/src/state.rs` | the world's state, and its founding |
| `core/src/engine.rs` | seeding and running the years |
| `core/src/snapshot.rs` | the snapshot format |
| `core/src/godmode.rs` | the acts of the gods |
| `core/src/agency.rs` | people played from outside the world: their standing orders, the orders, and what they are told |
| `core/src/mind.rs`, `minds.rs` | the small neural network, and the houses' and peoples' minds built on it |
| `core/src/explain.rs` | any mind told in words: `State::explain(MindOf::...)`; it reads and never draws |
| `core/src/<system>.rs` | one module per system: `climate`, `economy`, `stewardship`, `populace`, `dynasty`, `titles`, `civics`, `governance`, `war`, `sea`, `court`, `heart`, `opinion`, `crafts`, `society`, `power`, `monsters`, `ecology`, `heroes`, `wardens`, `legends`, `beasts`, `tongues`, `shinobi`, `works`, `lives` |
| `core/src/tables.rs` | the data tables, edited by hand (generated by `core/gen_tables.py` until the Python twin was frozen) |
| `game/` | the game (binary `ageforge`) |
| `game/src/ui.rs`, `kit.rs` | the terminal interface, and its buttons, tabs, inputs and dialogs |
| `game/src/session.rs` | a world in play: running, saving and opening |
| `game/src/news.rs` | the news desk |
| `game/src/god.rs` | god mode, the creator and the editor |
| `game/src/agents.rs` | the table: agent programs and the player's seats, their turns and the protocol |
| `game/src/immersion.rs` | what an immersive seat is told: its life in words, the dispatch, the chronicle without its bookkeeping |
| `game/src/ui/agents_tab.rs` | the Agents tab, the seat screen and the orders screen |
| `game/src/sheet.rs` | character sheets and the tabs' tables |
| `game/src/pages.rs` | the pages of realms, houses, towns and people |
| `game/src/stats.rs` | `metrics.json` and `ageforge stats` |
| `game/src/books.rs`, `map.rs`, `events.rs` | the books, the maps, and the chronicle's kinds |
| `realm_of_ages/` | the Python reference engine, frozen at the tag `python-twin-final` |
| `tools/` | `ci-local.sh`, `third_party_notices.py` and `reference_check.py` |
| `rust-toolchain.toml`, `deny.toml` | the pinned Rust, and what `cargo deny` allows |
| `THIRD-PARTY-NOTICES.md` | every crate the binary links, its licence and its licence texts (generated) |
| `tools/agents/` | the protocol for agent programs, and the two the game ships with |
| `bin/realm-tui` | builds the game when its sources change, then opens it |

---

## Licence

BSD 3-Clause, the standard permissive licence with a non-endorsement clause. In plain words:
- use, copy, change and sell Ageforge freely;
- every copy, source or binary, keeps the copyright line, which names **Jay** and links to
  https://github.com/otmof-ops/ageforge;
- Jay's name may not be used to endorse a derivative without permission.

Full text in [LICENSE](LICENSE). The crates compiled into the game keep their own licences; a binary release ships
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) beside it.
