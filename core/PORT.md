# The Rust engine

The game is all Rust: `core/` is the world (its state and every rule that changes it, year by year) and `game/` is
the terminal game, the maps and the books. The original Python engine in `realm_of_ages/` is frozen at the tag
`python-twin-final` (see "The Python twin is frozen" below), and `tools/reference_check.py` still compares the two
engines' statistics, by hand. The history below records how the port was done: the interface it describes is the one
the Python engine used while it still ran the game.

## Architecture (during the port)

- `core/` built the Python extension `realm_of_ages._core` (`bin/build-core`), which the reference checks used until
  the freeze removed it.
- `_core.World` owns everything: the map and climate grids, towns, realms, cultures, characters, houses, monsters,
  ruins, guild, clans, ledgers, the event log, and the random generator (`rng::Pcg64`, NumPy's PCG64).
- Python talks to it through a narrow interface:
  - `World(width, height, state, inc)`: the generator starts where `np.random.default_rng(seed)` starts
  - `step(years)` (the interpreter lock is released while it runs), `year`, `totals()`, `n_characters()`
  - `snapshot(since)` and `grids()`: the whole world as plain dicts and arrays, which `realm_of_ages/bridge.py`
    turns into objects with the Python engine's names, so the TUI, books and maps read it unchanged
  - `events_from(index)`: the chronicle since an index
  - `god(act, args)`: every act of the gods, one dispatcher (`godmode.rs`)
- Saving is a record, not an image: `meta.json` keeps the seed, each advance and each act in order, and loading
  replays it. The Rust world is deterministic, so the replay is exact.
- Data lives in plain structs in vectors indexed by id (`Vec<Town>`, `Vec<Character>`, `Vec<Realm>`), with optional
  per-system data in its own vectors, so a yearly pass is a loop over packed memory.

## Validation

A Python world and a Rust world cannot match event for event: the Python rules iterate sets of strings, whose order
changes between runs. Each slice is instead checked against the Python engine over several seeds on:

- the calibration table (infant and child deaths, age at death, children per woman, deaths in childbirth,
  pandemics, famines, risings, bankruptcies, forced loans, share on the land, poverty, classes, wealth held)
- event counts by kind per century; realm, town and population counts; tier rarity; dragon kills; guild seals
- run time

A slice is done when its numbers sit inside the Python engine's own seed-to-seed spread.

## Slices, in order

| # | Slice | Python modules | Status |
|---|---|---|---|
| 0 | Foundation: PCG64, territory | world (part) | done |
| 1 | Tables and world generation: map, landmasses, resources, first tribes and towns | data, data2, geography, resources, world (init) | done. 8 seeds: map, resources, ruins, 32 tribes with capitals, rulers, kin, houses, bloodlines, territory all inside Python's spread; 5x faster. Clans and the tribes of the Four Tongues (about 30 more people at the start) come with slice 6 |
| 2 | The land's year: climate, harvest, grain, soil, births and deaths of towns, labour, classes, money, trade | climate, economy, markets, populace (part); brought forward: stewardship, the treasury (civics.armies_year), the council (dynasty.council) | climate done (64 runs within 1 se). The land, labour, classes, tax, treasury, council, trade, money and stewardship run in `World.step`: 200 years in 0.4 s (Python's full year: 35 s). Against the full Python world over 3 seeds: towns and people within 5-20%, poverty 0.12 vs 0.11 at year 50 and 0.28-0.39 vs 0.24-0.34 at year 200. Populace (moods, risings, plague): pandemics and big outbreaks match (1-2 per 300 years in both); risings fewer (0-1 vs 1-6) until their causes land (wars, faith, lords: slice 4). 300 years in 0.8 s (Python 70-90 s) |
| 3 | People: characters, skills, classes, levels, legacies, lineage, the heart, youth, mortality, births | characters, skills, lineage, heart, youth, court; brought forward: the dynasty year, opinion, crafts | done. Over 300 years: lovers 325 vs 327, love marriages 206 vs 198, scandals 36 vs 29, sworn vengeance 19 vs 18, coping habits 244 vs 375; royal courts, masterworks and vengeance wars fewer until soulstones, heroes and assassins land (slices 5 and 6) |
| 4 | Realms: dynasties, succession, partition, councils, titles, factions, governance, civics, statecraft, war | dynasty, titles, governance, civics, statecraft, warfare, opinion | done. Over 300 years on 2 seeds against the full Python world: living realms 36 vs 30 and 31 vs 31, wars declared 233 vs 245 and 277 vs 229, battles 1187 vs 1551 and 1774 vs 1190, sieges 141 vs 100 and 243 vs 238, new realms 107 vs 120 and 115 vs 87, towns 812 vs 736 and 704 vs 640, people within 10%; 300 years in about 2 s (Python about 60 s) |
| 5 | Society: crafts, guilds, crime, faith, stewardship, the Wardens' Hall, bounties | crafts, society, stewardship, guild, bounties | done (crafts in slice 3, stewardship in slice 2). Over 300 years on 2 seeds: quests done 1035 vs 1293 and 1274 vs 1029, seal raises 78 vs 102 and 97 vs 65, parties 37 vs 56 and 39 vs 46, great bounties 15 vs 17 and 14 vs 20 |
| 6 | The fantastic: magic, arcana, monsters, dragons, gates, ecology, dungeons, beasts, the Four Tongues, shinobi, heroes, legends, the sea | the rest | done. Over 300 years on 2 seeds: Concord returns 5 vs 5 (both), sightings 93 vs 94, sea monsters 24 vs 20 and 22 vs 21, naval battles 472 vs 402 and 314 vs 340, pirates 75 vs 91 and 94 vs 110, dragon tributes 19 vs 19, wild magic 3 vs 3; 300 years in 6.5 s (Python 34-38 s) before the speed pass |
| 7 | Flip: the TUI and the books read from `_core.World`; the Python engine is retired | session, tui, output, godmode | done. The game, the books, god mode and `python3 -m realm_of_ages` run on the Rust world. Every tab, all 28 acts of the gods, and save and reload (a replay that rebuilds the identical world) checked; the books over 6 seeds at 300 years; 300 years with the books in 10-20 s |

| 8 | The game in Rust: the terminal interface, god mode, the character creator and editor, the books, the maps and saving (`game/`), with no Python at all | tui, session, bridge, godmode, output | done. NumPy's seed sequence ported (`engine::seed_state`, checked on 8 seeds), so every seed grows the same world as before; the pure Rust world and the Python extension give the same 300 years event for event. 300 years with every book and three maps in 4.5 s |

The Python engine stays in the tree as the reference the port was checked against; the game no longer runs it, and
since the freeze nothing in it changes.

## Checking the port again

`tools/reference_check.py` grows the same seeds in both engines and sets their numbers side by side, with a verdict
per row (inside the Python engine's spread, overlapping it, near it, or outside it). Each engine's chronicle is
counted by one classifier (`realm_of_ages.events.classify`), and each engine's own counters must match its chronicle
before anything is compared. The Python engine needs one file back for this: `realm_of_ages/godmode.py`, restored as
it stood at `75d6772` (slice 7 had dropped the `snapshot` that `world.py` still calls). With `PYTHONHASHSEED` fixed the
Python engine is itself deterministic.

At 300 years on seeds 1, 4 and 7 (before the rules-3 changes below) the demography, plague, famine, risings and
class numbers agree; population is 0.38 of Python's and towns 0.64 (the housing and food strain below); wars,
battles and new realms run at about three quarters; sieges, naval battles and bankruptcies run well below.
Since then, rules 3 brought wars level with Python (every realm pair is weighed) and ported two things the Rust world
had missed: courtiers who leave the court to seek glory (`princes_errant`) and the chronicle's lines for a people's
first towns and every twenty-fifth. Still below Python, and not explained by a documented difference: crime events
(about half), magic events (about half to two thirds), and lives events (about 0.6).

## The Python twin is frozen

By the operator's decision of 6 December 2026 (option D of the architecture review: freeze now, retire at a stated
trigger), the Python engine is frozen at the tag `python-twin-final`, the last commit on which `core/src/tables.rs`
was generated from it and CI held the two equal. From the commit after it:

- **`core/src/tables.rs` is edited by hand.** It is Rust's own data now and may differ from the Python data wherever it
  is changed. `core/gen_tables.py` stays in the tree as the record of how the tables were made. Nothing runs it, and
  it refuses to write without `--overwrite`, since its output would undo every hand edit since the tag.
- **CI's `tables` job is gone, and so is `core`'s `python` feature:** the pyo3 extension `realm_of_ages._core`, its
  bindings (`world.rs`, `export.rs`, the `territory` and `pcg64_doubles` functions) and `bin/build-core`. No CI job
  had built it. `realm_of_ages/world.py` falls back to its own Python when the extension is absent, so the reference
  engine runs as before.
- **`realm_of_ages/` is not changed again.** A rule changed in Rust from here on is not mirrored and gets no
  "documented difference" row: the freeze is the documented difference. `requirements.txt` pins the NumPy and SciPy
  the frozen code last passed the reference check with (numpy 2.5.5, scipy 1.18.1, on Python 3.12), so it keeps
  running.
- **The reference check still runs, by hand** (`tools/ci-local.sh --reference`, or CI's `reference` job from the
  Actions tab), against the frozen engine. It compares what both engines still produce: the world at the last year
  (realms, towns, population, migrants, breakaways, fallen realms, the highest tier of magic), war counted from each
  chronicle by the same phrases (wars declared and joined, battles, sieges, naval battles, risings against tyrants),
  and the calibration table (the cohort's deaths and children, pandemics, famines, risings, bankruptcies, forced loans,
  work and classes). What that measures now is how far the Rust world has moved from the engine it was ported from,
  not whether a rule is right: trade (rules 10 on) and every rule after the freeze exist in Rust only, so their
  effects read as changes. Its own cross-checks (each engine's chronicle counts must equal its counters) still check
  the Rust world's books.
- **Retirement:** at rules 22, the second rules version after the freeze, the Python engine, the generator, the
  reference check, its CI job and `requirements.txt` are deleted. The tag keeps them runnable.

What checks a rule instead of the twin: the golden fingerprint and the books pinned per rules version, the world
invariants after every year in test builds, the calibration bands, and paired seeds judged with
`ageforge stats --spread`.


## Speed in long worlds

A world grows: seed 4 reaches 1,700 towns by year 400 and 230,000 characters (living and dead) by year 1000.
`World.phase_times()` gives the seconds spent in each phase of the year, so the slow part is measured, not guessed.

- `State.living` holds the ids of the living in id order, rebuilt each year and appended at each birth. Scans that
  walked every character ever born, many once per realm, walk it instead. The order is unchanged, so the world is
  unchanged: the chronicle of 300 years hashes identically before and after. Check any change like this the same way.
- The sea works out each realm's ports once per pass, not once per realm pair or per monster per realm.
- The snapshot sends the forgotten dead as shades; a shade fetches its full record (`World.character_full`) the
  first time a screen asks for more than it holds.

On seed 4: years 450-500 took 31 s and take 10 s; the mirror at year 700 took 13 s and 8.4 GB and takes 5 s and
2.3 GB; the dynasties book took 26 s and takes 0.5 s.

### Worlds of ten thousand years and more (rules 6, 0.6.0)

Until rules 6 a world could not be run far, for three reasons that had nothing to do with each other.

**It died.** Seed 1 fell from 446,000 people in 826 towns at year 1,750 to 133,000 in 235 at year 6,000, and to
22,592 at year 10,000. Two things only ever accumulated:

- *Ground held by the dead.* `add_town` marks a disc of 3.5 cells that nothing may be founded on, and `destroy`
  never gave it back: 37% of the land at year 250, 95.5% at 3,000. No town could be founded, so every town lost was
  lost for good. `State::reopen_ground` gives a fallen town's ground back, less what its living neighbours hold.
- *The dark that never lifted.* A curse of return that took a throne stayed until a marked hero won with the sworn
  blade, and came back x1.25 stronger every time, so heroes won less and less; while it stood it killed 1.5% of
  every town within 40 cells each year and turned the land to swamp and desert for good; and a world gained a new
  curse every 85 years and kept them all. By year 2,500, 9 of 21 stood triumphant and 44.7% of the land was dead.
  Now a dominion breaks when its lord is dead or off the throne and is spent after one age; the power stops
  growing at the fifth return; the seventh sealing breaks a curse for good; a land bears two at once; and dead
  land mends 3% a year once the dark has drawn back (`State.scar` keeps what the terrain was).

Each was proved by switching it off in a copy (seed 1, people at year 4,000): neither off, 188,671; ground only,
87,542 (more towns for the dark to kill); the dark only, 743,556 but with founding stopped and the towns falling
from 1,051 to 732; both, 0.6 to 0.95 million in 1,300 towns, level from year 1,000. Garrisons, soil, climate, land
curses and monster threat were each switched off too, and none of them was it.

**It kept everyone.** `core/src/memory.rs`: a world remembers `State.memory_years` (1,000). Every 25 years it lets
go of people dead longer than that (the forebears of the living to the third generation and the rulers of
standing realms are kept), of things made longer ago that nothing holds, and of the front of the chronicle and 20
other records; `Forgotten` counts what went, and `metrics()` adds it back, so the totals are the totals of the
whole history. `State.chars` and `State.items` are `Roll`s (`roll.rs`): read and written like the lists they
replace, with a forgotten id reading as a shade ("one long forgotten"), so nothing that still names one can fail.
A realm ended or a town fallen that long ago, and named by nothing kept, gives its place on the roll to the next
realm or town (`free_realm`, `free_town`), which is what keeps the realm x realm tables and every pass over the
realms and towns from growing with the world's age. Forgetting is part of the rules and is decided by the world
alone, so a world replays exactly and `ageforge verify` passes; snapshot format 3 writes the rolls as kept
entries with their ids, and formats 1 and 2 still open (everyone kept, then forgotten on the usual schedule).
The game's `chronicle.md` and `details.md` are written afresh from what the world remembers once as much of them
is out of memory as in it, headed by the count of entries that came before.

**A year got slower without end.** `land_flight` and `crowd_flight` asked every town about every other; they now
ask the nine 25-cell squares about a town (`Near` in `economy.rs`), in the same order, so the world is unchanged.
`fade` (opinions) and `rebuild_living` walked everyone ever born and walk the living.

Measured on 480 x 270, the machine shared with three or four other runs (so the times are high, and comparable
with each other only):

| Year | Seed 1: people, towns alive | Seed 2: people, towns alive | Seed 1 under rules 5 |
|---|---|---|---|
| 1,000 | 616,038 in 1,230 | 556,793 in 1,178 | 283,088 in 632 |
| 2,000 | 571,653 in 1,245 | 669,454 in 1,268 | 415,835 in 818 |
| 4,000 | 506,246 in 1,238 | 887,404 in 1,271 | 188,671 in 382 |
| 6,000 | 594,889 in 1,221 | 687,756 in 1,284 | 132,567 in 235 |
| 8,000 | 668,965 in 1,242 | 556,240 in 1,311 | |
| 9,000 / 10,000 | 744,819 in 1,235 (9,000) | 750,756 in 1,266 (10,000) | 22,592 (10,000) |

At 300 years the medians of seeds 1 to 12 are where rules 5 had them (growth 0.463 -> 0.439, towns 548 -> 552,
food 0.985 -> 1.025); the spread of growth is wider (0.33 to 0.63 against 0.37 to 0.57).

What a world of 10,000 years holds (seed 2): 57,323 people kept of 550,601 born; 88,442 things of 931,062 made; a
chronicle of 154,052 entries, its last thousand years; 3,633 places on the towns' roll for 16,264 towns ever
founded (12,631 places retaken); 710 on the realms' for 4,472 realms (3,762 retaken).

`ageforge run --years 10000 --seed 1` (the machine shared for the first half of the run):

| | Rules 5, 0.2.0 | Rules 6, 0.6.0 |
|---|---|---|
| People at year 10,000 | 22,592 | 953,860 in 1,253 towns |
| Time | 11 min 18 s | 25 min 6 s |
| Peak memory | 1.9 GB | 793 MB |
| On disk | 565 MB | 215 MB |
| `world.snap` | about 590 MB | 172 MB |
| `chronicle.md`, `details.md` | 16 MB, 49 MB | 6.6 MB, 20.9 MB |
| Maps | 100 | 19 and the latest |

The run is slower because the world is alive: 1,250 towns and most of a million people to the end, where the old
world was a remnant from year 6,000 on. `metrics.json` still counts the whole history: 538,109 people born,
25,616 towns founded, 4,952 realms, 1,498,419 chronicle entries.
`ageforge verify` on that world: "the snapshot and the record are the same world, in all 172010199 bytes of it"
(replayed in 22 min 9 s on the machine alone, 133 ms a year on average; peak memory 1.2 GB with both worlds held).

**Under rules 6 a year still got slower, more slowly.** Under one load, seed 2 took 39 ms a year over its first 500 years, 133
to year 1,000, 138 at 4,000, 228 at 8,000 and 282 at 10,000. What is left is the rolls that are not bounded yet:
at year 10,000, houses 52,705 (5.3 a year), ruins 28,099 (2.8), monsters 21,062 (2.1), works 12,596 (1.3). The
phases that grew are the ones that ask every monster or every ruin there ever was, once per town or per hero:
over the 10,000 years, `heroes_act` 185 s, `heroes_resolve` 181 s, `land_year` 180 s, `arcana_year` 165 s,
`bounties_year` 148 s, `ecology_year` 110 s, `expand` 105 s, `armies_year` 94 s. The sites: `nearest_monster` and
`nearest_ruin` (`heroes.rs`), the monsters near a town (`wardens.rs`, `bounties_year`), the spilled monsters per
grand ruin (`monsters.rs`, `dungeons_year`). The towns' roll finds its level (seed 1: 5,032 places from
year 6,500 to 10,000, some 460 of them free at the end; seed 2: 3,633 from 6,500 on); the realms' still creeps
(seed 2: 622 at year 1,500, 710 at 10,000), held by the long-dead rulers of realms that still stand and by the
towns and realms that name them. Giving houses, ruins and monsters the treatment realms and
towns have (a year of ending, `free_*`, `clear_*_place`) is the next step, and until it is done a world of
100,000 years is not a practical run: the year at 50,000 would cost well over a second.

Also still growing, slowly: cycles (43 at 10,000), religions, epidemics, names in use other than towns', and
`pop_log` (one number a year). (Since rules 7, names are freed and epidemics kept to memory; cycles and religions
still grow.)

### Flat years (rules 7, 0.7.0)

**Houses, ruins, monsters and works are forgotten like people** (`core/src/memory.rs`). Each is a `Roll` now. A
house goes when its last member died over a thousand years ago and nothing still names it (no one living or kept, no
standing realm, no curse, no heirloom); a beast dead longer than memory goes unless something still points to it; a
work lost longer than memory goes; a ruin goes when it is older than memory and no one has reached its bottom within
it. The names they held are free again. Seed 2 at year 4,000, kept of ever: houses 6,313 of 21,666, monsters 2,294 of 6,537, ruins 2,940 of
8,461. Names in use at year 4,000: 34,710 before, 18,052 after. A work's history is trimmed to memory, all but its
making (at year 7,000 the 3,929 works kept had held 502,283 lines).

**Every scan of everything there ever was now walks what is alive or near**, each giving the same world:

| ms a year at year 4,000 (seed 2) | before | after | how |
|---|---|---|---|
| `threat_year` (arcana) | 13.1 | 1.5 | each beast's nearness to each town kept between years; only towns founded or fallen and beasts moved or new are worked again |
| `add_town` / `free_town` | 7.0 | 0.8 | the forgetting pass notes which gone towns and realms the remembered name (`State.named`); a new town asks only the living and those born since |
| `routes_on` (markets) | 6.3 | under 1 | a host before a wall asks the cells about it, not every town |
| `migrate` | 3.6 | under 0.5 | a hungry town asks the squares about it (`Near`) |
| `pick_target` (armies) | 5.3 | 2.2 | a rising's seats walked from its realm's own towns |
| `heroes_act`, `heroes_resolve` (year 7,000) | 4.5, 4.3 | 1.5, 1.5 | 33 sites walk the living beasts (`alive_beasts()`) |

`SNAPSHOT_FORMAT` 5 writes `State.named`. Seed 2 over 10,000 years: 38 ms a year at 500, 67 at 1,000, 97 at 2,000,
then between 92 and 139 to year 10,000 (112 at the end, 282 under rules 6). Seed 1 to 10,000 years through the CLI:
17 min 53 s, 719 MB at the peak, 164 MB on disk, and `ageforge verify` passes (129,030,155 bytes).

**100,000 years** (seed 1, `ageforge run --years 100000`): 3 h 3 min 35 s, 1.0 GB at the peak, 251 MB on disk;
779,480 people in 1,226 towns, 24 realms and 27 wars at year 100,000. `ageforge verify` replays it to the same
world, all 159,151,382 bytes (2 h 56 min, 1.4 GB at the peak).

### Risings go home (rules 8, 0.8.0)

**A rising stood in the field for ever.** `pick_target` gives a rising nothing to march on once no seat of its realm
is left on its landmass, and `armies_year` then skipped it before the wear of the march: it never shrank, never
ended, kept the siege it last sat (shutting that town's roads in `routes_on`) and kept its realm's own host in the
field. Seed 2 under rules 7: 120 rebel hosts at year 1,000, 612 at 2,000, 1,395 at 4,000, with 319 sieges standing.

**Now a rising is of its town and its day** (`war.rs`, `armies_year`): its host goes home when the town has fallen
or its rising is over (`moods_year` ends it thirty years on), no one is hanged for it, and the chronicle says so.
Seed 2: 15 rebel hosts at year 1,000, 85 at 2,000, 44 at 4,000, sieges standing 20 to 59; a year at 4,000 costs 57 ms
(60 before). On 12 seeds at 300 years it changes 7 worlds (3, 4, 5, 6, 7, 10, 12); medians before and after: growth
0.439 and 0.440, food per head 1.02 and 1.00, clergy 1.31% and 1.32%, people in towns over 10,000 1.9% and
4.2%. Food per head at year 300 reads
lower on seeds 7 and 10 (0.873, 0.783), a famine year: on either side of it (years 280 to 320) both run 1.01 to 1.07
under both rules. `core/tests/risings.rs` holds it.

### A realm that has ended holds no one (rules 9, 0.9.0)

**Occupation outlived the occupier.** A town taken by siege is occupied (`occupied_by`): it yields six tenths of its
output and its people sour. Only a peace ended it (`end_war`), and only for towns of the two realms at war, so a
realm that ended while it held towns held them for ever. Seeds 1 and 2 under rules 8, from year 500 to 4,000: 49 to
110 towns occupied, 33 to 96 of them by realms that had ended, most of all the occupations there were.

**Now an occupation lasts while there is someone to hold it** (`war.rs`, `lift_occupations`, once a year): a town is
free of a realm that has ended and of one that has become its own. A peace still ends the rest. Seeds 1 and 2, year
500 to 4,000: 14 to 67 towns occupied, none by an ended realm. Fewer realms rise and fall: seed 1 had founded 539
realms by year 4,000 (645 under rules 8), seed 2 483 (715), with as many or more standing at the end (seed 2: 51
against 36) and about as many people. On 12 seeds at 300 years it changes every world; medians under rules 8 and 9:
growth 0.440 and 0.472 (range 0.307 to 0.593), food per head 1.00 and 1.03, clergy 1.32% and 1.25%, people in towns
over 10,000 4.2% and 3.9%. `core/tests/occupation.rs` holds it.

### Trade pays what it moved (rules 10, 0.10.0)

**Trade income came from a formula, not from trade.** `trade_year` gave each pair of realms `0.012 * sqrt(gdp_a *
gdp_b)` times what one held that the other lacked, found by walking every cell of the map, and a quarter of it landed
on the realm's towns as `trade_gain`. `borders_and_diplomacy_with` gave each pair of towns of different realms at
peace whose lands touched `trade += 1` and 2 wealth each. `fleets_year` gave every port `(2 + 1.5 * partners)` wealth
a ship, and a merchant earned `20 + 2 * Mercantile + 1%` of their town's wealth, with half as much again to the town.
None of it had moved a load. Twelve seeds at year 300 under rules 9, pooled: trade gain 4.7% of town income; port
wealth 58,426 gold a year, which is 73% of the world's income; the border bonus 12,240; merchants 86,116.

**Now the markets pay what they moved** (`goods_year` is unchanged and writes only `State.trade`; others read it):
- `trade_year` (no pair formula, no cell walk): a town's `trade_gain` is `GAIN` (0.58) times the gold its market
  sold and bought that year, and `Town.trade` is `BUSY` (18.5) times that plus the dealers' tenth passing through,
  against the town's income, at most 10. A realm's `trade_val`, `trade_net` and `partners` are its sales and purchases
  across its borders, and its crown takes the tolls charged at its gates as customs. `money_year`'s `0.1 * trade_net`
  is unchanged, so its coin now follows the real balance.
- `borders_and_diplomacy_with` keeps its walk (diplomacy and the frontier battles need it) and gives no bonus.
- `fleets_year`: a port gains `PORT_PAY` (4,600) times the sea carriage its ships earned (`Market.shipped`: its quay's
  loads both ways, and the sea crossing of what it landed). Piracy already takes its share as risk on the way.
- `specialists_year`: the merchants of a town share `MERCHANTS_SHARE` (0.3) of its dealers' tenth by Mercantile
  skill, paid `PURSE` (2,700) gold for each gold of it; the town keeps the rest, or all of it where no merchant
  lives, at `TENTH_PAY` (47) wealth a gold. The guild's 5% dues now follow the roads.
- Snapshot format 6: `Market.sales`, `purchases`, `shipped` and `RealmTrade.partners`, all `(since 6 = 0)`.

**Why five constants and not one.** The market's own gold is small beside the flows the old rules made from nothing:
over twelve worlds a year it sells 6,676 gold between towns, its dealers' tenth is 1,264 and its sea carriage 12.
Paid one gold for one (only `GAIN` set) the four band medians stayed inside their noise, but the world did not: town
wealth fell 57% (3.56 million to 1.54 million), warships 82% (2,023 to 364), merchant ships 44%, walls 26%, and a
merchant's purse from 2,022 gold to 3. So each flow that was replaced keeps its world total and only its
distribution changes (the trade design's calibration rule): `GAIN` the trade gain's share of income, `BUSY` the
people-weighted mean of `Town.trade` (1.68), `PORT_PAY` the ports' wealth, `TENTH_PAY` the border bonus and the
merchants' half together, `PURSE` the merchants' income (a person's purse is reckoned far larger than a town's books:
an old merchant took in a year what five thousand townsfolk earn). Each was set on the pooled twelve seeds at year
300, as the mean of the last four runs, since a run differs from its twin by 5 to 7%. Customs are not scaled: at year
300 the old customs were 334 gold a year over twelve worlds against 131 charged now, about 1% of crown revenue.

**The noise is wider than one run.** Three copies of rules 9 with port wealth changed by a part in a billion gave
12-seed medians of growth 0.481 to 0.499, food per head 1.006 to 1.020, clergy 1.18% to 1.32% and people in towns over
10,000 4.5% to 5.0%; the stored rules 9 run (0.472, 1.03, 1.25%, 3.9%) is one draw, with five seeds under 10,000. On 12
seeds at 300 years, rules 9 then 10: growth 0.472 and 0.484, food per head 1.03 and 1.04, clergy 1.25% and 1.16%, people
in towns over 10,000 3.9% and 6.8%. Over 48 worlds a side (each rule and its three copies), pooled medians: growth
0.490 and 0.478, food 1.020 and 1.032, clergy 1.25% and 1.20%, towns over 10,000 4.6% and 5.4% (means 4.6% and 4.4%;
35 and 30 worlds with such a town). No band moves beyond what the copies of rules 9 move among themselves.

**What does change, and stays changed.** The old pair formula grew faster than incomes, so its share rose with time;
the market's prices are in fixed gold, so the share falls. Seed 1, trade gain as a share of town income at years
100, 300 and 1,000: 2.6%, 5.7%, 11.6% under rules 9; 5.9%, 3.7%, 2.9% under rules 10. Over twelve worlds at year 300
warships are about a quarter fewer (1,860 to 1,390) and merchants' purses about a quarter fuller: navies and
merchants now gather where cargo moves. `tests/trade.rs` holds that a town gains only what its market sold and bought,
and that a world whose markets sleep gains nothing from trade.

### Skirmishes are told as skirmishes (rules 11, 0.11.0)

A field host is a thirtieth of the old head count (`MUSTER`), so a chiefdom of a few hundred people fields a handful of
men, and a third or more of all land battles in a 300-year world had fewer than ten men on each side (seeds 1 to 3 at
480 by 270: 40%, 37% and 22%; 3 to 4% had fewer than three). Each was told as "The Battle of", down to "(1 man)
breaks the host of the Dolhold Clans (0)". Now a clash where both sides bring fewer than thirty men (`war::SKIRMISH`)
is told as "A skirmish near Dolhold. The host of ... drives off the host of ... ; none fall.", and a commander killed
in one "fell in a skirmish near Dolhold". Monuments, the books' great battles and the sheet name it "the skirmish at
Dolhold" (`war::clash_name`). It is fought, counted and remembered exactly as before: the same draws, the same losses,
the same entry in `battles_fought`, and `tools/reference_check.py` counts it as a battle. A host that took the field is
kept and told as at least one man, where its count once rounded to none, and the world keeps each side's count
rounded to the nearest man, as the chronicle tells it (it once kept it cut down). The world's counts at seed 3 are unchanged;
only its fingerprint moves, because the chronicle's words did. `tests/battles.rs` holds both kinds apart.

### Strategic goods are a supply (rules 12, 0.12.0)

Measured against rules 10; rules 11 changed only the words of small battles, so its worlds grow as rules 10's do.

**A realm had a strategic good only if it held the deposit.** Steel and Silversteel wanted iron on the realm's land,
cavalry horses or war beasts, War Mages mana crystals, and a navy built at full pace only with timber of its own,
however much of each its markets bought. And a realm declared a resource war on a neighbour for the first strategic
deposit the neighbour held and it lacked, bought in or not. Twelve seeds at year 300 under rules 10: in a mean year
5.9 realms had a seat supplied with iron and no iron of their own (8.3 held it), 5.2 horses (12.1), 6.0 war beasts
(9.7), 3.6 timber (14.1).

**Now a supply counts as a deposit** (`Realm::has_resource`):
- `realm_resources` copies `Realm.supplied` from the markets beside `Realm.held`: a bit for each good whose want at
  the realm's seat was half met last year, or of which it holds a year in store (`RealmTrade.supplied`, kept since the
  markets were built). Last year's, since the year's markets run after it; a realm with no town has none.
- Only a strategic good stands in for its deposit (`goods::strategic`: iron, horses, war beasts, brightsilver,
  adamantine ore, mana crystals, timber, dragonbone). Gold and silver are no good, a sacred grove yields herbs and
  ancient wood is a material, so those are held or not as before.
- `craft` (`NEEDS_MATERIAL`), the regiments `civics_year` may raise, and the timber `fleets_year` builds with ask
  `has_resource`: held or supplied. Dragonbone still needs the crown's own bones as well, so its supply changes
  nothing there.
- `cb_against`: a realm marches for a strategic deposit it neither holds nor is supplied with. One that buys its iron
  no longer marches for it; one cut off from its sellers does.
- Snapshot format 7: `Realm.supplied (since 7 = 0)`. A world saved before it reopens with none, and has its supply
  again at the start of its next year, before anything reads it.
- Left for later steps: `labour_year`'s mine and craft jobs (`MATERIAL`, `MINERAL`) count the town's own worked cells,
  which no purchase digs, and the housing factor's timber and stone is the materials step.

**What moved.** Twelve seeds at 300 years, medians, rules 10 then 12, with in brackets the same twelve under two
harmless nudges (one town's people a part in a billion more, another's a part in a billion less), which moved every
seed:

| Measure | Rules 10 | Rules 12 |
|---|---|---|
| Crafts in Steel or a finer metal, a world | 2,725 (3,380; 2,273) | 4,954 (4,863; 4,238) |
| Masterworks, a world | 1 (0; 0) | 2 (2; 0.5) |
| Wars a century | 265 (268; 253) | 265 (270; 260) |
| Resource wars a century | 108 (108; 110) | 103 (101; 105) |
| Resource wars in 300 years for horses, a world | 66 (71; 71) | 53 (58; 56) |
| for war beasts | 51 (51; 52) | 44 (49; 47) |
| for iron | 36 (32; 34) | 26 (32; 30) |
| for mana crystals | 21 (23; 24) | 29 (28; 26) |
| for ancient wood | 14 (16; 14) | 23 (17; 19) |
| Growth, % a year | 0.484 (0.496; 0.474) | 0.449 (0.494; 0.507) |
| Food per head | 1.035 (1.034; 1.034) | 1.015 (1.035; 1.024) |
| Clergy, % of people | 1.16 (1.22; 1.21) | 1.26 (1.24; 1.21) |
| People in towns over 10,000, % | 6.8 (4.4; 5.1) | 5.5 (5.7; 6.6) |

Crafts in the gated metals rise by half and more, outside the nudges. The four bands stay inside what the nudges
move among themselves. Wars do not fall: the cause a realm names is a reason found for a war already decided, so a
realm that no longer lacks iron names the next deposit it lacks (mana crystals, ancient wood, gold). Taking every
deposit that is not a strategic good out of the causes as well (no wars for gold, silver, groves or ancient wood) was
tried and dropped: resource wars fell to 88 and 92 a century and wars a century stayed at 266 and 274. Regiments are
too rare by year 300 to read: cavalry 0.005 a year in all realms under rules 10 and 0.06 under 12, War Mages none in
either. At 1,000 years (twelve seeds, one nudge each): gated crafts 35,244 and 37,978 then 46,276 and 49,108;
cavalry 0.39 and 0.49 then 0.57 and 0.41; masterworks 2,593 and 3,983 then 2,823 and 3,620; wars a century 287 and
368 then 247 and 265, whose spread is too wide for two runs a side to say. War Mages are still none: their gate is
the court mage's tier, not the crystals. `tests/trade.rs` finds, in real worlds, a realm with no iron whose seat bought
enough of it and has iron, and one whose seat bought none and has none.

The golden world (seed 3, 40 years at 120 x 68) and its books are the same bytes with and without this rule: in that small world
no answer the new gates give changes anything it records in forty years. Both are stored again under the new version;
seed 3 at 480 x 270 parts from rules 10 before year 40.

### Bought food is eaten (rules 13, 0.13.0)

**The markets bought food and nobody ate it.** Since the markets were built a town short of food has sent for grain,
fish and meat (`trade::wants_and_makes`: what harvest, carts and granary leave short of its need, to `BOUGHT_MOST`, a
tenth of it, at most), and a town with more than 1.06 of its need has offered the rest. The loads moved, were priced
and paid for as trade gain, and spoiled at the year's end: the buyer's `Town.food` never saw them and the seller's
never lost them. And the great markets (`great_markets`: the greatest town of each landmass of 3,000 or more) took
grain from every town about them into `Town.food` and recorded it nowhere but the market town's `seat_grain`.

**Now** (`economy.rs` `town_year`, a step between the markets' year and eating):
- A town eats what its market bought of the three foods this year, up to `BOUGHT_MOST` of its need (`Town.fed`), and a
  town's market's sales of them leave its own table. A load of food is one person's food for a year, the unit
  `Town.food` counts in, so a load is one of `food`. A seller sells only what it holds over 1.06 of its need, where
  fertility and the lean deaths no longer move, so it gives up only what it would have stored. The cap rarely binds:
  the want was already capped there, and only the buyer's season of cover can take it past.
- `great_markets` keeps its rule and its share, and its purchases go into the markets' books once the bought food is
  eaten (`State::grain_market_books`): sold by each town and bought by the market town, priced at the seller's own
  price of grain (the lowest grain is priced at, where it asks none), and across a border as exports and imports. It
  is made, sold and used in the year, so the books balance. Since rules 10 a sale pays trade gain, so these now do;
  coin moving with them is a later step.
- `famine_news` ends with what came to the worst town or why none did: ", which bought what grain it could from X"
  (" over the sea" from another landmass), ", whose road from X was shut by the war with Y", ", where the siege let no
  grain through", ", whose harbour the blockade had shut"; then the hungry town that ate the most bought food names
  its seller ("; Z bought what grain it could from X"), or, where none ate any, "; no town in reach had grain to
  spare". The words `tools/reference_check.py` counts famines by come before it, untouched.
- Snapshot format 8: `Town.fed` and `State.fed_famines` (town-years a famine was eased, and kept away, by bought
  food: totals for checking, as `grain_moved` is), both `(since 8 = 0)`.

**What moved.** Twelve seeds at 300 years, medians, rules 12 then 13, with in brackets the same twelve under the two
harmless nudges of rules 12 (one town's people a part in a billion more, another's a part in a billion less):

| Measure | Rules 12 | Rules 13 |
|---|---|---|
| Growth, % a year | 0.449 (0.495; 0.507) | 0.473 (0.468; 0.478) |
| Food per head | 1.015 (1.035; 1.024) | 1.036 (1.019; 1.035) |
| Clergy, % of people | 1.26 (1.24; 1.21) | 1.28 (1.32; 1.26) |
| People in towns over 10,000, % | 5.5 (5.7; 6.6) | 6.1 (4.6; 4.7) |
| Famines a century | 4.5 (3.7; 3.5) | 3.7 (3.3; 3.7) |
| Town-years of famine a century | 1,682 (1,585; 1,433) | 1,567 (1,351; 1,454) |
| Starved a century | 19,990 (18,130; 17,670) | 18,660 (17,220; 17,100) |
| Food grown per head, the whole run | 1.026 (1.029; 1.030) | 1.023 (1.031; 1.024) |
| Bought food eaten, share of food on the table | none | 0.046% (0.041%; 0.042%) |
| Town-years a famine was eased, a world in 300 years | none | 890 (790; 844) |
| Town-years a famine was kept away | none | 164 (137; 166) |
| Trade gain, share of town income | 5.0% (4.9%; 5.1%) | 5.3% (4.8%; 5.2%) |

Every band stays inside what the nudges move among themselves; famines and the starved lean down without leaving
it. About one town-year of famine in five is eased and one in thirty kept away, but bought food is half a thousandth
of what is eaten: what is on offer, not the cap, holds it small. With `BOUGHT_MOST` at 0.3 the eaten share rose only
to 0.057% and famines a century did not move (4.0), so the cap stays at a tenth and nothing was calibrated. The great
markets' grain is 0.9% to 1.5% of the food on the tables and, at the sellers' prices, about 7% of the world's sales
(5% to 11% by world), which the trade gain's share takes in within its own spread; `GAIN` was not set again. At 1,000
years, famines a century for seed 1 were 4.0, 4.7 and 10.3 (plain and the two nudges) under rules 12 and 10.5, 9.6
and 8.9 under 13; for seed 2, 10.5, 13.8 and 13.9 then 8.9, 10.5 and 12.0. A world's count follows its size (a famine
is told when a thousand die), and two seeds a side cannot tell these apart. `tests/trade.rs` grows a year of a real
world twice, its markets awake and asleep, and holds that a hungry town that bought food had exactly that much more on
its table (capped), and was less hungry, and one that bought none had no more.

The golden world (seed 3, 40 years at 120 x 68) is a different world under this rule (595 characters where there were
565, 68 towns where there were 69), and its books are stored again with it.
### The market reaches the chronicle (rules 14, 0.14.0)

**The markets said nothing.** Prices rose and fell against their twenty-year norms, wars and blockades shut the roads
and quays the goods came by, and a seat could lose the horses its riders were counted as having, and no line of the
chronicle told any of it. `Market.told` was kept from the start and never written.

**Now the criers tell it** (`criers.rs`, `State::cry`, the last step of `goods_year`), filed under a new kind,
`"trade"` (added at the end of `prose::KINDS`, so the counts of forgotten entries an older world keeps by position stay
true):
- **A price doubles** (a major line): "**Salt doubles in price in Kingsstead.** Marbridge, which sold it salt, has
  little to spare." **A price collapses** (minor): "Salt is cheap in Aldbury now that Edmere sends it." Only in a
  town over 2,000 people or a seat, only for the necessities and strategic goods its own people want (salt, timber,
  iron, horses, mana crystals: the foods are the harvest's to tell, and the goods only a seat wants are the dearth's),
  over twice or under half the town's norm. A town's prices are told once in 20 years; the world tells at most the six
  largest moves of a year that have a cause.
- **No line without a cause.** A rise is told with the first that holds: the town is besieged (the realm named); the
  ports its goods came through are blockaded; the road it bought by is shut by a war (the realm and the years named);
  pirates or a sea beast take over a fifth at a harbour on the way (the sea and the beast named); a calamity (named)
  or raiders have stopped the caravans (`trade_shock`, until now read only by the routes); the seller has fallen; the
  seller has little to spare. A fall is told when a new seller sends the good, when the town has come to make its own,
  or when its seller has more than it can sell. An embargo, fourth in the design's order, is an act no one can lay yet.
  The way a town bought each good by is kept in its market (`Market.way`: the seller, the first town on the way, the
  year; `by_sea`), and is a cause only while it is under twenty years old.
- **A dearth** (major): "No horses reach the court of the Ogggrub Warband at Ogggrub; its riders go unmounted. The road
  from Muggrub has been shut three years by the war with the Grashskar Warband." It begins when a seat meets under a
  quarter of its want of a strategic good the year after its realm was supplied with it (`RealmTrade.supplied`, the
  mask the gates of rules 12 read), and is told in its third year if it still holds, with its cause, never for a good
  the realm holds a deposit of, a realm and good once in thirty years (`Trade.dearths`), one line a year in the world
  (the most populous seat first; a realm's goods that share the cause go in one line).
- **A new source** (minor): "Spices of Zugshagthak cross the Straits of Normar to the markets of Gorburz." A good first
  sold over more than four links to a market that had no seller of it, once for a town and good ever (`Market.far`), the
  farthest one a year; foods and made goods are not told.
- **A road or a sea shut** is never a line of its own: a war's entry ("... declares war on ..." and "... joins the fight
  against ...") ends with the busiest of last year's 128 lanes that a road between the two realms carried ("The road
  that brought wine from Thornwick to Oxton is cut, and 14 others with it."), and a naval battle that blockades a
  realm's ports ends with what no longer comes by sea ("Salt from Dunmere no longer comes by sea to Cormoor"). Each
  lane keeps the towns along its way (`Lane.way`). A siege has no entry when it begins (only "... after a siege." when
  it ends, which `tools/reference_check.py` counts by those last words), so a siege is told as a cause instead.
- `game/src/news.rs`: a price lead is known by " in price in " (`PRICE_LEAD`), weighed as a war and filed under
  "trade"; a new stop, "trade" ("a price doubles in a town"), is off by default. The chronicle's kind filter and colours
  gain "trade".

**Words only.** The criers draw on neither generator and write only the chronicle and their own memory. Twelve seeds at
480 x 270 for 300 years end with the same people (to the last bit), towns, realms, characters, items, town wealth,
realm gold and every market's prices and stocks as under rules 13, and the same count of every other line;
`tests/chronicle.rs` grows one world with its criers quiet (`Trade.quiet`) and one with them speaking and finds the
same world and the same chronicle less the markets' lines.

**How much is told**, twelve seeds at 480 x 270, 300 years, lines a year (the most in any one year):

| Line | Mean of the twelve | Range of the twelve |
|---|---|---|
| A price doubles | 0.12 | 0.05 to 0.18 (most 1 to 5) |
| A price collapses | 0.20 | 0.06 to 0.30 (most 2 to 5) |
| Both, the most in any one year | | 2 to 5, under the six allowed |
| A dearth | 0.53 | 0.41 to 0.68 (most 1) |
| A new source | 0.60 | 0.52 to 0.67 (most 1) |
| A war's entry naming a road cut | 1.18 | 0.95 to 1.37 |
| A battle's entry naming what no longer comes by sea | 0.64 | none (seed 8, no sea trade) to 1.00 |

Tuned from the first draft on the same seeds, which told 3.1 to 4.9 dearths a year (32 in one year) and 1.5 to 1.9 new
sources: half of the falls in a seat's supply end within a year (its buyers leave a seller the year it runs dry and
come back the year after), so a dearth waits two years and needs a cause; and a new source must reach a market that had
none of the good. The chronicle had about 13 major and 66 lines in all a year on seed 1; these add about 0.7 major and
0.9 minor.

Snapshot format 9: `Market.way`, `by_sea` and `far` (a world saved before reads every good as told far, so it does not
announce every far seller at once), `Lane.way` and `Trade.dearths`, all `since 9`, all bounded by the living towns, the
goods, the 128 lanes or thirty years.

### Comforts and materials are supplied (rules 15, 0.15.0)

Measured against rules 13; rules 14 changed only the chronicle's words, so its worlds grow as rules 13's do.

**What a town was supplied with changed nothing but its books.** Since the markets were built every town has sent
for wine, spices, furs and silk, salt, herbs, timber and stone, and `Market.supply` has held the share of its want of
each that it met in the year (what it used, made at home or bought, over what it wanted; 1 where it wanted none). No
rule read it. A town's burghers were as happy, its court as grand, its granary as tight, its sick as many and its
houses as quickly built whether its roads brought it everything or nothing. And `Town.res_wealth` (1.5 a cell of a
"wealth" or "treasury" resource) was read by nothing, while the crown's mine royalties were a tenth of the gold and
silver the realm's cells gave, a count of cells.

**Now** each rule reads a town's share of a good against the world's mean town. A term is a weight times the town's
share less the mean share over the towns the rule visits that year, so the mean town feels nothing, the terms sum to
nought over the world, and only who feels it changes. `State::above_mean` (`trade.rs`) works every one of them out:
over the towns with a market, unweighted where the rule sets a town's or a court's number (a mood, a grandeur), and
weighted by people where it scales something counted in people (a store, the sick, houses). A town without a market,
and every town while the markets sleep, reads as the mean town. No random number is drawn.
- **Comforts** (`populace.rs` `moods_year`): the burghers' mood gains `COMFORT_MOOD` (10) for each share of their
  comforts (wine, spices, furs and silk alike) met above the mean town's, and `WARES_MOOD` (4) for wares. The mood moves
  three tenths of the way a year, so a comfort that stops coming sours a town over a few years. `Town.mood_b` feeds no
  other rule yet: this one is on the record, in the export, and changes nothing else.
- **A court's grandeur** (`court.rs` `court_year`) gains `GRANDEUR_LUXURY` (25) for each share of its seat's want of
  the seven luxuries met above the mean court's (the courts the year keeps, unweighted). The cap at 100 stays, so a
  court already at the cap gains nothing by it. Grandeur feeds the ruler's legitimacy and the court's standing.
- **Salt** (`economy.rs` `town_year`): a granary keeps `0.95 + SALT_KEEP` (0.03) times its town's salt above the mean
  town's, by people, of its store over the year (before the wet takes its part). The plan's salted fish and meat are
  not here: the foods are a year's flow in the markets (they keep nothing), so there is no fish or meat to salt.
- **Herbs** (`populace.rs` `plague_year`): the share of a town that sickens in a pestilence, and so of those who die
  of it, is cut by `HERBS_CURE` (0.2) times its herbs above the mean town's, by people, and raised below it. Who
  catches it, its immunity after and where it spreads are not herbs' to change, so no draw's odds move.
- **Building materials** (`economy.rs` `labour_year`): the housing rate's factor of materials, 1 where the realm holds
  timber, stone or ancient wood and 0.6 where it holds none, gains `BUILD_SUPPLY` (0.4) times the town's timber and
  stone (three to one, as the people want them) above the mean town's, by people. A town of a treeless realm on a
  good timber road builds about as fast as one in the woods, and a town whose roads are cut builds slower.
- **Mine wealth is earned**: `Town.res_wealth` is what the goods of the town's deposits sold to other towns for this
  year, at its own price. `money_year` keeps the world's royalties at what the old rule paid (a tenth of the bullion
  mined by the realms that strike coin) and shares them among those realms by their towns' `res_wealth`, so a realm
  whose mines, quarries and vineyards sell takes them. Where no deposit sold anything it is the old rule. The bullion
  still mints the towns' coin as before; coin moving with trade is a later step.
- No saved state is added (`res_wealth` was saved already), so the snapshot format stays 8.

**What moved.** Twelve seeds at 300 years, medians, rules 13 then 15, with in brackets the same twelve under the two
harmless nudges (one town's people a part in a billion more, another's a part in a billion less):

| Measure | Rules 13 | Rules 15 |
|---|---|---|
| Growth, % a year | 0.473 (0.468; 0.478) | 0.495 (0.471; 0.512) |
| Food per head | 1.036 (1.019; 1.035) | 1.028 (0.996; 1.005) |
| Clergy, % of people | 1.28 (1.32; 1.26) | 1.24 (1.21; 1.30) |
| People in towns over 10,000, % | 6.1 (4.6; 4.7) | 2.0 (5.8; 4.9) |
| Risings a century | 5.2 (4.3; 3.7) | 5.8 (5.0; 5.5) |
| Court grandeur, mean | 61.4 (51.3; 59.1) | 56.9 (56.0; 64.8) |
| Peasants' mood | 12.3 (12.7; 12.7) | 13.3 (12.0; 11.9) |
| Burghers' mood | 16.1 (16.0; 16.3) | 16.7 (16.1; 16.1) |
| Rulers' legitimacy (the nobles' view) | 75.3 (76.0; 75.2) | 76.3 (75.5; 75.3) |
| Houses built a year, per head | 0.0207 (0.0209; 0.0209) | 0.0210 (0.0210; 0.0209) |
| Mine royalties a year, the world, gold | 0.44 (0.31; 0.47) | 0.58 (0.55; 0.52) |
| Realms paid royalties in a year | 3.8 (4.5; 4.1) | 14.2 (13.4; 14.0) |
| Share of the year's royalties to the realm paid most | 0.43 (0.44; 0.53) | 0.31 (0.33; 0.30) |

Every band stays inside what the nudges move among themselves; growth leans up (nine seeds of twelve, about one and
three quarter standard errors) without leaving it. The world's royalties are the old rule's to a part in 10^12 in
every year of every rules 15 world, so their median's move is the worlds' own (one world's yearly royalties run from
0.09 to 1.3 gold under either rules); what the rule moved is who is paid: about fourteen realms a year where four were,
and the realm paid most takes under a third where it took near half. How far a term moves a town (its spread across
the towns, a standard deviation): the burghers' mood 2.1 for comforts and 0.3 for wares; a court's grandeur about 1
(the seats are much alike, near an eighth of their want of luxuries met); a granary's keep 0.012; the share that
sickens 3.5%; the building factor 0.10. The largest world mean of any term in any year of the 36 runs was 2e-14 of a
mood point. At 1,000 years, risings a century for seed 1 were 63, 76, 70, 21, 10, 56 and 49 under rules 13 (plain and
six nudges) and 20, 41, 55, 31, 29, 54 and 19 under 14; for seed 2, 66, 48, 44, 62, 57, 80 and 41 then 54, 54, 52, 76,
50, 74 and 44. A long world's risings swing by a factor of seven with a part in a billion, and these sit inside it.
`tests/trade.rs` sets a real world's moods twice, reading the markets and with them asleep, and holds that a town
supplied with comforts above the mean is happier by exactly the term, one below it less happy, and that the terms,
and every other share a rule of comfort reads, sum to nought over the world.

The golden world (seed 3, 40 years at 120 x 68) is a different world under this rule (543 characters where there were
595, 74 towns where there were 68), and its books are stored again with it: read beside the rules 13 books, every book
but the tracked list changes because the history does, the tables are whole and no number is out of its place. No
court is kept in that small world in 40 years, so the realms book shows none.
### Merchant houses and trade leagues (rules 16, 0.16.0)

Drafted and measured against rules 14, beside comforts and materials (rules 15), which landed first; the bounds and
the tests below run on the rules 16 tree.

**Merchants had no families and ports had no allies.** Since rules 10 a merchant has been paid from the dealers'
tenth of the town they live in, but a merchant taken up from nothing has no house and never marries, so a merchant
family was one person and their fortune died with them; the crown's credit knew nothing of them, and a forced loan
took from the towns' coin alone. The ports of a sea traded with each other on the same terms as with anyone.

**Merchant houses** (`crafts.rs`; no new kind of thing, a house is a `House`):
- A family (a house, or a houseless merchant alone) **holds a market** when its merchants there have half the
  merchants' Mercantile skill (so take at least half the merchants' share of its tenth) and the market's tenth is
  three times the world's mean (`HOLDS`, `BUSY_MARKET`). `Trade.houses` keeps the families holding one and the year
  they began; a family that holds none is dropped. Its income is unchanged: it follows the goods through the towns
  its merchants live in, so a house with merchants in three busy towns earns on all three.
- Twenty years unbroken (`RISES_AFTER`) and it **rises**, once a house, one a year in the world, told by the criers:
  "**The Azgob Blood is master of the mana crystal trade in Grashthak.** Its factors trade in Gornar and Durzthak as
  well." A houseless merchant founds a house as they rise, named for them or their market (no draw). `House.merchant`
  keeps the year and the market.
- While it holds a market it is **great**: the lenders of its realm's crown carry a quarter more for each (two at
  most: `credit_line` and `money_year`'s line), and a merchant the realm takes up from nothing is born into it, its
  factor (only the house id given to `make_character` changes; no draw moves). The **fall** is automatic: a house that
  no longer holds a busy market lends and gathers factors no more.
- A **forced loan robs it first** (`crisis`, `rob_great_houses`): its merchants in the realm lose half their purses,
  the line names it ("seizes 1,234 gold from the merchants and guilds, House Varn first, against promises no one
  believes"), and its twenty years begin again.

**Trade leagues** (`trade.rs` `leagues_year`, after the markets' year; no draw):
- A port's sea freight is smoothed over ten years (`Market.busy`) and each sea's five busiest are marked
  (`Market.top`). A league **rises** on a sea with none (and none ended there within thirty years) when three or more
  ports of two realms or more have been among the five thirty years and none of their realms is at war with another.
  At most one a sea; `Trade.leagues` keeps the living and the last 64 that ended. Ports thirty years among the busiest
  join later, twelve at most.
- It **does**: no toll between members. A road between two members tolls nothing, and each living league is a place of
  its own in the routes, its waters, joined only to its members' quays, with their carriage and risk but no toll or
  dues, so loads between members cross untaxed while loads from anyone else still pay at the quay. A league's quay
  shares its port's harbour room, so a league adds no ships. Members' harbours lose half what pirates and sea beasts
  take (convoys). Its seat is the member with the most passing through it, and its town page has a LEAGUE section.
- It **bites**: when a member's crown took a forced loan the year before (`State.stats_forced`, which `crisis` writes
  only when coin was taken; `last_forced` is set even when nothing was, so the design's one-line memory in `crisis`
  was not needed), or a realm with a port on the sea that is no member begins to protect its trade, it shuts that
  realm's harbours on its sea for five years and puts its ports out, told once: "**The Compact of Marhalwick shuts
  the harbours of the Kingdom of Marwelhaven**, whose crown has seized its merchants' gold: no ship of the league will
  put in on the Gulf of Norheim Isle for five years. Marwelhaven is put out of the league." This is the only embargo
  the world lays by itself; one grudge at a time, and walls already answered are not answered again while they stand
  (a league remembers a walled realm while its ports are shut).
- It **ends** under three members, told once with the cause of the last departure: a member town fell or left the
  sea's ports, a war between two members' realms (the side with fewer members leaves), a robbing crown's ports put
  out, or its freight fell under a tenth of the sea's busiest port's.
- Snapshot format 10: `League`, `Trade.leagues`, `Trade.houses`, `Market.busy`, `Market.top`, `House.merchant`, all
  `since 10`, bounded by the seas, the busy markets and the 64 ended.

**What moved.** Twelve seeds at 300 years, medians, rules 14 without and with houses and leagues, with in brackets the same twelve under the two
harmless nudges (one town's people a part in a billion more, another's a part in a billion less):

| Measure | Rules 14 | Rules 14 with houses and leagues |
|---|---|---|
| Growth, % a year | 0.473 (0.468; 0.478) | 0.492 (0.465; 0.487) |
| Food per head | 1.036 (1.019; 1.035) | 1.026 (1.020; 1.028) |
| Clergy, % of people | 1.28 (1.32; 1.26) | 1.29 (1.25; 1.32) |
| People in towns over 10,000, % | 6.1 (4.6; 4.7) | 5.9 (5.3; 4.5) |
| Richest merchant family's share of merchant gold, mean of the decades | 0.235 (0.231; 0.243) | 0.250 (0.244; 0.235) |
| Forced loans a century | 1.34 (1.83; 1.67) | 1.33 (1.17; 1.50) |
| Bankruptcies a century | 0 (0.17; 0.67) | 0 (0.33; 0) |
| Leagues alive, mean of the years | none | 0.45 (0.34; 0.40) |
| Leagues founded, ended, embargoes laid, in 300 years | none | 4.5, 3.5, 3.0 (4.5, 3.0, 2.0; 5.0, 3.5, 3.0) |
| Merchant houses risen | none | 5.0 (5.0; 4.5) |

Every band stays inside what the nudges move among themselves. Sea trade starts late (on seed 1 no quay ships before
year 250), so at 300 years leagues are young. Seeds 1 and 2 at 1,000 years, each plain and under ten nudges: 24 to
56 leagues founded and nearly as many ended, 12 to 57 embargoes, 9 to 20 houses risen, never two living leagues on
one sea and never more than 56 in the list. Leagues are short-lived (most end in a war between two members' realms,
then a robbing crown's expulsion). The same eleven worlds a seed without and with them read alike at 1,000 years:
growth 0.245 and 0.249 against 0.233 and 0.232 (medians; rules 14 ranges from 0.146), forced loans a century 11.4
and 13.2 against 11.8 and 11.0, bankruptcies 1.7 and 1.6 against 1.5 and 1.3.

The golden world (seed 3, 40 years at 120 x 68) has no sea trade and no house rises in forty years: the same world,
stored again under the new version. Of its books only `trade.md` changed, by its two new sections.

### Lots and god acts (rules 17, 0.17.0)

**Singular things never crossed a border, and the gods could not touch a market.** An item stayed in the market of
the realm that made it, soulstones and monster parts were found at home or not at all, and books spread only by their
own copying. A god could start a war or a famine but could not shut a road, forbid two realms their trade, flood a
market or blight a land's making.

**The lots** (`Trade.lots`, cleared each market year; one table in `trade.md`):
- Each realm keeps its three largest **partners** by the worth of what its towns sold to and bought from theirs that
  year (`RealmTrade.top`, ties by realm id). `lot_sellers` gives the partners that stand, are under no embargo with it,
  and have sent it no lot of that kind, nor taken one from it, this year: **one lot of a kind between two realms a
  year at most**.
- **Items** (`crafts.rs` `market`, `buy_abroad`): a buyer who finds nothing at home looks in its partners' markets and
  takes the best it can pay for at the item's value and the tariff (none without Coinage, 3%, 10% when its realm
  protects its trade). The maker and enchanter are paid as at home; the tariff goes to the buyer's crown as customs.
- **Soulstones** (`buy_soulstone`, before an enchanter works): an enchanter of the second tier or above with no stone
  has its crown buy one from a partner holding two or more, at 50 gold times three to the tier, crown to crown.
- **Monster parts** (`monsters.rs` `buy_part`, in the scribes' year): a crown whose scribes need hide, ash, horn or
  scale at the third tier or above and hold under a fifth of a measure buys one measure from a partner holding more than
  two, at the soulstone price of the part's tier.
- **Books** (`works.rs` `books_abroad`, after the art year): along the year's 128 busiest lanes, busiest first, one
  treatise, chronicle or epic with fewer than 40 copies is copied into the other realm's town at the end of a lane
  when the realms are partners; a town with a School or an Arcane College always takes it, any other one time in
  three (`prose::pick`, a fixed hash), the best book first.
- **No new random draw.** Every choice is by worth, quality, id or the fixed hash.
- **The criers tell only Legendary items** (rarity four and up), one a year at most, as minor lines unless the item
  is a Relic or above: "Merchants carry a legendary steel longsword bearing two Lesser Flame enchantments from the
  forges of Narbad to Grimak, where Under-King Dwain I buys it for 3,053 gold." / "A suit of legendary steel plate
  bearing Lesser Warding and Lesser Vigor enchantments, forged in Aldton, is sold in Aldstead."

**Four god acts** (`godmode.rs`, the god screen's fourth row of buttons, its town, good and sea lists):
- `embargo {realm, on, years}` (ten years if none): no road between the two realms is open, no buyer of one takes from a
  seller of the other by any way, the great grain market buys nothing across it, and no lot passes. A second embargo
  between the same two replaces the first. `on` is a realm only for this act; elsewhere it is still a yes or no.
- `close_road {town, years}` (five years if none): every road and quay of the town is shut (`Trade.closed`, read by `routes_on`), so it
  neither sells nor buys, and the great grain market passes it by.
- `glut {town, good, loads}`: the loads appear in the town's market at once and are booked in `Trade.given`, then as
  the next market year's `Trade.gift`, so the conservation identity reads made + gift = used + spoiled + lost +
  dropped + change in what is held.
- `blight {good, lid or sea, years}` (five years if none): every town on the landmass, or on the sea's shores, makes half as much of the
  good each season. The cut is on each season's making, not on `make` itself: `make` also sets the stock a town keeps,
  and halving it made a town already holding that much make nothing at all (an early draft cut the world's timber
  from 3,399 to 1,532 a year with one landmass blighted).
- All four are checked by `check_ids` and `check_numbers` (`loads` 0 to a billion, `sea` one of the map's seas), refuse
  dead towns, fallen realms, unknown goods and a blight with neither or both places, are recorded for replay like
  every act, and end at their last year. The criers name the gods when a price doubles behind a shut road or an
  embargo: "The gods forbid all trade between A and B." / "The gods have shut the roads of X."

Snapshot format 11: `Lot`, `Blight`, `RealmTrade.top`, `Trade.blights`, `Trade.lots`, `Trade.given`, `Trade.gift`,
all `since 11`; bounded by the realms, one lot of a kind a pair a year, and one blight per good and place.

**On a real world** (seed 7, 480 x 270, year 200; each act on one copy of the world and not on another):
- `close_road` on Thorthorforge (sold 148 to 221 loads of salt in each of the five years before, to 51 towns): it sold
  none in each shut year against 165 to 220 open; its buyers' salt rose to 1.52 times the open price in the first year
  (dearer in 43 of 51), 2.68 times by the fifth (51 of 51), their want met 0% against 73% to 85%. No price line named
  the closing: none of the four towns of note among the buyers saw its price double against its norm.
- `embargo` between the Horde of Durzskar and its largest partner (32 purchases between them the year before):
  0 in each of six years against 4, 7 and 11 in the first three open. A purchase counts by the realms the two towns
  stood in when the markets ran; a town conquered later in the year is not a crossing.
- `glut` of 1,000 loads of salt in Durzskar: 5.46 gold a thousand loads a year on against 8.48 without; the books
  balance to 2.2e-16.
- `blight` on Aelreach (276 of 439 markets), five years: the world made 2,378 timber against 3,399 in the first year,
  the land's stock fell from 7,151 to 4,580 against 7,146 open, and its price rose 6% by the fifth year. Timber sat
  near its floor with two years' making in store, so a blight shows first in the stock. Salt on the same land: 12%
  dearer by the fifth year.

**What moved.** Twelve seeds at 300 years, medians, rules 16 and 17, with in brackets the same twelve under the two
harmless nudges:

| Measure | Rules 16 | Rules 17 |
|---|---|---|
| Growth, % a year | 0.473 (0.440; 0.452) | 0.500 (0.480; 0.503) |
| Food per head | 1.005 (1.009; 1.026) | 1.046 (1.024; 1.020) |
| Clergy, % of people | 1.24 (1.26; 1.32) | 1.23 (1.20; 1.29) |
| People in towns over 10,000, % | 4.9 (4.1; 4.6) | 4.0 (4.6; 4.9) |
| Item lots in 300 years | none | 452 (475; 427) |
| Soulstones, monster parts, books | none | 1.5, 10, 37 (2, 13, 26; 3, 14, 3.5) |
| Legendary lines in 300 years | none | 2 (2.5; 1.5); 32 in the busiest world |
| Most lots of one kind between one pair in a year | none | 1 in every world |

Every median stays inside the rules 16 ranges. Growth is the one measure that moved in one direction: paired by seed
and nudge it rose in 27 of 36 worlds, by 0.05 points at the median, against a nudge-to-nudge difference of 0.044. The
same 36 worlds without item lots (stones, parts and books still moving) grow as rules 16 did (pooled median 0.458,
higher in 16 and lower in 20), so the lift is the items bought abroad; it stays inside the 0.37 to 0.57 historical
band. The markets' share of a year (`tests/budget.rs`): thirty years cost 113.0 ms with the markets and 97.0 ms
without, 16.5%.

The golden world (seed 3, 40 years at 120 x 68) moves one item abroad in its fortieth year, so only the fingerprint's
last hash changed. Of its books `trade.md` gained its two sections ("The lots of year 40": the Balheim Clans to the
Chiefdom of Durkar, a Legendary Bronze Plate for 260 gold), and legends, minds and society tell the world the item
changed.

### Plague along the lanes (rules 18, 0.18.0)

**A sickness went by distance, not by where people went.** Each sick town met every town within 12 cells and every
port within 45 cells of a sick port, whatever passed between them. Busy market towns were struck less often than quiet
ones (2.35 against 2.71 a century at year 1,000) and towns with few roads were struck most (3.42).

**The ways** (`trade::Ways`, kept in `Scratch.ways` outside the snapshot, stamped with its year): `goods_year` already
walks each sale's path; it now adds up the loads carried on each road and records a sea leg from the last town before
the sea to the first after it. `ways_of` builds the year's contacts between living towns once a year, after the
markets and before the plague in the same year, so a world read between years finds them made afresh:
- a road counts if its towns are under `NEAR` (12) cells apart or if trade carried anything on it; its neighbour weight
  is 1 when open and a half when shut by war or siege;
- a sea leg counts for each pair of ports a ship sailed between that year;
- a town the gods have shut (`Trade.closed`) has no road and no quay, and a blockaded harbour sails no ship.
With the markets asleep, `ways_now` gives the roads with no trade on them.

**`plague_year`:** each sick town draws once per contact, in a fixed order (by the other town's place, roads before sea
legs), with chance `spread x attack x way`: on a road `near + BY_ROAD x loads / (loads + ROAD_HALF)`, on a sea leg
`BY_SEA x loads / (loads + SEA_HALF)`. `ROAD_HALF` is 8 bulk loads (about the median on a used road), `SEA_HALF` 1, `BY_ROAD`
3 and `BY_SEA` 4. The 45-cell port rule is gone, and so is the scan of every town for each sick one. Sea legs are summed
after a stable sort, so the loads between two ports always add in the same order. A great pestilence's first landing on
a new landmass is told once: "X comes ashore at Y on Z, carried by ship from W."

**What moved.** Twelve seeds at 480 x 270 for 1,000 years, medians, plain and the two harmless nudges, the rule against
rules 16 (the step was drafted before rules 17 landed; the lots do not touch the plague):

| Measure | Before | Plague along the lanes |
|---|---|---|
| Great pestilence deaths, % (band 35 to 55) | 44.9 / 45.7 / 44.1 | 44.7 / 44.5 / 46.3 |
| First return (10 to 20) | 17.1 / 12.7 / 15.8 | 13.6 / 15.1 / 12.7 |
| Second return (10 to 15) | 11.9 / 13.2 / 11.0 | 11.4 / 10.2 / 10.2 |
| Later returns (5 to 10) | 6.95 / 6.6 / 6.85 | 6.4 / 6.2 / 5.95 |
| Growth, % a year | 0.232 / 0.239 / 0.223 | 0.241 / 0.234 / 0.237 |
| Urban, % | 9.35 / 7.27 / 9.63 | 9.30 / 8.38 / 8.02 |
| Food per head | 1.03 / 1.02 / 1.03 | 1.04 / 1.03 / 1.02 |
| Struck a century: busiest quarter / quieter half | 2.35 / 2.71 | 2.09 / 1.70 |
| Struck a century: 6 or more roads / 0 to 2 | 2.26 / 3.42 | 1.92 / 1.25 |
| Years to first strike: port / inland | 8.0 / 11.0 | 9.05 / 11.9 |

The four bands, growth, urban share and food stay inside the nudges' spread. New infections: 64% along a trade road,
17% by a sea leg, 19% between neighbours. Busy market towns are now struck more often than quiet ones, and towns with
few roads least. Ports are still struck sooner than inland towns; their lead in how often is smaller, because they no
longer meet some ten ports each within 45 cells late in a world, and small outbreaks late in a world reach fewer towns
(3.75 against 6.95) for the same reason. Busy towns are **not** reached sooner, by years to first strike or by cells
from the source a year: for a great pestilence `spread x attack x way` is one or more on nearly every road, so it
crosses every road each year whatever the trade carried.

Checked again on rules 17 at 300 years (12 seeds, plain and both nudges, medians rules 17 then rules 18): growth 0.501 /
0.480 / 0.503 and 0.460 / 0.498 / 0.478, food per head 1.046 / 1.024 / 1.020 and 1.041 / 1.028 / 1.010, clergy 1.22 /
1.20 / 1.29% and 1.28 / 1.31 / 1.37%, urban 4.03 / 4.59 / 4.87% and 6.01 / 5.00 / 4.46%. Paired by seed and nudge, none
moves one way: rules 18 is higher in 14 of 36 worlds for growth, 22 for clergy, 17 for urban share and 17 for food.

**Found on the way.** `raise_dead` set a person alive but left them off the living list when they had died long
enough ago to be dropped from it: `rebuild_living` adds back only those entered after the last of the living. They
walked again but were never aged, fed or counted, and the acts walker in `tests/world.rs` caught it once rules 18's
world led it to raise such a person. The act now puts them back in id order (`tests/acts.rs`
`the_raised_dead_are_counted_among_the_living`). Four tests rested on one seed's history and were moved off it: the
shut-road test shuts the salt town that sold most to others, the lots test searches on to the worlds that carry a book
abroad, the sea test looks for the first world whose ships cross the sea, and the chronicle test knows all three forms
of an item bought abroad (two had never appeared in its worlds) and holds them to one a year.

Built in Rust only; the Python twin keeps the old spread. No snapshot field was added. The golden world (seed 3, 40
years at 120 x 68) meets no great pestilence, but a draw per contact in place of a draw per town in reach changes the
world's random stream wherever a sickness spreads, so the fingerprint and every book but `tracked.md` changed.

### Coin moves with trade (rules 19, 0.19.0)

Drafted against rules 15, then ported onto rules 16 (merchant houses and trade leagues), and then onto rules 18
(lots and the gods' market acts, and plague along the lanes), which landed first. The measures below were taken against
rules 16; "On rules 18" at the end of this section measures it again against the rules it now follows.

**Coin did not move with trade.** A town's coin (`Town.coin`, nothing until its realm struck coin) was minted from the
gold and silver of its land, wore away slowly, and was taken by forced loans, defaults and dragons. Trade touched it
only through a stand-in: each year `money_year` added a tenth of the realm's balance of trade to its ports' coin, and
never took a port below nought. The tolls a crown took in on loads entering its towns were paid by no one, a town
bought all it lacked whatever it held, and under fixed gold prices trade's share of town income fell to about 3% by
year 1,000.

**Every coin a trade moves now comes from someone and goes to someone** (`trade.rs` `goods_year`):
- a town of a realm that strikes coin pays the seller its asking price for each load sent (a load lost on the way is
  paid for), whoever the seller is, and pays each toll on the way, a share of that worth, to the crown of the town the
  load enters, which takes it in as "customs" (`stewardship.rs` `trade_year`), even if that crown has lapsed since;
- a town of a realm without Coinage barters: it pays in kind, as every town did before, so no coin moves for what it
  buys and it pays no toll (its roads already carried half as much, `routes`). A seller with coin is paid nothing
  for what it sells to it; a barter town that sells to a coined town takes the coin;
- the carriage, the dealers' tenth and the trade gain are paid as before, in wealth, purses and income reckoned from
  the market's books;
- a great market town (`economy.rs` `great_markets`) of a realm with coin pays its sellers for their grain out of
  what its purse holds after the year's market, each seller the same share of its grain's worth; what it cannot pay
  for still comes to it, so the grain a city lives on is not cut. One that barters pays in kind.

So the towns' coin and the crowns' gold change, between them, by nothing in a market year, and `money_year` loses the
stand-in. `Market.tolls` keeps what a town paid in tolls, `Market.short` what it would have bought in the year's last
season but could not pay for, and `Market.coin` the coin it took in less what it paid out.

**A town with coin spends what it has, and more when it has more.**
- It may spend its coin and `CREDIT` (a quarter) of last year's income on credit: its coin may fall to minus a quarter
  of its income and no lower (`trade::coin_purse`), and what it sells as the year goes on it may spend at once. Each
  season it keeps back what it reckons its grain, fish, meat and salt will cost (released good by good as each is
  bought), so a poor town buys bread before silk.
- Coin it holds beyond `HOARD` (a quarter) of its income raises its want of every good that is not a necessity by
  `SPEND` (a tenth) of that coin, by what it wants of each at its own prices, at most `SPEND_MOST` (four) times its
  ordinary want again (`trade::spending`): a town that sells buys back.
- A realm's first coin seeds each of its towns with a quarter of its real income, as before, now on top of any coin its
  traders took in while it bartered. Coin held wears; a debt does not.

**Barter is held to no purse, by measure.** The first draft held a town that barters to what it had sold and what its
goods were worth. Before Coinage the world's coin sums to nought, so such a purse says only who owes whom, and it
starved the market: on twelve worlds at 300 years trade fell from 224 gold a year to 37.5, and 82% to 85% of what towns
wanted went unpaid.

**The crowns pay coin back, and debts ease** (`stewardship.rs` `State::coin_round`, run at the head of
`settle_books` on the year's books). With coin moving and nothing else, a town at its credit floor climbs off only by
selling, and the spending term moves what the holders buy, not who can pay: on this tree 47% to 55% of what coined
towns wanted went unpaid, trade a year fell outside rules 16's spread and seed 2's share of income at 1,000 years fell
to 1.6% to 2.2%. Now, for each realm that strikes coin:
- `PAID_IN` (a tenth) of what its crown spent at home in the year (`HOME_SPENDING`: army upkeep, regiments, muster,
  court, decisions, buildings and their upkeep, poor relief, great works and monuments) is paid into its towns' coin
  by their people: wages and works are paid where people live, so coin reaches towns that sell nothing. Interest,
  tribute and patronage go to lenders, other crowns and named people and stay out of it;
- `TAKEN` (a fifth) of its taxes is taken in coin from its towns that hold coin, by what each holds, at most
  `TAKEN_MOST` (three tenths) of it, so coin paid in is coin taken back and the round stays near balanced;
- then each town's debt for goods that is left eases by `EASE` (a quarter) a year, written off: its sellers were paid
  in full when it bought, so no one is owed it.

The crown's gold is not touched (its books already hold the taxes and the spending). The three parts are kept over the
world's life in `State::coin_books`, so minted coin, plus coin paid in, less coin taken in, plus debts written off,
less wear, tolls, forced loans and defaults, is what the towns hold. Paying in alone piled coin up: at a quarter of home
spending, seed 1 held 228,283 in circulation at 1,000 years against 3,291. Easing a tenth of a debt a year left a third
unpaid; with the spending term at a half trade overshot, and with it off seed 2's long-run share fell short.

`Market.tolls`, `Market.short`, `Market.coin` and `State::coin_books` are saved (`since 12`), so the snapshot format
is 12 (rules 17's lots took 11 while this step was being drafted).

**What moved, against rules 16.** Twelve seeds at 300 years (480 x 270), medians, rules 16 without coin and then with
it, with in brackets the same twelve under the two harmless nudges:

| Measure | Rules 16 | Rules 16 with coin |
|---|---|---|
| Trade a year, gold, over the run | 215.4 (209.6; 220.8) | 226.8 (221.3; 219.6) |
| Trade at year 300 | 279 (308; 281) | 334 (301; 304) |
| Trade's share of town income at year 100, % | 5.17 (5.00; 5.22) | the same |
| The same at year 300, % | 5.16 (5.36; 5.28) | 5.10 (5.63; 5.09) |
| Share of what coined towns would buy that they could not pay for | none | 12% (17%; 21%) |
| Gold in circulation (towns' coin and crowns' gold) | 10,980 (6,519; 6,741) | 14,550 (9,922; 10,250) |
| Towns' coin at year 300 | 1,736 (1,454; 1,043) | 4,428 (2,900; 3,478) |
| Richest town's share of the coin held | 0.05 (0.05; 0.05) | 0.12 (0.16; 0.15) |
| Coin round a year: paid in, taken in, written off | none | 26, 31, 21 (21, 25, 13; 26, 23, 14) |
| Forced loans a century | 3.0 (2.8; 2.2) | 3.0 (1.8; 2.3) |
| Bankruptcies a century | 0.33 (0.33; 0.33) | 0.33 (0.33; 0.67) |
| Customs a year | 4.3 (3.0; 2.4) | 3.2 (2.2; 2.5) |
| Growth, % a year | 0.473 (0.440; 0.452) | 0.480 (0.458; 0.482) |
| Food per head | 1.005 (1.009; 1.026) | 1.040 (1.038; 1.024) |
| Clergy, % of people | 1.24 (1.26; 1.32) | 1.24 (1.20; 1.29) |
| People in towns over 10,000, % | 4.9 (4.1; 4.6) | 4.0 (5.6; 5.2) |

Every band but two stays inside what the nudges move among themselves: the towns hold more of the coin (the crowns
correspondingly less, so circulation is inside), and the richest town holds a larger share of it at 300 years. Trade a
year is inside by one nudge only. Seeds 1 and 2 at 1,000 years, plain (nudge 1; nudge 2), trade's share of town income
at year 1,000: seed 1 1.83% (2.59%; 3.22%) under rules 16 and 3.62% (3.09%; 2.78%) with coin; seed 2 2.94% (4.55%;
3.95%) and 3.86% (3.64%; 3.22%), inside rules 16's spread with a lower median. Seed 1's share at year 100 is 4.57%
under both, at year 300 4.08% (6.26%; 3.68%) and 7.22% (5.39%; 4.64%). At 1,000 years 15% to 26% of what coined towns
want goes unpaid, the richest town holds 2% to 7% of the coin, and circulation is 1,009 to 6,453 against 3,291 to 7,380.

The golden world (seed 3, 40 years at 120 x 68) strikes no coin in forty years: the same world and the same books,
stored again under the new version. The coin round reads the year's books once and walks each coined realm's towns,
so it costs nothing measurable.

**The market budget reads seven worlds.** `budget.rs` weighed the markets against the rest of the year on seed 3
alone, and under rules 19 seed 3 read 22% to 31% (budget 22%) where rules 18 read 13% to 17%. The cost is the world's,
not the code's: on rules 18's seed 3 at year 200, thirty years of rules 19's markets cost 11 ms of processor time, as
rules 18's do, and on rules 19's own seed 3 they cost 17 ms. Across seeds the markets' share moves both ways (rules
18's seed 7 reads 24% to 31%). The test now sums the markets and the rest of the year over seeds 1 to 7: four runs of
each by turns read 15.5% to 16.5% under rules 18 and 16.2% to 17.9% under rules 19. With 0.18.2's cost pass, which
made the rest of the year cheaper, the seven seeds read 19.9% to 21.5% on rules 18 and 20.4% to 21.0% on rules 19, so
the budget is 28%, as that pass set it.
The sum costs about ten seconds. The great market's coin was paid by a scan of every grain move for each market town;
it now takes each town's moves at once, in the same order, so nothing moves by a bit.

**On rules 18.** Ported onto rules 18, the same twelve seeds at 300 years (480 x 270) were grown again under both
rules. Medians plain / nudge 1 / nudge 2, and in how many of the 36 worlds rules 19 reads higher than its twin:

| Measure | Rules 18 | Rules 19 | Higher in |
|---|---|---|---|
| Trade a year, gold, over the run | 183.2 / 194.2 / 213.6 | 211.0 / 184.2 / 204.1 | 20 of 36 |
| Trade at year 300 | 272 / 334 / 359 | 309 / 315 / 290 | 19 of 36 |
| Trade's share of town income at year 100, % | 4.37 / 4.53 / 4.67 | 4.64 / 4.82 / 4.94 | 3 of 36, 33 the same |
| The same at year 300, % | 4.78 / 5.92 / 5.81 | 5.05 / 5.19 / 4.80 | 15 of 36 |
| Share of what coined towns would buy that they could not pay for | none | 13% / 15% / 16% | |
| Gold in circulation (towns' coin and crowns' gold) | 3,472 / 6,268 / 4,538 | 7,922 / 7,493 / 6,270 | 28 of 36 |
| Towns' coin at year 300 | 1,086 / 1,536 / 1,106 | 3,736 / 3,272 / 3,018 | 31 of 36 |
| Richest town's share of the coin held | 0.046 / 0.043 / 0.046 | 0.107 / 0.165 / 0.108 | 30 of 36 |
| Forced loans a century | 1.2 / 1.8 / 1.8 | 2.0 / 2.5 / 1.5 | 15 of 36 |
| Bankruptcies a century | 0.17 / 0.33 / 0.17 | 0 / 0.5 / 0.17 | 11 of 36 |
| Customs a year | 4.7 / 6.2 / 5.6 | 6.1 / 7.6 / 4.7 | 15 of 36 |
| Growth, % a year | 0.460 / 0.498 / 0.478 | 0.504 / 0.413 / 0.469 | 16 of 36 |
| Food per head | 1.041 / 1.028 / 1.010 | 1.031 / 1.023 / 1.044 | 17 of 36 |
| Clergy, % of people | 1.28 / 1.32 / 1.37 | 1.27 / 1.34 / 1.24 | 20 of 36 |
| People in towns over 10,000, % | 6.0 / 5.0 / 4.5 | 4.2 / 0 / 5.3 | 13 of 36, 5 the same |

Trade a year and at year 300 stay inside rules 18's spread, and a seventh of what coined towns want goes unpaid. The
towns' coin and the richest town's share of it lie above, as they did against rules 16: coin now stays with the towns
that sell. Gold in circulation lies above too, by 2 gold on nudge 2 (6,270 against 6,268); rules 18 holds less of it
than rules 16 did, so the same coin round reads higher against it. The share of people in great towns is inside but
lumpy: 15 of the 36 worlds have no town over 10,000 at year 300 under rules 19, against 10 under rules 18.

Seeds 1 and 2 at 1,000 years, plain / nudge 1 / nudge 2:

| Measure | Seed 1, rules 18 | Seed 1, rules 19 | Seed 2, rules 18 | Seed 2, rules 19 |
|---|---|---|---|---|
| Trade's share of town income at year 1,000, % | 3.85 / 1.79 / 3.81 | 2.27 / 1.52 / 3.02 | 3.24 / 3.01 / 3.01 | 3.67 / 2.37 / 4.28 |
| Trade a year, gold, over the run | 237 / 328 / 280 | 298 / 283 / 273 | 348 / 267 / 317 | 270 / 246 / 347 |
| Gold in circulation | 8,893 / 10,430 / 9,986 | 3,517 / 8,791 / 4,327 | 8,261 / 4,518 / 12,700 | 4,724 / 4,465 / 4,145 |
| Forced loans a century | 20.2 / 12.5 / 6.9 | 16.9 / 17.4 / 10.0 | 7.6 / 18.0 / 14.7 | 24.7 / 18.1 / 23.4 |
| Share of what coined towns want that goes unpaid | none | 19% / 28% / 29% | none | 22% / 21% / 16% |
| Towns in debt for goods | none | 69 / 71 / 130 | none | 92 / 106 / 124 |

Seed 2's share at 1,000 years is above rules 18's (median 3.67% against 3.01%). Seed 1's is below it (2.27% against
3.81%), inside the spread only because rules 18's nudge 1 reads 1.79%. That is the one measure of this step's bar it
misses on rules 18; against rules 16 it met it.

### Prices read unmet want (rules 20, 0.20.0)

**A price read only what a market held at the year's end.** `goods_year` priced each good on `c = (stock + want *
season) / (cover * demand)`. A town that uses everything it gets ends the year holding nothing, whether it got all its
want, seven tenths of it or none, so a buyer cut off from salt read the same `c` as a fed one and its price crept to
the base and stopped there: seed 7 at 480 x 270, the largest town fed with salt at year 200 cut off by the gods, went
from 0.20 of the base to 0.99 in twelve years and no further. A seller swamped by more buyers than it could serve read
only its stock and what was asked of it, filled or not. So nothing beyond a shut road grew dearer once its buyers ate
what they bought: under rules 19 `a_shut_road_raises_the_price_beyond_it` had to move from seed 7 to seed 5.

**Now a price also reads the share of what was meant to be used of a market that went without** (`trade.rs`
`SHORT_READ`). For each town and good the market knows what its people meant to use at the price they faced (`thrift`
of their want, the year's `rate`) and what they used. What they meant to use and did not, for any reason (no seller
heard of, none to spare, no room on the road, no coin, lost on the way), is the town's own unmet want. A seller is
also charged the unmet want of the towns that sent to it, but only of those it had too little to spare for in some
season of the year (`Work.dry`): a buyer short of coin or of road room is not short of the seller's goods, and a seller
priced up for its buyers' poverty would ask more of them for it. Each market's shortage is its own unmet want and its
dry buyers' over what it and all its buyers meant to use, between nought and one, and its price reads
`curve(c * (1 - SHORT_READ * shortage))`, with `SHORT_READ` a quarter. A town wholly cut off from a necessity it buys
reads three quarters of its cover, about twice the base (2.05 times); a comfort a quarter dearer.

It cannot run away. The shortage is a share of this year's flows, the curve is held between a tenth and 9.9 times the
base (a fifth and five times for a comfort), and the price still moves a third of the way to it a year. Every loop
through a seller closes: a dear seller's mine digs harder (`lift`, at most twice) and its buyers fill less cover and use
less (`cover_at`, `thrift`), and what its buyers lack for coin or road room is never its own. A short buyer's dear price
reaches only its own spending of spare coin on comforts (`spending`, which reads its own prices), its use of what it
holds where no word of a seller reached it, which good a merchant house rising there is told to grow rich on, and the
chronicle's price lines. The market draws no random number, and nothing new is
saved: `Work` gains three working columns, skipped like the rest of it, so the snapshot format stays 12 and `LAYOUT`
is unchanged.

**The constant was tried at three values.** At one (the curve's own scale, on which a tenth short is a third dearer)
trade at year 300 lay above rules 19's spread; at a half trade a year did. A quarter keeps both inside. The rise in
trade does not scale with the constant: pooled over the 36 pairs, trade a year is 8.7%, 8.0% and 6.7% above its twin
at one, a half and a quarter (standard error about 3%), so a smaller constant buys little. Most of it is salt: over
seeds 1 to 6 under a quarter, trade a year rose 9% (1,178 to 1,287 gold summed), and salt 8% in loads and 40% in gold
(158 to 222): a seller that runs dry now asks more, and digs more for it. A fed buyer that holds above its cover sells
at its own price, which a full store holds near the floor, so it is its neighbours' cheapest seller until they swamp
it; it then asks three and a half times the base the next year and they go elsewhere (seed 7 at year 200: Ugrgorlok
asked 0.40 and 0.27 of the base, then 3.48 the year it ran dry). A buyer still goes without for years where no word
reaches it or its road is full: those are its own shortage, read in its own price.

**What moved, against rules 19.** Twelve seeds at 300 years (480 x 270), medians plain / nudge 1 / nudge 2 (the
harmless nudges of rules 19's measures), and in how many of the 36 worlds rules 20 reads higher than its twin:

| Measure | Rules 19 | Rules 20 | Higher in |
|---|---|---|---|
| Trade a year, gold, over the run | 211.0 / 184.2 / 204.1 | 220.8 / 210.6 / 225.9 | 24 of 36 |
| Trade at year 300 | 309 / 315 / 290 | 340 / 301 / 320 | 18 of 36 |
| Trade's share of town income at year 300, % | 5.05 / 5.19 / 4.80 | 5.46 / 5.25 / 6.12 | 20 of 36 |
| Share of what coined towns would buy that they could not pay for | 13% / 15% / 16% | 20% / 16% / 19% | 25 of 36 |
| Unmet share of want a year (at base prices) | 0.752 / 0.757 / 0.760 | 0.759 / 0.749 / 0.757 | 18 of 36 |
| The same at year 300 | 0.742 / 0.747 / 0.741 | 0.735 / 0.737 / 0.739 | 15 of 36 |
| The same for salt alone | 0.649 / 0.647 / 0.643 | 0.668 / 0.637 / 0.646 | 14 of 36 |
| Grain's mean price over the markets that price it, times the base | 3.72 / 3.30 / 3.05 | 3.29 / 3.61 / 3.95 | 17 of 36 |
| Its spread (standard deviation over the mean) | 0.83 / 0.91 / 0.99 | 0.82 / 0.82 / 0.85 | 16 of 36 |
| Salt's mean price, times the base | 0.88 / 0.92 / 0.91 | 1.47 / 1.49 / 1.51 | 36 of 36 |
| Its spread | 0.59 / 0.67 / 0.62 | 0.57 / 0.56 / 0.53 | 13 of 36 |
| Forced loans a century | 2.0 / 2.5 / 1.5 | 1.0 / 1.0 / 1.7 | 14 of 36 |
| Bankruptcies a century | 0 / 0.5 / 0.17 | 0.5 / 0 / 0.17 | 11 of 36 |
| Growth, % a year | 0.504 / 0.413 / 0.469 | 0.480 / 0.461 / 0.473 | 16 of 36 |
| Food per head | 1.031 / 1.023 / 1.044 | 1.030 / 1.031 / 1.051 | 20 of 36 |
| Clergy, % of people | 1.27 / 1.34 / 1.24 | 1.24 / 1.25 / 1.20 | 14 of 36 |
| People in towns over 10,000, % | 4.2 / 0 / 5.3 | 5.9 / 5.3 / 2.9 | 18 of 36 |

The unmet share is read from the market's working columns: each town's want of each good less what it used, nought at
least, over its want, weighted by the good's base price (so the rare goods few reach weigh most, and three quarters of
the world's want goes unmet in either rules). Trade a year and at year 300 are inside rules 19's spread by one nudge
each (nudge 1 both times), and lie above it pooled, as above. Growth, food, clergy and great towns are inside. Unmet
want holds, a year and for salt, and is below the spread at year 300. Salt is dearer everywhere it is priced, because
the towns no salt reaches now read twice its base instead of the base, and its prices spread less. Coined towns leave
more of their want unpaid, since what they buy from swamped sellers now costs more, and fewer are forced to lend.

Seeds 1 and 2 at 1,000 years, plain / nudge 1 / nudge 2:

| Measure | Seed 1, rules 19 | Seed 1, rules 20 | Seed 2, rules 19 | Seed 2, rules 20 |
|---|---|---|---|---|
| Trade's share of town income at year 1,000, % | 2.27 / 1.52 / 3.02 | 1.98 / 2.45 / 2.74 | 3.67 / 2.37 / 4.28 | 4.32 / 2.88 / 2.59 |
| Trade a year, gold, over the run | 298 / 283 / 273 | 295 / 329 / 297 | 270 / 246 / 347 | 313 / 259 / 349 |
| Share of what coined towns want that goes unpaid | 19% / 28% / 29% | 23% / 25% / 17% | 22% / 21% / 16% | 20% / 26% / 20% |
| Forced loans a century | 16.9 / 17.4 / 10.0 | 15.7 / 15.7 / 15.5 | 24.7 / 18.1 / 23.4 | 8.2 / 18.7 / 24.1 |
| Unmet share of want a year | 0.731 / 0.737 / 0.733 | 0.724 / 0.739 / 0.723 | 0.738 / 0.747 / 0.749 | 0.719 / 0.744 / 0.758 |
| Salt's mean price, times the base | 0.94 / 0.88 / 0.93 | 1.83 / 1.76 / 1.69 | 0.92 / 0.86 / 0.91 | 1.53 / 1.71 / 1.75 |

**A town cut off, before and after.** Seed 7 at 480 x 270, grown 200 years, the largest town that buys its salt and is
fed with it shut by the gods, and the market alone stepped fifteen years: under rules 19 its price goes 0.20, 0.44,
0.60, 0.72 and on to 0.99 of the base and stops; under rules 20 (a different town of the same seed, the history having
moved) 1.44, 1.46, 1.68, 1.82, 1.91, 1.96, 2.00 and holds at 2.05, while the 67 to 137 towns fed with salt that year
read about half the base. `tests/trade.rs` holds it: `a_town_cut_off_grows_dear_and_a_fed_town_does_not` (seed 5 at
120 x 68) shuts the largest fed salt buyer, which uses no salt from its second year and grows dearer every year to over
1.8 times the base and half again its price before, while the towns fed every year grow no dearer.
`a_shut_road_raises_the_price_beyond_it` is back on seed 7: with Stanstead shut, salt in the rest of the world is 2.05
times the base against 0.97, and a fifth dearer in 33 towns.

**What it does not do.** It moves no load by itself: who buys from whom is still the cheapest landed cost, and a dear
price only steers the next year. It does not tell a seller which buyers it failed: a seller's shortage is a share, and
its buyers learn of it only as its price. It charges no seller for buyers short of coin or road room. A good no market
offers anywhere is not in the market's year (no town is set to use it), so it is not counted short and its price is as
before. It does not make the chronicle tell a rise without a cause: a price line still needs one (`criers.rs`).

The golden world (seed 3, 40 years at 120 x 68) grows differently and is stored again, as are the books on record.
`budget.rs` reads the markets at 16.4% and 16.5% of the rest of the year over seeds 1 to 7 (budget 22%; rules 19 read
16.2% to 17.9%): the three working columns are one pass over the towns and goods.

### Prices read half their unmet want (rules 21, 0.21.0)

Rules 20 read a quarter of a market's shortage as cover it does not hold (`SHORT_READ`); rules 21 reads a half, the
operator's choice of the two the measurement left open. A town wholly cut off from a necessity it buys now reads about
five and a half times its base (2.05 under rules 20), a comfort two thirds over its base.

Measured as rules 20 was, against rules 19 (12 seeds, 300 years at 480 x 270, medians plain / nudge 1 / nudge 2, pairs
higher of 36): trade a year 214.1 / 232.2 / 226.3 against 211.0 / 184.2 / 204.1 (20 of 36), a little above rules 19's
spread; trade at year 300 304.8 / 348.2 / 334.4 against 308.5 / 314.7 / 290.2 (19 of 36), inside; growth, food per
head, clergy and great towns inside; the unmet share of salt 0.628 / 0.623 / 0.627 against 0.643 to 0.649, below the
spread (9 of 36 higher); the spread of grain prices between towns below; salt's mean price 3.5 times rules 19's.
Pooled over the 36 pairs trade a year rises about 8% at either constant: the rise is buyers leaving the swamped
resellers (rules 20 above), not the size of the read. At 1,000 years trade's share of town income is 2.85 / 2.85 /
2.80% on seed 1 (2.27 / 1.52 / 3.02 under rules 19) and 5.99 / 4.97 / 3.28% on seed 2 (3.67 / 2.37 / 4.28). The cut-off
town of seed 7 that read 2.43 times its base at a quarter reads 5.64 at a half.

The golden world and the books on record are stored again.

### Rulers are styled by their realm's rank (rules 22, 0.22.0)

**A ruler's title came from their own people alone** (`RULER_TITLE_M/F`, the kingdom row), so every Human ruler was a
King or Queen and every Orc a Warchief, whatever they ruled: "King of the Duchy of Halhaven", "Warchief ... the
Chiefdom of Ogggrub", a Queen at the head of the Empire of Oxmere. And because a breakaway takes the people of most of
its towns while its leader may be of another, an Orc who led a Human duchy out was "Warchief of the Duchy of Halwick".
Four worlds of 300 years at 480 x 270 (seeds 1 to 4) tied a title to a realm 5,303 times in their books (the
crowning lines, the rise lines, the summary's realms table, every reign of the dynasties book) and 4,541 of them
disagreed.

**Now a ruler is styled by the realm they rule**: its government, its rank and its people, as `titles::style_for`
names the realm, in the ruler's own sex (`titles::ruler_title`; `State::title_of` reads the realm a ruler holds).

| Rank (the realm's style) | Humans | Elves | Dwarves | Orcs |
|---|---|---|---|---|
| tribe (the X Tribe, the Kin of X, the X Clans, the X Warband) | Chieftain, Chieftainess | Elder | Clan-Father, Clan-Mother | Chieftain |
| chiefdom (the Chiefdom of X) | Chief | Chief | Chief | Chief |
| duchy (the Duchy, Elven March, Hold, Warband of X) | Duke, Duchess | Marchlord, Marchlady | Thane | Warlord |
| kingdom (the Kingdom, Sylvan Court, Under-Throne, Horde of X) | King, Queen | Elf-King, Elf-Queen | Under-King, Under-Queen | Warchief |
| empire (the Empire, High Court, Deep Empire, Great Horde of X) | Emperor, Empress | Elf-Emperor, Elf-Empress | Under-Emperor, Under-Empress | Overlord |
| hegemony (the Hegemony of X) | Hegemon | Hegemon | Hegemon | Hegemon |

A republic's ruler (the Republic of X, the Free Commune of X) is its Consul and a theocracy's (the Holy See of X) its
Pontiff, at any rank. Three names are given outside `style_for` whatever the government, and the title follows the
name the realm carries (`titles::realm_ruler_title`): the Great Empire of a continent (the empire title of its
people), the Hegemony, and the Dominion of a dark lord (Dark Lord, Dark Lady; its rank is kept underneath). The
kingdom row is the old table, so each people keeps its own voice, carried up to empire and down to tribe; a style
every people shares has one title for all; Orcs use one form for both sexes, as Warchief always did. The table lives
in `titles.rs`, not `tables.rs`, which `gen_tables.py` makes from the Python reference.

**The chronicle tells the title where it changes.** A rise names the ruler by the title held before it and the line
names the new one: "Chieftain Briald I unites the clans around Halford and is hailed Chief: the Halford Tribe becomes
the Chiefdom of Halford.", "Chief Gimdain I takes the title of Thane: the Chiefdom of Burforge becomes the Hold of
Burforge." (it named the ruler after the rise, "Duke Garald I takes the title of Duke", and said "Duke" of Elves,
Dwarves and Orcs too; it now also agrees with a plural name, "the Mordun Clans become"). `rank_names` adds the change
to its lines ("..., and its King is styled Emperor"), tells the fall from a kingdom that it never told ("The Kingdom
of Halhaven holds no kingdom title now; it is the Duchy of Halhaven, and its Queen is styled Duchess."), and names a
realm through `style_for`, so a republic or a see that comes to hold a kingdom title keeps its name (it became "the
Kingdom of X" with its Consul a King).

**What it does not do.** It changes words only: no rank, government or name of a monarchy moves, and no draw is
made. The dynasties book styles every reign of a realm by the realm's rank now, or at its fall, because the world
keeps no rank per reign (a field of `Reign` would be a new snapshot format). The vassal holder of a duchy is still
"Duke" or "Duchess of" its place for every people.

Seeds 1 to 4 again: 0 of the same 5,303 pairings disagree. The worlds are the same apart from their words: every
number in `metrics.json` but three is unchanged, and those three count the chronicle's entries, which the new fall
line raises by 7, 11, 15 and 5 minor politics entries. The golden world (seed 3, 40 years at 120 x 68) keeps its
counts and only its fingerprint moves; four of the nineteen books on record change (chronicle, details, dynasties,
summary). `tests/titles.rs` (core) holds the table against an independent reading of every realm's name and a real
rise in seeds 1 to 4; `game/tests/titles.rs` scans the books of seeds 1 to 4 over 300 years at 120 x 68 for any title
beside a realm that does not carry it.

### Widows and widowers remarry (rules 23, 0.23.0)

**Nobody married twice.** A death never cleared `spouse`, so a widow or widower still read as married, and every
place that makes a marriage (`dynasty.rs` `marriages` and `find_match`, love matches in `heart.rs`, tribes in
`tongues.rs`, clans in `shinobi.rs`) asked for `spouse == NONE`. A widow's fertility ended with her husband, and a
widowed king without a son waited for the line to fail. In pre-modern Europe a quarter to a third of marriages had a
widowed bride or groom (about 30% in England in the later sixteenth century, falling to about 10% by the
nineteenth: Wrigley and Schofield 1981; Schofield and Wrigley 1981); widowers remarried more often and sooner than
widows; the chance fell with age, for women steeply, and a widow's young children cut it where a widower's did not
(Knodel 1988; Wrigley et al. 1997). These are cited from memory in the research notes and not re-opened; none sets a
test band on its own. Marriage is for named characters only: the populace is counted by town and has no marriages,
so this step moves the notables (houses, heirs, successions) and their births, not the towns' people.

**Now the widowed may wed again** (`State::wed_odds`). It is the yearly odds of a marriage against one never wed: 1
for the never wed, nought while the spouse lives, and for the widowed:
- **mourning:** a widower from the year after the death (`WIDOWER_MOURNS`), a widow from the second (`WIDOW_MOURNS`:
  a full year, then the year's turn);
- **a widower:** `WIDOWER` = 1, as readily as one never wed, to the end of a woman's fertile years (44 for humans),
  falling to nought at four fifths of the lifespan (60);
- **a widow:** `WIDOW` = 0.6 to the middle of her fertile years (30), falling to nought at their end (44), and
  `WIDOW_CHILD` = 0.8 of that for each living child she is still raising;
- **rank:** a reigning widow or widower with no living child of their people weds as readily as one never wed: the
  crown needs an heir.
Ages scale with each people's `ADULT`, `FERTILE_END` and `LIFESPAN`; mourning is in years for every people. The
court's yearly draw is `0.45 * wed_odds`, one draw as before, so a never-married courtier draws as under rules 20.
A widowed mate in `find_match`'s pool stands only on a draw under her or his own odds. Tribes and clans wed at
`0.05 * wed_odds`, and lovers marry when both have odds above nought. Every draw is the world's own generator,
where the site already drew. A made-up bride for a remarrying widower is about eight years younger than he and young
enough to bear (`(age - 8).min(FERTILE_END - 8)`, with the same -5 to 5 draw).

**The record.** `State::wed` moves a dead spouse into the new saved field `Character.former` (earlier spouses, in the
order wed) and sets both spouses; every marriage, the gods' included, goes through it. A god who raises the dead
moves a spouse who has wed again since into the risen one's `former`, and the risen are free to wed. `find_match`
now refuses close kin (`close_kin`: parent and child, siblings, step-parent and step-child): a widowed queen mother
stands in her son's pool of nobles, being of her own birth house, and the house test alone would have let them wed.
The chronicle tells a remarriage as a heart entry, major when a ruler is one of the two ("**Marries again.** King
Henald I, a widower of 1 year, weds Mara"); both lives read "Marries again: ...". The family trees read "m. Annys,
then Gwenissa", the person page gains "Wed before", and the character sheet "(wed before to ...)".

**Houses and succession: no new law.** A child's house is still the higher-prestige parent's. A step-child gains no
claim: father and mother are unchanged, and the court and the lines of succession follow blood. Under primogeniture
the first marriage's children, being older, come first and the second's after them. A widow who inherited (the
spouse is heir when no child lives, `heir_of`) carries what she holds into the second marriage and leaves it to her
eldest child of either: the effect of a dower, with no dower. **Left out:** dower and jointure as property, a widow's
wardship of her children, a house's claim through a widow, the crown's sale of widows' marriages, and remarriage in
the populace.

**Fertility: 0.92 a child kept.** Rules 13 raised it from 0.9 because "no one remarries". Two variants were measured
(36 worlds each): A put it back to 0.9 with gentler widowed odds (widower 0.5, widow 0.35), and children per married
woman fell below rules 20's spread on two nudges (4.59 / 5.17 / 4.73, higher in 11 of 36), with remarriages only
16-20% of marriages. B keeps 0.92 with the odds above: children per married woman 5.05 / 5.02 / 5.18 against
5.19 / 5.15 / 5.21, inside, and remarriages a quarter. The children a remarried widow bears are offset by the young
brides of older widowers, widowed early in their turn. B is the rule.

**A new calibration band**, held by `worlds_stay_inside_the_calibration_bands`: "Remarriages (a widow or widower
weds), % of marriages", 20-35: the cohort's women's marriages, each counted once at the bride, a remarriage when she
or her husband had been wed before.

**What moved, against rules 20.** Twelve seeds at 300 years (480 x 270), medians plain / nudge 1 / nudge 2, and in
how many of the 36 worlds rules 23 reads higher than its twin. Houses alive and widowhoods are read from `world.snap`;
successions are counted from the chronicle's crowning lines, a century:

| Measure | Rules 20 | Rules 23 | Higher in |
|---|---|---|---|
| Remarriages, % of marriages (the band's cohort) | 0 / 0 / 0 | 24.0 / 24.4 / 25.3 | 36 of 36 |
| The same over every human bride | 0 / 0 / 0 | 22.8 / 23.8 / 23.0 | 36 of 36 |
| Children per married woman (completed) | 5.19 / 5.15 / 5.21 | 5.05 / 5.02 / 5.18 | 18 of 36 |
| Growth, % a year | 0.478 / 0.459 / 0.472 | 0.485 / 0.450 / 0.465 | 15 of 36 |
| Food per head | 1.030 / 1.031 / 1.052 | 1.019 / 1.003 / 1.014 | 13 of 36 |
| Houses alive at year 300 | 102 / 120 / 113 | 141 / 140 / 138 | 27 of 36 |
| Houses ended, a century | 277 / 306 / 285 | 338 / 338 / 328 | 31 of 36 |
| People of note born | 9,944 / 11,086 / 10,102 | 12,328 / 12,012 / 11,922 | 34 of 36 |
| Successions, a century | 200 / 220 / 208 | 219 / 214 / 222 | 24 of 36 |
| by right of birth | 13.3 / 10.0 / 12.5 | 9.3 / 8.2 / 8.8 | 12 of 36 |
| as eldest of the house | 2.2 / 6.3 / 6.5 | 7.3 / 1.3 / 10.5 | 19 of 36 |
| by strength of arm | 29.2 / 32.7 / 27.7 | 32.5 / 32.3 / 27.2 | 19 of 36 |
| chosen by the great | 29.8 / 31.8 / 30.2 | 30.2 / 36.3 / 39.8 | 24 of 36 |
| raised up when the line failed | 5.3 / 6.7 / 6.2 | 6.0 / 5.5 / 5.3 | 13 of 36 |
| a nobody raised up | 10.0 / 11.3 / 12.2 | 5.0 / 5.5 / 5.8 | 0 of 36 |
| Contested successions (a war for the throne), a century | 11.0 / 13.0 / 12.7 | 18.0 / 16.7 / 16.5 | 24 of 36 |
| New dynasties, a century | 64.3 / 67.0 / 63.5 | 60.8 / 64.3 / 63.7 | 17 of 36 |
| Clergy, % of people | 1.23 / 1.25 / 1.20 | 1.26 / 1.28 / 1.14 | 17 of 36 |
| People in towns over 10,000, % | 5.9 / 5.3 / 2.9 | 5.6 / 5.8 / 5.2 | 21 of 36 |

Remarriages are a quarter of marriages, inside the band and the record. Among human notables widowed in years 50 to
250, 42% of widows under 30 wed again, 12% at 30-39, 1% at 40-44 and none older; 58% of widowers under 40, 34% at
40-49, 12% at 50-59 and none at 60 or more. The order is the record's; the levels are lower than it, because only a
court seeks matches: a widowed noble outside one weds when a court picks them, or for love. Children per married
woman, growth, clergy and great towns are inside rules 20's spread. Food per head lies just below it on all three
medians, but its paired mean is 0.985 of its twin (95% 0.961 to 1.011) and it stays inside its band (0.9-1.05): read
as chance (a measure is flagged one time in ten with nothing changed). The rest is what remarriage does to the
notables. There are 17% more of them, and so more houses, alive and ended: a widower's made-up bride founds a house.
Successions by "a nobody raised up" halve (lower in every pair), because a realm whose line has failed now has nobles
to choose from. Contested successions rise from about 12 to about 17 a century (8% of successions; intel-003 puts
20-40% outside primogeniture), because the extra nobles include ambitious claimants. Fewer crownings are by right of
birth: realms founded are up 5% (95% 0.95 to 1.16), and a new realm starts under a tribal law. Rulers murdered read
0.91 / 0.99 / 0.94 per 100 years of rule against 0.83 / 0.83 / 0.84 (19 of 36 higher, 95% 0.98 to 1.24). `stats
--spread` flags 20 measures. Eleven have paired intervals clear of no change, all of them the notables and what
they make or tell: people born 1.17 and alive 1.19, houses 1.18, works 1.14, heart entries 1.48 (the remarriages),
lives 1.16, chronicle entries 1.07. Houses with minds fall 0.93: the extra houses are young made-up ones, which have
no mind yet. Trade's share of town income falls 0.95 (0.90 to 1.00). The other nine (towns, markets, trade links,
sieges won, monsters, magic, food per head, rulers murdered and the people's events) have paired means within 10% of
their twins, on intervals that span no change.

The golden world (seed 3, 40 years at 120 x 68) grows differently and is stored again, as are the books on record
and the snapshot's layout (format 14). `dynasty.rs` holds three tests:
`the_widowed_of_an_age_marry_again_within_a_span` (seed 2 at 240 x 135: 37 courtiers widowed young, none of the
widows weds within her year, and 34 of the 35 still alive or wed wed again in twelve years, each told in the
chronicle; the test asks for half); `the_widowed_past_the_age_do_not_marry_again` (seed 3: none of the 5 widowed past
the age weds in fifteen years); `the_children_of_a_second_marriage_inherit_after_the_first` (a young king, his line so
far dead, a son by his first wife: the court weds him again, the second wife's child is of the birth rule's house, the
son is heir under primogeniture and `heir_of`, and the second marriage's child once the son is dead; a step-mother
cannot wed her step-son).

Two tests read worlds the new history moved. `a_town_cut_off_grows_dear_and_a_fed_town_does_not` read the markets by
their place in the list, and on seed 5 a market closed during the twelve years, so the places no longer named the same
towns (it failed out of bounds); it now reads each market by its town, and holds as before.
`members_of_a_league_trade_with_each_other_untaxed` found no lane between two members by sea on seeds 1 to 8 by year
360; it now looks on seeds 9 to 16 after them, and finds one.

### The granary toward the record (rules 24, 0.24.0)

**A town held about ten times the grain of any society on record, and lost it at a third to a half the record's
rate.** Each town's granary took every surplus up to a year of its need (`GRANARY_YEARS` 1.0) and kept 0.95 of it a
year. Measured on rules 20's twelve seeds at 300 years, the world held 0.43 to 0.49 years of grain a head, the median
town 0.37 to 0.46 years, and a sixth of towns sat at the cap. The record: private carryover from one harvest to the
next about 2% of a harvest and below 5% (Saxony 1789 to 1830; Persson); Holland's city stocks two weeks to two months
of bread; the Qing ever-normal granaries 3% to 4% of the realm's need; grain in store lost 10% to 20% a year.

**Now there are three stores, each its own field and counted once** (`economy.rs`):
- **The town's granary** holds at most a quarter of a year (`GRANARY_YEARS`), keeps `GRANARY_KEEP` 0.85 a year (with
  `SALT_KEEP` and the wet as before), and a fed town puts by the share of its gap to the cap that its surplus is of the
  cap: `room * min(1, spare / cap)`. A household with little in store puts by most of a good year's spare, one nearly
  full little, since each measure held costs the same to keep and is worth less the more is put by. With every surplus
  put by (the first variant measured), the median town's surplus of 6% to 8% a year held 40% to 59% of towns at the
  cap at any keep in the record's range; with the filling rule under 1% are.
- **Merchants' stores** (`Town::merchant_grain`) buy only the glut, what a fed town ate past its need that its
  granary did not put by (until now it was lost), up to `MERCHANT_CAP` 5% of its need, and keep `MERCHANT_KEEP` 0.85 a
  year. The rest of the quarter a year it cost to hold grain (the barn, the interest) is paid within the town, so they
  never bid against the town's bread or its granary. They sell into their own town what it lacks after its harvest,
  dues and granary, before the realm's carts and the markets, and offer the rest on the market with the town's spare
  grain (`trade::grain_on_offer`): of the grain a town sold, their share is what they offered over all it offered.
- **The crown's granary** at its seat (`Realm::public_grain`) buys from the seat's glut, after the seat's granary and
  before its merchants, up to `PUBLIC_YEARS` a month of the seat's need (Haarlem's), at the seat's grain price while
  the crown's gold covers it, booked "granary bought". It keeps `PUBLIC_KEEP` 0.9 (rotated, so fresher). When the seat
  lacks bread after its harvest, dues, merchants and granary, it sells the seat what it lacks at the seat's usual
  price less `PUBLIC_DISCOUNT` 0.1, out of the seat's coin as far as it holds any ("granary sold"); a seat without coin
  is given it, so the purchase is the crown's whole loss.

A fallen town's merchant grain and an ended realm's granary are dropped. `State::store_books` holds, over the world's
life, what was bought into each store, sold out of it, lost in it and dropped, and each store balances against it every
year: `goods_are_neither_made_from_nothing_nor_lost` checks both, summed over every town and realm, beside the
market's own books (the merchants' grain on offer enters them as made, like a town's spare). Three saved fields raise
the snapshot format to 13 (`merchant_grain`, `public_grain` and `store_books`, each nought in an older world).

**Growth was held with `BELT`, 0.10 to 0.15.** Thinner stores lowered growth below rules 20's spread (0.456 / 0.455 /
0.441 against 0.461 to 0.480) through more single-year famines (22.7 to 31.8 spells per 1,000 town-years) and leaner
diets in years the store no longer covers. A shortfall of up to about a sixth of need is now borne by eating worse
(pulses, fodder grain, seed corn) and not by famine; the record's famines came with shortfalls of a quarter to a half,
or with bad years in a row. One re-tune was measured and kept; fertility was not touched.

**What moved, against rules 20.** Twelve seeds at 300 years (480 x 270), medians plain / nudge 1 / nudge 2, and in
how many of the 36 worlds rules 24 reads higher than its twin:

| Measure | Rules 20 | Rules 24 | Higher in |
|---|---|---|---|
| Grain held in granaries a head, years | 0.43 / 0.48 / 0.49 | 0.12 / 0.11 / 0.10 | 0 of 36 |
| The median town's granary, years | 0.39 / 0.37 / 0.46 | 0.14 / 0.13 / 0.09 | 4 of 36 |
| Its 90th percentile | 0.98 / 0.98 / 0.98 | 0.21 / 0.21 / 0.21 | 0 of 36 |
| Towns at the cap (0.95 of it or more), % | 17.0 / 16.3 / 17.3 | 0.7 / 0.6 / 0.9 | 0 of 36 |
| Merchants' grain, % of the world's grain want | 0.0 / 0.0 / 0.0 | 3.0 / 2.8 / 3.2 | 36 of 36 |
| The same in ordinary years | 0.0 / 0.0 / 0.0 | 3.3 / 3.2 / 3.6 | 36 of 36 |
| Crowns' granaries, % of grain want | 0.0 / 0.0 / 0.0 | 2.1 / 2.1 / 2.3 | 36 of 36 |
| Famines told (over 1,000 dead) a century | 3.7 / 3.3 / 3.7 | 3.3 / 3.2 / 3.0 | 16 of 36 |
| Town-years of famine, per 1,000 | 41.1 / 38.5 / 41.1 | 42.6 / 46.6 / 38.3 | 26 of 36 |
| Famines of one year, per 1,000 town-years | 22.7 / 22.4 / 23.6 | 26.1 / 30.3 / 25.5 | 32 of 36 |
| Famines of two years or more, the same | 7.2 / 6.8 / 7.4 | 6.7 / 6.9 / 5.8 | 16 of 36 |
| Grain's world price, year on year (sd of the log change) | 0.194 / 0.188 / 0.196 | 0.180 / 0.173 / 0.181 | 17 of 36 |
| A town's grain price, year on year (mean absolute log change) | 0.354 / 0.365 / 0.360 | 0.300 / 0.299 / 0.271 | 1 of 36 |
| Growth, % a year | 0.480 / 0.461 / 0.472 | 0.440 / 0.465 / 0.491 | 16 of 36 |
| Food per head | 1.030 / 1.031 / 1.052 | 1.044 / 1.034 / 1.020 | 15 of 36 |
| Towns over 10,000 | 1.0 / 1.0 / 0.5 | 1.0 / 1.0 / 1.0 | 9 of 36 |
| People in towns over 10,000, % | 5.9 / 5.3 / 2.9 | 4.8 / 4.5 / 3.7 | 14 of 36 |
| Clergy, % of people | 1.23 / 1.25 / 1.20 | 1.28 / 1.23 / 1.25 | 21 of 36 |
| Bankruptcies a century | 0.50 / 0.00 / 0.17 | 0.33 / 0.33 / 0.33 | 14 of 36 |
| Forced loans a century | 1.00 / 1.00 / 1.67 | 2.33 / 1.83 / 1.83 | 21 of 36 |
| Trade a year, gold | 221 / 211 / 226 | 185 / 190 / 199 | 8 of 36 |

Seeds 1 and 2 at 1,000 years, plain / nudge 1 / nudge 2:

| Measure | Seed 1, rules 20 | Seed 1, rules 24 | Seed 2, rules 20 | Seed 2, rules 24 |
|---|---|---|---|---|
| Grain held a head at year 300, years | 0.63 / 0.39 / 0.71 | 0.11 / 0.08 / 0.11 | 0.30 / 0.62 / 0.67 | 0.14 / 0.13 / 0.13 |
| The same at year 1,000 | 0.42 / 0.42 / 0.65 | 0.08 / 0.08 / 0.10 | 0.47 / 0.52 / 0.47 | 0.15 / 0.16 / 0.14 |
| The median town's at year 1,000 | 0.15 / 0.27 / 0.66 | 0.00 / 0.06 / 0.06 | 0.47 / 0.57 / 0.34 | 0.18 / 0.20 / 0.14 |
| Merchants' grain, % of grain want | 0.0 / 0.0 / 0.0 | 2.7 / 2.2 / 2.5 | 0.0 / 0.0 / 0.0 | 2.9 / 2.9 / 2.7 |
| Its trend, last third less middle third, points | 0.0 / 0.0 / 0.0 | 0.1 / 0.3 / 0.6 | 0.0 / 0.0 / 0.0 | 0.4 / 0.2 / -0.3 |
| Town-years of famine, per 1,000 | 32.0 / 39.7 / 31.9 | 37.0 / 44.1 / 35.7 | 39.4 / 38.6 / 38.8 | 40.9 / 39.4 / 38.5 |
| Growth, % a year | 0.276 / 0.247 / 0.237 | 0.212 / 0.186 / 0.214 | 0.237 / 0.254 / 0.269 | 0.220 / 0.204 / 0.187 |
| Forced loans a century | 15.7 / 15.7 / 15.5 | 7.9 / 5.3 / 4.7 | 8.2 / 18.7 / 24.1 | 25.3 / 14.1 / 5.3 |
| Trade a year, gold | 295 / 329 / 297 | 234 / 233 / 289 | 313 / 259 / 349 | 237 / 234 / 291 |

The stores are where the record put them: a town holds two months or less, merchants carry three hundredths of a
year, and none of it trends up over a thousand years. Famines that last one year are more common, and those that run
for years are not: the record's own reading, that stores eased a single bad harvest and did nothing in the second of
two. Grain prices swing less from year to year, by about a sixth in a town, as merchants sell into a lean year what
they bought from a glut. Growth, food, clergy, people in great towns and bankruptcies stay inside rules 20's spread at 300
years. Forced loans rise a little (above the spread at 300 years; fewer on seed 1 at 1,000, mixed on seed 2), and trade
a year falls about a tenth, since a glut the merchants hold is grain a town no longer offers at once. At 1,000 years
growth is lower in all six worlds (0.19 to 0.22% a year against 0.24 to 0.28%): the cost of thin stores compounds
over centuries where the 300-year spread does not show it, and a later step may want to look at it.

**What it does not do.** Merchants do not hoard in a famine (Ó Gráda finds hoarding no worse in famine years), bid
against a town's bread, or buy where no glut is; there is no law against engrossing. The crown's granary feeds only its
seat, buys only from its seat's glut, and does not crowd out the seat's merchants beyond taking that glut first.
Nothing here draws a random number.

The golden world (seed 3, 40 years at 120 x 68) grows differently and is stored again, as are the books on record and
the snapshot layout. `tests/stores.rs` holds the carryover band (merchants hold 1% to 6% of a year's want in ordinary
years of three small worlds, and a town in famine holds none), no runaway over a thousand years, and a dear year at a
seat selling its crown's grain, booked. Three market tests leaned on rules 20's history and were steadied:
`a_hungry_town_eats_the_food_its_market_bought_and_no_more` compares only towns whose granary was empty when the year
began (salt keeps a granary, read from the market awake and as the mean asleep), `a_town_cut_off_grows_dear_and_a_fed_town_does_not`
keys its towns by id (a town that fell after the markets' year shifted the markets), and
`a_town_gains_from_trade_only_what_it_sold_and_bought` looks in three more worlds for a market that dealt nothing.
`budget.rs` reads the markets at 23.3% to 28.2% of the rest of the year over seeds 1 to 7 (budget 28%), against
16.9% to 24.0% for rules 20 by turns on the same loaded machine: in milliseconds the markets cost what they did (692
to 728 against 688 to 812 over the seven worlds) and the rest of the year is about a tenth cheaper on rules 24's
smaller worlds, so the share rose with no new cost in the market. One reading of six touched the limit.

### Plain Iron needs iron (rules 25, 0.25.0)

**Plain Iron needed nothing.** `craft` opens a metal to a smith by skill, by the people's material cap and by
`NEEDS_MATERIAL`, which gated Steel and Silversteel on iron and the finer metals on brightsilver, adamantine ore and
dragonbone, but not Iron itself. So a realm with no iron on its land and none bought armed as well as any other, and
neither an iron road nor an embargo touched the commonest arms. Twelve seeds at 480 x 270 under rules 20: about half
the standing realms hold no iron and are not supplied with it (median share 0.57 at year 100, 0.50 at year 300).
Nothing in the markets read smiths either, so iron's want was its people's alone.

**Now plain Iron needs iron held or supplied** (`crafts.rs` `IRON_NEEDS`, read with `NEEDS_MATERIAL` through
`material_needs`; `Realm::has_resource` as before: a deposit, or the seat supplied last year). A realm with neither
forges Bronze, the floor of `MATERIALS`, which needs nothing: copper and tin are no gate anywhere and every realm needs
a metal it can always forge. The pick among open metals makes the same draw as before, so no draw is added.
`IRON_NEEDS` lives in `crafts.rs` and not in `tables.rs`, which `gen_tables.py` still makes from the Python engine's
tables (the tables check fails on a hand edit); it folds into `NEEDS_MATERIAL` once that table is owned by hand.

**And the smiths send for it** (`trade.rs` `IRON_A_PIECE`): a realm's seat wants a load of iron for each piece its
smiths forged last year (`Realm.made`, already in the snapshot), on top of its people's want and half again at war
like the rest of it. Pieces in any metal count, Bronze too, or a realm fallen to Bronze would stop asking and never get
its iron back. That bid is what lets an iron road or an embargo reach the arms: it is the same want whose half met
makes a seat supplied.

**Cut off, a realm keeps what it forged.** Every piece keeps its metal. The supply is last year's and a year of iron in
store still counts, so a cut bites the year after the store runs short; from then the smiths forge Bronze and
`Realm.arms` falls by the smoothing it always had, a tenth of the way to what was forged in each year something was: a
plain-Iron realm (0.7) reads as Bronze (under 0.5) in four forging years, has lost half its edge in seven and nine
tenths in twenty-two, and climbs back at the same pace when its iron returns. War raises the seat's iron want half
again, so a seat just supplied can lose its iron by going to war, as it could lose Steel since rules 12. Nothing new is
saved: the snapshot format and `LAYOUT` are unchanged.

**What moved, against rules 20.** Twelve seeds at 300 years (480 x 270), medians plain / nudge 1 / nudge 2, and in how
many of the 36 worlds rules 25 reads higher than its twin. A realm's arms tier is `Realm.arms` rounded (0 Bronze, 1
Iron, 2 Steel); realms are those standing with a town; battles are the frontier battles, the better-armed side the
one whose `Realm.arms` is higher by 0.05 or more.

| Measure | Rules 20 | Rules 25 | Higher in |
|---|---|---|---|
| Realms at Bronze, share, year 100 | 0.28 / 0.27 / 0.31 | 0.67 / 0.70 / 0.68 | 36 of 36 |
| at Iron, year 100 | 0.71 / 0.73 / 0.65 | 0.33 / 0.30 / 0.32 | 0 of 36 |
| at Bronze, year 300 | 0.16 / 0.14 / 0.18 | 0.55 / 0.58 / 0.56 | 36 of 36 |
| at Iron, year 300 | 0.57 / 0.65 / 0.65 | 0.28 / 0.19 / 0.22 | 2 of 36 |
| at Steel and above, year 300 | 0.22 / 0.18 / 0.16 | 0.14 / 0.21 / 0.20 | 17 of 36 |
| Arms of realms without iron, year 300 | 0.73 / 0.72 / 0.69 | 0.19 / 0.19 / 0.18 | 0 of 36 |
| Realms without iron, share, year 100 | 0.57 / 0.51 / 0.50 | 0.58 / 0.57 / 0.59 | 22 of 36 |
| the same, year 300 | 0.50 / 0.54 / 0.54 | 0.55 / 0.59 / 0.56 | 22 of 36 |
| the same, mean of years 101 to 300 | 0.50 / 0.54 / 0.52 | 0.48 / 0.50 / 0.48 | 21 of 36 |
| Iron wanted a year, loads, mean of years 101 to 300 | 1,165 / 1,128 / 1,056 | 1,205 / 1,266 / 1,210 | 27 of 36 |
| Iron sold between towns a year, loads, the same | 369 / 361 / 389 | 401 / 394 / 390 | 25 of 36 |
| Iron's world price, gold a load, the same | 0.0313 / 0.0313 / 0.0312 | 0.0306 / 0.0312 / 0.0310 | 15 of 36 |
| Iron's price at seats with no iron deposit, year 300, times the base | 1.14 / 1.18 / 1.19 | 1.19 / 1.21 / 1.19 | 18 of 36 |
| Iron's median town price, year 300, times the base | 1.12 / 1.12 / 1.10 | 1.15 / 1.14 / 1.13 | 21 of 36 |
| Battles won by the better-armed side | 0.49 / 0.50 / 0.50 | 0.51 / 0.51 / 0.52 | 24 of 36 |
| Battles with a better-armed side, share | 0.84 / 0.82 / 0.81 | 0.70 / 0.67 / 0.72 | 7 of 36 |
| A side's strength in battle, mean | 766 / 732 / 709 | 749 / 727 / 761 | 15 of 36 |
| Field host, % of people | 0.57 / 0.72 / 0.70 | 0.69 / 0.66 / 0.59 | 17 of 36 |
| Wars declared | 532 / 541 / 513 | 539 / 553 / 565 | 22 of 36 |
| Battles | 3,480 / 3,722 / 3,395 | 3,647 / 3,860 / 4,148 | 25 of 36 |
| Realms fallen (founded less standing) | 141 / 139 / 134 | 135 / 136 / 140 | 22 of 36 |
| Growth, % a year | 0.478 / 0.460 / 0.472 | 0.438 / 0.489 / 0.477 | 20 of 36 |
| Trade a year, gold, over the run | 220.7 / 210.6 / 225.9 | 216.9 / 213.3 / 198.6 | 17 of 36 |
| Trade at year 300 | 340 / 301 / 320 | 317 / 342 / 324 | 17 of 36 |

Half the realms now arm in Bronze where a sixth to a third did, and a realm without iron reads 0.2 where it read 0.7.
Iron is wanted and sold more, and the seats that buy it pay a little more, but the world's price does not move: the
bid is at the seats only and adds a few per cent to a want that is mostly people's. Wars, battles, realms fallen,
growth and trade stay inside rules 20's spread. `ageforge stats --spread` moves 7 measures of about a hundred (chance
alone moves about ten); among the pairs, towns and markets are 3% more (interval clear of none), people living 10%,
battles 8%, crowns in debt 41% (medians 5 to 6.5 a world, then 7 to 8.5), and children a mother 4% fewer (5.2 to 5.0, below the spread).
The battle term is small by design (`1 + 0.04 * arms`, at most 2.8% between Bronze and Iron against a die of 0.6 to
1.4), so the better-armed side wins barely more often, and fewer battles have one.

**A larger bid was tried and dropped.** Three loads a piece made the price plain (world price 0.0313 to 0.0337 over
years 101 to 300, higher in 32 of 36) but put growth above rules 20's spread (0.515 / 0.525 / 0.488, paired 8% up,
interval 4.5% to 12%), and a larger seat want is a larger half to meet, so more realms went without iron (0.54 to 0.58).

**Books carried abroad fall by a third** (works.md "a copy is carried by merchants" over the 36 worlds: 2,233 to 1,493;
worlds with none, 8 to 16). `books_abroad` reads only the year's 128 busiest lanes (`LANES`), and the seats' iron bought
from their own realms' mines crowds cross-realm lanes out of that list. `tests/lots.rs` searches on to seed 8 at 240 x
135 for a book carried abroad (seeds 2 to 7 carry none under rules 25).

`tests/arms.rs` holds the rule: in every year of three worlds a realm with no iron forges only Bronze and realms with
iron forge Iron; a realm without iron whose seat the gods glut with iron is supplied the next year and forges Iron; and
under the gods' embargo with every other realm, a realm armed from bought iron loses it and its arms follow nine tenths
of the year before exactly in each forging year, its old pieces keeping their metal (seed 2: the Hold of Burdum, cut
off 24 years, 0.68 to 0.05). The golden world grows differently and is stored again, as are the books on record: the
same events in its chronicle, small numbers elsewhere, and iron in trade.md wanted 55 loads instead of 41.

### Tyranny and reform (rules 26, 0.26.0)

**Tyranny was temperament, and reform had nowhere to go.** A ruler's tyranny was a drip from their traits (a cruel ruler
about +0.5 a year) kept at 98.5% a year, plus a few acts (a purge +8, a plotter executed +5, a faction's leader +6).
Over twelve seeds at 480 x 270 for 300 years under rules 25, 0.1% to 0.2% of reigns reached 40 and none reached 60, so
"is called a tyrant", the epithet, the liberty faction and the Concord's confrontation, all waiting at 40 or 60, never
woke. Reform pressure built only where the great disliked their government, in practice tribal realms, and its targets
asked for views the peoples could not hold: in a census of rules 20 (twelve worlds, 300 years) 161 of 162 reform rolls
found no target, and there was no charter of liberties at all.

**Now tyranny is a record of what a ruler does** (`governance.rs`). The acts the charters of the record name are
counted against the crown that does them, through `tyrant_act`: a forced loan +20 and a default +20 (money without
consent), each step of a crisis surtax +5, each duke stripped of a title after a failed faction +10, raising the
crown's authority +12, and a rising of the common folk crushed by the crown's host +8 (risings at most +16 a year). A
cruel ruler's acts count double, a paranoid one's double, one both three times. Executing a plotter or a faction's
leader is +20 (was 5 and 6), whatever the temper. Every act, old and new, adds at most 40 a year (seizing the throne
is not an act); the ledger for the year is kept in `memory::Scratch`, never saved, since acts happen only inside a
year and a snapshot is written only between years. Tyranny keeps 99% of itself a year (was 98.5%), so a reign's acts
fade slowly within it; the drip is unchanged, and temperament alone leaves a cruel and paranoid ruler under 25 after
thirty years. The weights are the census's (two heavy acts in a few years make 40, three a tyrant), and the chronicle
names the act that made one: "is called a tyrant now, after the forced loans". Fear saturates (`opinion.rs` `dread`
reads at most 40 of tyranny), and against a tyrant a duke who would join a liberty faction is bolder by 5 for each town
the realm lost this reign, up to five.

**Reform gathers from grievance and defeat, and asks for what fits** (`civics.rs` `reform_year`). Pressure keeps 95%
a year and gathers 0.02 for each point of the ruler's tyranny past 20, the burghers' anger (their mood below nought,
weighed by their share), +1 for a forced loan, a default or a lost war, +0.3 for a surtax step or a town lost, and in a
realm past tribal custom how far the great are from the rule they live under, as before. At 4 the great act, one year
in five. They ask for the government that best fits their views, each weighed by their standing (a duke 3, a lord or
councillor 2, a merchant by the realm's burgher share against a tenth, a priest 1), their views pushed against
authority by the ruler's tyranny: a republic or a theocracy only where it fits better by 0.05, the gates are open
(Guild Charters, a duchy or kingdom, ports or burghers; Monastery Schools and priests a fifth of the weight) and the
realm has not changed its rule in 50 years; failing that a charter of liberties, if the ruler is a tyrant (25) or the
crown sits above its first law, and no charter was granted in 30 years. Tribal custom takes neither. One
`grant_charter` (`titles.rs`) serves the reformers and the liberty faction: the crown comes down a law, the ruler loses
35 of tyranny and 10 of legitimacy, the pressure is spent, and both wait out the 30 years. A ruler gives way without a
fight if their legitimacy is under 40, they are content or kind, or the realm lost three towns this reign; otherwise
there is a reform war, won by the great at `0.35 + 0.3 (1 - legitimacy/100) + 0.03 x towns lost`, at most 0.8 (was a
flat 0.45). Beaten in a war for a charter, the ruler keeps the throne and grants it; a war for a new form costs the
ruler the throne as before. No draw is added: the yearly roll is drawn only for realms past tribal custom at 4, and the
war's draw keeps its place. Nothing new is saved: the charter's cooldown and the 50 years' settle are entries of
`Realm.ultimatum_cooldown`, so the snapshot format and `LAYOUT` are unchanged.

**What moved, against rules 25.** Twelve seeds at 300 years (480 x 270), medians plain / nudge 1 / nudge 2, and in how
many of the 36 worlds rules 26 reads higher than its twin. A reign's peak is the highest tyranny its ruler is seen at;
the counts are of chronicle lines, a world-century (300 years are three).

| Measure | Rules 25 | Rules 26 | Higher in |
|---|---|---|---|
| Reigns reaching 40, share | 0.18% / 0.13% / 0.07% | 4.1% / 3.6% / 3.7% | 36 of 36 |
| Reigns reaching 60, share | 0 / 0 / 0 | 1.7% / 1.0% / 1.2% | 36 of 36 |
| Called a tyrant, a world-century | 0 / 0 / 0 | 3.67 / 2.33 / 2.67 | 36 of 36 |
| Charters of liberties, a world-century | 0 / 0 / 0 | 1.67 / 0.83 / 1.00 | 31 of 36 |
| Reform wars, a world-century | 0 / 0 / 0 | 1.17 / 1.00 / 1.17 | 32 of 36 |
| Republics and theocracies at year 300, share | 0 / 0 / 0 | 0 / 0 / 0 | 3 of 36 |
| Risings | 18 / 17 / 12.5 | 17.5 / 19.5 / 16 | 21 of 36 |
| Wars declared | 520 / 512 / 480 | 562 / 520 / 502 | 18 of 36 |
| Realms fallen (founded less standing) | 148 / 142 / 145 | 140 / 139 / 143 | 16 of 36 |
| Growth, % a year | 0.482 / 0.464 / 0.429 | 0.437 / 0.429 / 0.437 | 16 of 36 |
| Trade a year, gold, over the run | 197 / 177 / 192 | 205 / 186 / 197 | 21 of 36 |

Pooled over each nudge's twelve worlds: 3.5% to 4.2% of reigns reach 40 and 1.1% to 1.5% reach 60; a tyrant is named
2.5 to 3.4 times a world-century, in every world; charters come 0.8 to 1.7 times a world-century, in 10 or 11 worlds
of 12, all by reform (no liberty faction won one); reform wars 1.2 to 1.7. No realm took a new form by reform in 300
years (Guild Charters come late and a republic must fit the great better by 0.05, which merchants worth a tenth of the
burgher share never make it); the republics standing at 300 are free communes, at most 15% of a world's realms. Elves
stay tribal through 300 years, so they neither take charters nor fight for them. Wars, realms fallen, growth and trade
stay inside rules 25's spread. `ageforge stats --spread` moves 10 measures of about a hundred (chance alone moves about
ten): battles and the war and people events up (the people's events with an interval clear of none: tyrants and their
risings are told), population below the spread (246,000 / 236,000 / 222,000 to 222,000 / 221,000 / 216,000, paired
0.98, interval 0.89 to 1.08), town wealth and trade loads a little down, children a mother up. Risings are 15% more
among the pairs (interval 1.00 to 1.35), inside the spread.

`governance.rs` and `civics.rs` hold the rule in their tests: each act's weight, the temper's multiples, the yearly cap
with risings inside it, the decay and the drip alone, the line told once on crossing 60, fear saturating at 40; the best
fit (a theocracy for priests of its views, the 0.05 margin, the 50 years' settle, a charter for a tyrant or a raised
crown, the 30 years' cooldown, a republic only through its gates), a yielding ruler's charter, a tribal realm under any
pressure taking none, a reform war for a charter that never costs the throne, and the year's pressure. The golden world
and the books on record are stored again (seed 3's books part at year 16, where the slower decay first reaches a
mood; its forty years tell no tyrant). Two tests were mended for the new history, neither by moving a seed:
`tests/agency.rs` plays every hero and checks the deeds of the year (seed 5's first hero dies at sea before her turn,
and the test read the order itself as her deed), and `tests/trade.rs` holds the cut-off town's price to its level only
in the years its own want does not fall (seed 5's town now shrinks without salt, and its price follows its want down).

## Built in Rust only

Systems added after the port live only in the Rust world; the Python engine has no counterpart to check them against.

- `lives.rs`: origins, ambitions and life stories.
- `mind.rs` and `minds.rs` (rules 3): the guilds' Q-networks, the houses' doctrines and the peoples' ambition
  minds. They draw only on `State::mind_rng`, a generator of their own, so the size of a network never reshuffles
  the rest of a world: the networks' first weights, every change to a house's mind, and a guild's choice to try a
  deed at random. Two choices beside the networks still draw on the world's `rng`, as they did before there were
  networks: picking an ambition from the weights a people's mind gives (`lives::choose_ambition`) and a guild's
  pick of a skill branch (`heroes::pick_branch`). A house mind's policy weights are pulled 0.6% towards zero at each
  change, so a long line of minds keeps its spread instead of walking out to doctrines pinned at the ends of their
  range. An ambition not yet
  reached counts as unmet when its holder dies, and glory is reached at 400 renown (it was 1,500, which almost no one
  ever had). A lesson is taught on what the choice saw (kept on the character as `ambition_seen`); an ambition held
  at its floor can still be lifted, each step is clipped, and each lesson pulls the mind 0.2% back towards its seeded
  table, so the easiest ambition leads (21-42% of choices over 2,000 years) without crowding out the rest.
- `explain.rs`: any mind told in words. `State::explain(MindOf::House(h))` and its five siblings (`Realm`, `Guild`,
  `Hero`, `People`, `Person`) answer with an `Explanation`: what the mind sees, its leanings strongest first, what
  it chose, why, and what it has learnt. A reason is found by asking the network again with one thing it sees put
  back to the ordinary. The module only reads: it takes no `&mut`, draws on neither generator, and the snapshot of
  a world is the same bytes before and after (`tests/world.rs`). The numbers a house's leaning moves (the bars for
  relief, tax relief and thrift, the weight of forced loans, the chances of war and peace) are constants in
  `minds.rs`, read by `stewardship.rs` and `war.rs` and told by `explain.rs`, so what a player is told is what the
  rules do. Field names of `Mlp`, `HouseMind`, `AmbitionMind` and `HeroGuild` are part of the snapshot layout and
  are not to be renamed without raising `SNAPSHOT_FORMAT`.
- Crown finance (rules 3): a default is a settlement that leaves half the debt and costs the towns' coin, the
  lenders remember for 25 years, austerity strips the court and pays off regiments, a crisis surtax compounds, and
  monuments, indemnities and dragon tribute are bounded by credit. The Python twin keeps the old rules.
- Magic tiers (rules 3): a tier gained by levelling, a gift or an item is recorded (the port had dropped the check
  on level-up), and the magic gate asks talent 4.5, 5 and 6 at levels 22, 27 and 27 for the fourth, fifth and sixth
  tiers. The Python twin has the same change.
- Great pandemics (rules 3): at most one in 300 years (it was 120), so about one in 550, against the record of one in
  500-800 years in a region. The Python twin has the same change.
- `works.rs`: art, books, heirlooms and monuments, made only by the `artistic` (a new ordinary gene, 1.5% of births).
- Housing and food strain (`economy.rs`): houses decay and are built only as fast as a town's builders, wealth and
  timber or stone allow; crowding lowers births, raises deaths and drives people out; a harvest loses its seed grain
  (yields of three to four and a half to one, by field rotation) and the share eaten by beasts, rats and mould before
  anyone eats, and fertility follows what is eaten. Over 300 to 400 years on 3 seeds the world ends a third to a half as populous,
  with famines in their historical range (8-11 killing over 1,000).
- Settlement (rules 5, `economy.rs`): a town harvests no more than 1.15 times what its people eat (`Town.land_food`
  keeps the whole harvest its land could give), and births and deaths follow what is eaten, granary included. A seat
  takes 15% of its realm's grain on its landmass into its own store (`Town.seat_grain`). The greatest town of each
  landmass, once it holds 3,000, is its grain market and buys up to half the other towns' spare grain, as much as it
  needs. Past 2,000 people a town's deaths rise by 30% for each e-fold of its size (the urban graveyard), so great towns
  grow by people coming in: each year the young leave lean towns
  for better-fed ones in reach, for their seat while it has bread, and for the market. New towns hive off where land is
  short, at least five tiles from another, and before the first year each seat sends its people out to villages about it
  until no town of it is large. On 12 seeds over 300 years
  every median sits in its historical range: growth 0.37-0.57% a year, food per head 0.985, 4.9% of people in towns of
  over 10,000. The Python twin keeps the old rules, so the reference check reports these measures as changed.

- Markets (`goods.rs`, `trade.rs`; rules 5 still, snapshot format 3): every living town is a market for 27 goods
  (`goods::GOODS`: a table of this crate's own, not generated from the Python data). Each year a seller asks its
  price, word of what a good would cost landed is told four times along the open roads, quays and sea lanes, and
  each town short of a good buys from the cheapest seller it has heard of, up to eight links away, over two
  seasons. A seller is priced on its own want and the want of every town that sent to it, and prices move a third
  of the way to the year's each year. **The markets are dark:** they are called from `town_year` after the realm's
  carts and before the towns eat, they draw no random number and they write only `State.trade`, so the golden
  fingerprint did not move and the rules version did not rise. Each effect on the world is a rules version of its
  own: money came first (rules 10, above), then strategic supply (rules 12), then food (rules 13), then the
  chronicle (rules 14, words only), then comforts and materials (rules 15), then merchant houses and trade leagues
  (rules 16), then lots and the gods' market acts (rules 17), then plague along the lanes (rules 18), then coin
  (rules 19).
  Trade is built in Rust only, by the operator's decision of 3 December 2026: the Python twin has no markets and
  is not to be given them, so the reference check has nothing to set these beside.

## Python bugs found while porting

The Rust world fixed these in rules 3; the Python reference still has them, so its numbers for them are the old
behaviour.

- **Fixed in Rust:** **starting relations are indexed by realm, not by people** (`world.Realm.__init__`): `relation` is seeded
  from `BASE_REL` (people against people) as a 4x4 table, but every table of war and peace is indexed by realm
  id. So realms 0-3 start with the Human/Elf/Dwarf/Orc relations whatever their peoples are, and every later
  tribe starts at 0 with everyone. The intent is plainly per people: seed `relation[a][b]` from
  `BASE_REL[people(a)][people(b)]` for every pair of realms.
- **Fixed:** `dynasty.dynasty_year` crashed (`KeyError: None` in `council`) when a ruler died in a plot and the
  crown passed to someone already ruling elsewhere: the second `succeed` call lacked the extinct check the first
  one has. Found on seed 3 near year 200.
- **Fixed in Rust:** **diplomacy pairs every realm only with realms 0-3** (`world.Realm.diplomacy`): the inner loop is
  `for j in range(i + 1, 4)`, so relations drift, border wars break out and wars end by weariness only between the
  first four realm ids and the rest; every other pair reaches war only through `statecraft.ambitions_year`. It
  should be `range(i + 1, self.npol)`.
- **Fixed in Rust:** **dead code in factions** (`titles.factions_year`): the faction's strength is scaled by its leader's martial
  skill and by how long its grievances have hardened, but only after `ratio` is computed, and `fp` is never read
  again, so neither has any effect. Rust now scales before the ratio.

### Deaths and the strong (rules 27, 0.27.0)

**A killing deed never looked at whom it killed.** An execution for a plot, a purge, the watch's gallows, a deposing,
bounty hunters and the gallows of a crushed rising were each a roll that ended a life whatever its strength; a
commander's death in battle, a sinking flagship and a lost succession war were fixed chances. Only fights (monsters,
duels, battles' hit points, the shinobi's needle) weighed strength. An agent played an elven archmage of the tenth
circle (combat rating 121,068, against a crown's force near 1,500) and she was executed in her 47th year for a plot she
never made: plots were attributed by nature to every famous ambitious courtier, played people included
(`research/2026-12-07-ithriel/`).

**Now every killing deed weighs the victim's strength against the force sent** (`fates.rs`). The chance of coming
through is the strength ratio squared over one more:
- an arrest for death sends the crown's force (`crown_force`: 250 retainers, 40 for each measure of the army, and the
  marshal's own rating); the victim submits, flees (their strength doubled) or fights, and one who flees goes into
  exile in another realm, giving up their council seat, duchies and lordships; one who fights free stays and the ruler
  loses face; a deposed ruler who comes through keeps only their life (`come_for`);
- an attempt in the dark (a plotter, a regent, the Quiet Hand) weighs the victim against the killer's strength times
  twelve (`attempt_on`); the shinobi's needle already weighed strength and is unchanged;
- a death in the field (a commander, a ruler leading the host, a succession war's loser, an admiral, a shinobi on a
  mission) is divided by one plus the square of the strength over 500 (`peril`).

Unplayed people answer by temperament: the brave and the wrathful fight; the craven, the paranoid and the ambitious
flee; the rest submit. A played person answers as their hand says (the order `stance`) and plots only by choice (the
order `plot`). Fortune (age, illness, childbirth, plague, storms, curses) is unchanged.

### The spymaster's own plot, and a played person's offices (rules 28, 0.28.0)

**A spymaster could uncover their own plot.** `dynasty::plots` counted every famous or royal courtier who was
ambitious, held a grudge or disliked the ruler as a plotter, the spymaster included, and then let the spymaster
uncover any plotter, themselves included: "Ithriel, spymaster of the Sylvan Court of Yseorien, uncovers a plot;
Ithriel is put to death." The ruler then spared or executed them. The agent playing Ithriel was seated as spymaster in
203 without being told (a played person's view carried no offices), "uncovered" her own plot in 223 (spared on a hook)
and in 247 (executed), and read both as the work of a namesake.

**Now a spymaster does not uncover their own plot**; they may still plot, and murder, like anyone. Leaving them out
of the plotters altogether was measured first and cut the rulers murdered by a tenth (judged on twelve paired seeds:
`research/2026-12-07-ithriel/rules-28-judgement/`). A played person's view now carries the seats they hold at a court
and the offices they have held (`agency::hand_view`, `offices`), and an immersive dispatch says them.
