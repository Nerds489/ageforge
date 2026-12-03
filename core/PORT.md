# The Rust engine

The game is all Rust: `core/` is the world (its state and every rule that changes it, year by year) and `game/` is
the terminal game, the maps and the books. The original Python engine in `realm_of_ages/` stays as a reference, and
`tools/reference_check.py` compares the two engines' statistics. The history below records how the port was done:
the interface it describes is the one the Python engine used while it still ran the game.

## Architecture (during the port)

- `core/` builds the Python extension `realm_of_ages._core` (`bin/build-core`), which the reference checks still use.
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

The Python engine stays in the tree as the reference the port is checked against; the game no longer runs it.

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
  fingerprint did not move and the rules version did not rise. Each effect on the world (money, strategic supply,
  food, comforts, coin, the chronicle, leagues, plague along the lanes) is to be a rules version of its own.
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
