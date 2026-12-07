//! The whole world in one struct, and the acts that set it up: resources, ruins, the first tribes.

use std::collections::HashSet;

use crate::climate::Climate;
use crate::geography::Map;
use crate::grid::Grid;
use crate::people::*;
use crate::rng::Pcg64;
use crate::tables::*;

/// The side of a square of the ruins' index, in cells.
const RUIN_SQUARE: usize = 16;

pub struct State {
    pub year: i64,
    pub rng: Pcg64,
    pub map: Map,
    pub res_grid: Grid<i16>,
    pub chars: crate::roll::Roll<Character>,
    pub houses: crate::roll::Roll<House>,
    pub towns: Vec<Town>,
    pub realms: Vec<Realm>,
    pub ruins: crate::roll::Roll<Ruin>,
    pub used_names: HashSet<String>,
    pub blocked: Grid<bool>,
    pub owner: Grid<i64>,
    pub relation: Vec<Vec<f64>>,     // between realms (grown as realms appear)
    pub war: Vec<Vec<bool>>,
    pub truce: Vec<Vec<i64>>,
    pub duchies: std::collections::BTreeMap<DKey, Duchy>,
    pub ktitles: std::collections::BTreeMap<DKey, KTitle>,
    pub breakaways: Vec<(i64, usize, usize, usize)>,
    pub wars: Vec<War>,
    pub war_since: Vec<Vec<i64>>,
    pub weariness: Vec<Vec<f64>>,
    pub armies: Vec<Army>,
    pub next_army: usize,
    pub war_log: Vec<(i64, String, String, String, i64, &'static str, String)>,
    pub battles_fought: Vec<(i64, String, String, String, i64, i64, i64)>,
    pub battle_sides: Vec<(usize, usize)>, // (winner, loser) realm of each battle in battles_fought; NONE for a rising
    pub sieges_won: u32,
    pub people_peak: [usize; 4],
    pub recent_decl: Vec<((usize, String), i64)>,
    pub avenge_goal: (usize, usize, usize),
    pub items: crate::roll::Roll<crate::people::Item>,
    pub monsters: crate::roll::Roll<crate::people::Monster>,
    pub guilds_soc: Vec<crate::people::SocGuild>,
    pub eco: crate::ecology::Ecology,
    pub town_dist: Grid<f64>,
    pub sovereign_line: Vec<(i64, String, String)>,
    pub calamity_log: Vec<(String, i64, i64, String)>,
    pub last_cal: Vec<(i32, i64)>,
    pub gates: Option<crate::monsters::Gates>,
    pub gate_history: Vec<(i64, i64, String, u32)>,
    pub dungeon_log: Vec<(i64, usize, String, String, usize)>,
    pub slain: u32,
    pub god_harvest: Vec<(usize, f64, i64)>,
    pub hero_guilds: Vec<crate::heroes::HeroGuild>,
    pub acted: Vec<usize>,
    pub people_tier: [i64; 4],
    pub world_tier: i64,
    pub tier_events: Vec<(i64, usize, i64, &'static str)>,
    pub rites: Vec<(i64, usize, &'static str)>,
    pub hall: crate::wardens::Hall,
    pub myths: Vec<(i64, String, String)>,
    pub curses: Vec<crate::legends::Curse>,
    pub cycles: Vec<crate::legends::Cycle>,
    pub materials: Vec<crate::legends::Material>,
    pub watch: Vec<usize>,
    pub corrupted: Grid<bool>,
    /// What the land was before a dominion turned it to swamp or desert (-1 where it never did), so it can mend.
    pub scar: Grid<i8>,
    pub books: Vec<(usize, &'static str, f64, String, usize)>,               // pending: (realm, category, amount, note, who)
    pub ledger: std::collections::BTreeMap<(i64, usize), Vec<(&'static str, f64)>>,
    pub tx: Vec<(i64, usize, &'static str, f64, String, usize)>,
    pub phase_times: Vec<(&'static str, f64)>,
    /// Ids of the living, in id order (so a scan over it meets people in the same order as one over `chars`).
    /// Rebuilt each year; births are appended; the dead stay until the next rebuild, so readers still check `alive`.
    pub living: Vec<usize>,
    /// Open-sea cells far from any shore, where sea monsters rise (the map's seas never change).
    pub deep_sea: Vec<(usize, usize)>,
    /// Art, books, heirlooms and monuments (works.rs).
    pub works: crate::roll::Roll<crate::works::Work>,
    /// The beasts alive, in the order of their ids (a dead one stays on it until the year turns): what a hero or a
    /// town looking for a beast walks, in place of every beast in memory. Never written (`rebuild_living`).
    pub beasts: Vec<usize>,
    /// The ruins by square of the map (`RUIN_SQUARE` cells a side), each square in the order of their ids; empty
    /// until it is asked for, and after the roll of ruins forgets. Never written.
    pub ruin_squares: Vec<Vec<u32>>,
    /// Monuments being built: (realm, town, designer, title, subject, quality, cost left, years stalled).
    pub monument_works: Vec<(usize, usize, usize, String, String, f64, f64, u32)>,
    pub tribes: Vec<crate::tongues::Tribe>,
    pub concord: usize,
    pub concord_next: usize,
    pub concord_waiting_child: bool,
    pub concord_line: Vec<crate::tongues::ConcordLife>,
    pub clans: Vec<crate::shinobi::Clan>,
    pub clan_rivalry: Vec<((usize, usize), f64)>,
    pub clan_war: Vec<((usize, usize), i64)>,
    pub clan_truce: Vec<((usize, usize), i64)>,
    pub first_clan: usize,
    pub havens: Vec<crate::sea::Haven>,
    pub pirates: Vec<usize>,
    pub pirate_king: usize,
    pub pirate_kings: Vec<(i64, usize)>,
    pub piracy: Vec<f64>,
    pub sea_terror: Vec<f64>,
    pub naval_battles: Vec<(i64, String, String, String, &'static str, &'static str)>,
    pub dragon_riders: Vec<(i64, usize, String, &'static str)>,
    pub merges: Vec<(i64, usize, &'static str, String)>,
    pub religions: Vec<crate::people::Religion>,
    pub item_names: std::collections::HashSet<String>,
    pub greatest: Vec<(&'static str, usize)>,
    pub stats_defaults: Vec<(i64, usize)>,
    pub stats_forced: Vec<(i64, usize)>,
    pub mined: f64,
    pub bankruptcies: Vec<(i64, usize)>,
    pub risings: Vec<(i64, usize, usize, &'static str)>,
    pub epidemics: Vec<crate::people::Epidemic>,
    pub last_pandemic: i64,
    pub last_plague: i64,
    pub log: Vec<(i64, bool, String)>, // (year, minor, text)
    /// The kind of each entry of `log`, index for index (`prose::KINDS`).
    pub log_kind: Vec<&'static str>,
    pub climate: Climate,
    pub blight: i64,
    pub cultures: Vec<crate::people::Culture>,
    pub famines: Vec<(i64, usize, f64)>,
    pub migrants: f64,
    /// The world's people at the end of each year (index 0 is year 1): the calibration book reads growth off it.
    pub pop_log: Vec<f64>,
    pub grain_moved: f64,
    /// Town-years in which food bought from the markets lessened a famine, and in which it kept one away (totals for checking).
    pub fed_famines: [u64; 2],
    /// The coin books of the crowns that strike coin (rules 19), over the world's life: coin paid into their towns as
    /// wages and for works, coin taken in from them as taxes, and towns' debts for goods written off (`State::coin_round`).
    pub coin_books: [f64; 3],
    /// The books of the grain stores rules 24 added, over the world's life, in mouths fed: for the merchants' stores
    /// (`Town::merchant_grain`) and the crowns' granaries (`Realm::public_grain`), what was bought into them, sold out of
    /// them, lost in them and dropped with a fallen town or an ended realm. Each store held before and bought is what it
    /// holds now, sold, lost and dropped (`economy.rs` `stores_year`).
    pub store_books: [[f64; 4]; 2],
    /// The minds' own generator (`mind`): network weights, mutation and exploration draw from it, never from `rng`.
    pub mind_rng: Pcg64,
    /// Each realm's policy this year, read from its ruling house's mind (`minds::POLICY`); zero is the old rules.
    pub policy: Vec<[f64; crate::minds::POLICY_N]>,
    /// The people played from outside the world, by person, and the orders they stand under (`agency`).
    pub hands: crate::agency::Hands,
    /// What each people has learned about which ambitions its young can reach (`minds::AmbitionMind`).
    pub ambition_minds: Vec<crate::minds::AmbitionMind>,
    /// Doctrines that turned: (year, house, realm, what changed).
    pub doctrine_turns: Vec<(i64, usize, usize, String)>,
    /// Towns each realm has founded (world.founded): the first three and every twenty-fifth are told.
    pub founded_by: Vec<u32>,
    /// The towns of each realm, by realm id, in id order: every town that is the realm's now, and perhaps some that
    /// were (they are checked on reading and swept each year). `alive_towns_of` and `capital_of` read it instead of
    /// walking every town ever founded. A town enters it in `add_town`; a town changes realm only by `set_town_realm`.
    pub realm_towns: Vec<Vec<usize>>,
    /// Set if a town was ever given a realm id the index cannot hold; the lookups then walk every town, as before.
    pub realm_towns_partial: bool,
    /// The markets (`trade`): every living town's stock and price of each good, and the year's flows.
    pub trade: crate::trade::Trade,
    /// How long the dead and the lost are remembered, in years (`memory.rs`); 0 for a world that forgets nothing.
    pub memory_years: i64,
    /// How much has been forgotten, so the totals of a long world still count it.
    pub forgotten: crate::memory::Forgotten,
    /// The towns and realms the remembered named at the last look (`memory.rs`).
    pub named: crate::memory::Named,
    /// Working results kept between years. Never written.
    pub scratch: crate::memory::Scratch,
}

impl State {
    /// Add the time since `t` to a sub-phase's running total (`World.phase_times`).
    pub fn rebuild_living(&mut self) {
        // the living are the kept who live: the old living and those entered since, never the whole roll
        let from = self.living.last().map_or(0, |&l| l + 1);
        let mut living: Vec<usize> = self.living.iter().copied().filter(|&i| self.chars[i].alive).collect();
        living.extend((from..self.chars.len()).filter(|&i| self.chars[i].alive));
        self.living = living;
        self.beasts = self.monsters.ids().filter(|&m| self.monsters[m].alive).collect();
    }

    /// Enter town `t` under realm `k` in the towns-by-realm index, keeping the realm's towns in id order.
    fn note_town_realm(&mut self, t: usize, k: usize) {
        if k > self.realms.len() + 4096 { self.realm_towns_partial = true; return; }
        if self.realm_towns.len() <= k { self.realm_towns.resize(k + 1, vec![]); }
        let v = &mut self.realm_towns[k];
        if let Err(at) = v.binary_search(&t) { v.insert(at, t); }
    }

    /// Give a town to another realm. The only way a town's realm changes, so the towns-by-realm index stays whole.
    pub fn set_town_realm(&mut self, t: usize, k: usize) {
        self.towns[t].realm = k;
        self.note_town_realm(t, k);
    }

    /// Drop from the towns-by-realm index the towns that fell or changed hands (each year; it changes no answer).
    pub fn sweep_realm_towns(&mut self) {
        let towns = &self.towns;
        for (k, v) in self.realm_towns.iter_mut().enumerate() { v.retain(|&t| towns[t].alive && towns[t].realm == k); }
    }

    pub fn sub_tick(&mut self, name: &'static str, t: std::time::Instant) {
        let d = t.elapsed().as_secs_f64();
        match self.phase_times.iter_mut().find(|x| x.0 == name) { Some(x) => x.1 += d, None => self.phase_times.push((name, d)) }
    }

    /// This year's weather and harvest.
    pub fn weather_year(&mut self) {
        let towns: Vec<((usize, usize), f64, String)> =
            self.towns.iter().filter(|t| t.alive).map(|t| (t.pos, t.pop, t.name.clone())).collect();
        let said = self.climate.year(self.year, &mut self.rng, &towns, self.blight > 0);
        for (text, minor) in said { self.say("nature", text, minor); }
    }

    /// Record an event under its kind (one of `prose::KINDS`). The kind is the teller's, given where the line is
    /// written, so the chronicle's filter never has to guess it from the words.
    pub fn say(&mut self, kind: &'static str, text: String, minor: bool) {
        debug_assert!(crate::prose::KINDS.contains(&kind), "unknown kind of event: {kind}");
        self.log.push((self.year, minor, crate::prose::sentence(text)));
        self.log_kind.push(kind);
    }

    /// A fresh name from syllables, never used before in this world (world.Realm.name).
    pub fn name(&mut self, a: &[&str], b: &[&str]) -> String {
        for tries in 0..400 {
            let mut n = rng_pick(&mut self.rng, a).to_string();
            if tries >= 100 {
                n.push_str(&rng_pick(&mut self.rng, a).to_lowercase());
            }
            n.push_str(rng_pick(&mut self.rng, b));
            if self.used_names.insert(n.clone()) {
                return n;
            }
        }
        let n = format!("{}{} {}", rng_pick(&mut self.rng, a), rng_pick(&mut self.rng, b), self.used_names.len());
        self.used_names.insert(n.clone());
        n
    }

    pub fn place_resources(&mut self) {
        let (h, w) = (self.map.h, self.map.w);
        let mut grid = Grid::new(h, w, -1i16);
        for (i, r) in RESOURCES.iter().enumerate() {
            for cell in 0..h * w {
                let t = self.map.terrain.v[cell];
                let land = t != OCEAN;
                let mana = self.map.mana.v[cell];
                let ok = r.terrains.iter().any(|&code| match code {
                    -1 => self.map.coast.v[cell],
                    -2 => land && mana > 0.6,
                    -3 => t == FOREST && mana > 0.4,
                    k => t as i32 == k,
                });
                let draw = self.rng.random();
                if ok && draw < r.chance && grid.v[cell] < 0 {
                    grid.v[cell] = i as i16;
                }
            }
        }
        self.res_grid = grid;
    }

    pub fn place_ruins(&mut self) {
        let land: Vec<usize> = (0..self.map.h * self.map.w)
            .filter(|&i| { let t = self.map.terrain.v[i]; t != OCEAN && t != MOUNTAIN }).collect();
        let big = self.map.lands.iter().filter(|l| l.kind != "isle").count().max(1);
        for _ in 0..12 * big / 2 {
            let cell = land[self.rng.integers(0, land.len() as i64) as usize];
            let name = format!("the ruins of {}", self.name(&["Ny", "Aza", "Quel", "Oro", "Tes", "Vael", "Hy", "Esk"],
                                                            &["thar", "marath", "lorn", "essa", "vane", "dor", "ul", "ith"]));
            let riches = self.rng.integers(3, 9);
            let depth = self.rng.uniform(1.0, 4.0);
            self.add_ruin(Ruin::new(name, (cell / self.map.w, cell % self.map.w), riches, depth));
        }
    }

    /// Nothing is founded within 3.5 cells of a town: it holds that ground.
    fn hold_ground(&mut self, (r, c): (usize, usize)) {
        let (h, w) = (self.map.h, self.map.w);
        for rr in r.saturating_sub(3)..(r + 4).min(h) {
            for cc in c.saturating_sub(3)..(c + 4).min(w) {
                if ((rr as f64 - r as f64).hypot(cc as f64 - c as f64)) <= 3.5 { self.blocked.set(rr, cc, true); }
            }
        }
    }

    /// A fallen town gives its ground back, less what its living neighbours hold. Until rules 6 a town held its
    /// ground for ever, fallen or not: by year 3,000 the ruins of two thousand towns held 95% of the land, almost
    /// nothing could be founded, and every town lost was lost for good.
    pub fn reopen_ground(&mut self, s: usize) {
        let (r, c) = self.towns[s].pos;
        let (h, w) = (self.map.h, self.map.w);
        for rr in r.saturating_sub(3)..(r + 4).min(h) { for cc in c.saturating_sub(3)..(c + 4).min(w) { self.blocked.set(rr, cc, false); } }
        for t in 0..self.towns.len() {
            let (tr, tc) = self.towns[t].pos;
            if t != s && self.towns[t].alive && tr.abs_diff(r) <= 7 && tc.abs_diff(c) <= 7 { self.hold_ground((tr, tc)); }
        }
    }

    /// The beasts on the list of the living (`beasts`): every living beast is among them, in the order of their
    /// ids, and one that died this year may be, so who asks still asks whether it lives.
    pub fn alive_beasts(&self) -> impl Iterator<Item = &crate::people::Monster> + '_ { self.beasts.iter().map(|&m| &self.monsters[m]) }

    /// A ruin joins the roll; its id.
    pub fn add_ruin(&mut self, r: Ruin) -> usize {
        let id = self.ruins.len();
        if !self.ruin_squares.is_empty() { let q = self.ruin_square(r.pos); self.ruin_squares[q].push(id as u32); }
        self.ruins.push(r);
        id
    }

    fn ruin_across(&self) -> usize { self.map.w / RUIN_SQUARE + 1 }
    fn ruin_square(&self, pos: (usize, usize)) -> usize { (pos.0 / RUIN_SQUARE) * self.ruin_across() + pos.1 / RUIN_SQUARE }

    /// Sort the ruins into their squares, if they are not: before a pass in which many ask for the ruin nearest them.
    pub fn square_ruins(&mut self) {
        if !self.ruin_squares.is_empty() { return; }
        let mut sq = vec![vec![]; (self.map.h / RUIN_SQUARE + 1) * self.ruin_across()];
        for r in self.ruins.ids() { sq[self.ruin_square(self.ruins[r].pos)].push(r as u32); }
        self.ruin_squares = sq;
    }

    /// The ruins within `reach` cells of `pos` at most (and some a little further), in no order; every ruin when
    /// the squares are not sorted.
    pub fn ruins_near(&self, pos: (usize, usize), reach: f64, mut f: impl FnMut(usize)) {
        if self.ruin_squares.is_empty() { for r in self.ruins.ids() { f(r); } return; }
        let (n, across) = (reach.ceil() as usize, self.ruin_across());
        let (r0, r1) = (pos.0.saturating_sub(n) / RUIN_SQUARE, ((pos.0 + n) / RUIN_SQUARE).min(self.map.h / RUIN_SQUARE));
        let (c0, c1) = (pos.1.saturating_sub(n) / RUIN_SQUARE, ((pos.1 + n) / RUIN_SQUARE).min(across - 1));
        for rr in r0..=r1 { for cc in c0..=c1 { for &r in &self.ruin_squares[rr * across + cc] { f(r as usize); } } }
    }

    pub fn add_town(&mut self, realm: usize, pos: (usize, usize), pop: f64, capital: bool) -> usize {
        let cu = self.realms[realm].people;
        let [a, b] = TOWN_SYL[cu];
        let name = self.name(a, b);
        let (r, c) = pos;
        let (h, w) = (self.map.h, self.map.w);
        let mut port = false;
        for rr in r.saturating_sub(1)..(r + 2).min(h) {
            for cc in c.saturating_sub(1)..(c + 2).min(w) {
                port |= self.map.coast.at(rr, cc);
            }
        }
        self.hold_ground(pos);
        // a new town takes the place on the roll of one long fallen, if there is one (`memory.rs`)
        let free = self.free_town();
        let id = free.unwrap_or(self.towns.len());
        if free.is_some() { self.clear_town_place(id); }
        self.note_town_realm(id, realm);
        let town = Town { id, name, realm, culture: cu, pos, pop, wealth: 30.0, walls: capital as u32,
                               alive: true, founded: self.year, capital, landmass: self.map.landmass.at(r, c), port,
                               cells: 0, magic: 0.0, soil: 1.0, granary: None, food: 0.0, food_prod: pop, famine: 0.0,
                               hunger_dead: 0.0, lord_mod: 1.0, res_food: 0.0, res_wealth: 0.0, jobs: [0.0; 7],
                               jobless: 0.0, farm_fill: 1.0, labour_short: 0.0, skill: None, arcane: 0.0,
                               labour_value: 0.0, income: 0.0, housing: None, crowded: 0.0, stock: [0.0; 3],
                               cls: [(0.0, 0.0, 0.0); 3], poverty: 0.0, econ_mood: 0.0, bld: [0; 8], relief: 0,
                               coin: None, garrison: 0.0, trade_gain: 0.0, real_income: 0.0, bullion: 0.0, burghers: 0.08,
                               mood_p: None, mood_b: 10.0, rising: None, rallied: 0.0, immune: 0.0, sick_now: 0.0, crime: 0.1, duchy: None, faith: vec![(cu, 1.0)], lord: NONE, occupied_by: NONE, trade: 0.0, guard: 0.0, threat: 0.0, raided: None, raided_by: NONE, raided_year: -99, game: 0.0, curse_mult: 1.0, colony: false, metropole: NONE, land_value: 0.0, seat_grain: 0.0, land_food: pop , fell: 0, fed: 0.0, merchant_grain: 0.0 };
        if free.is_some() { self.towns[id] = town; } else { self.towns.push(town); }
        id
    }

    /// A living realm of the given people, drawn at random (any living realm when that people has none), for someone
    /// born outside the courts: a clan recruit, a speaker of the Four Tongues, a new pirate. Their callers used to
    /// pass the people's index where a realm's belongs, which made everyone a subject of realms 0 to 3 (the people
    /// founded first) and, with fewer than four realms, no subject of any realm at all.
    pub fn realm_of_people(&mut self, people: usize) -> usize {
        let living: Vec<usize> = (0..self.realms.len()).filter(|&k| !self.realms[k].extinct).collect();
        let own: Vec<usize> = living.iter().copied().filter(|&k| self.realms[k].people == people).collect();
        let pool = if own.is_empty() { &living } else { &own };
        if pool.is_empty() { return 0; }
        pool[self.rng.integers(0, pool.len() as i64) as usize]
    }

    /// A person is born (characters.make_character): genes from the parents and the world, personality, the
    /// eight attributes, prowess, talent, span, first class, skills, legacy and perhaps a gift.
    pub fn make_character(&mut self, realm: usize, born: i64, female: Option<bool>, father: usize, mother: usize,
                          house: usize) -> usize {
        let female = female.unwrap_or_else(|| self.rng.random() < 0.5);
        let people = self.realms.get(realm).map(|k| k.people).unwrap_or(realm);
        let name = first_name(&mut self.rng, people, female);
        let parents: Vec<usize> = [father, mother].into_iter().filter(|&p| p != NONE).collect();
        let rng = &mut self.rng;
        let mut genetic: Vec<usize> = Vec::new();
        let mut pool: Vec<usize> = Vec::new();
        for &p in &parents {
            for &g in &self.chars[p].genetic {
                if !pool.contains(&g) { pool.push(g); }
            }
        }
        for &t in &pool {
            if GENETIC[t].starts_with("half-") || BLOODLINES.contains(&t) { continue; }
            let both = parents.len() == 2 && parents.iter().all(|&p| self.chars[p].has(t));
            if rng.random() < if both { 0.8 } else { 0.45 } { genetic.push(t); }
        }
        for &(t, f) in GENETIC_FREQ.iter() {
            if rng.random() < f && !genetic.contains(&t) { genetic.push(t); }
        }
        for &(a, b) in OPPOSED.iter() {
            if genetic.contains(&a) && genetic.contains(&b) { genetic.retain(|&x| x != b); }
        }
        // power genes: carried unseen, shown sometimes (lineage.inherit_power_genes)
        let mut latent = Vec::new();
        for &g in BLOODLINES.iter() {
            let shown = parents.iter().filter(|&&p| self.chars[p].has(g)).count();
            let carried = parents.iter().filter(|&&p| self.chars[p].latent.contains(&g)).count();
            if shown == 0 && carried == 0 { continue; }
            let p_carry = 1.0 - (1.0f64 - if shown > 0 { 0.75 } else { 0.0 }).powi(shown as i32) * 0.5f64.powi(carried as i32);
            if rng.random() >= p_carry { continue; }
            let p_show = if shown == 2 { 0.45 } else if shown > 0 { 0.3 } else { 0.12 };
            if rng.random() < p_show { genetic.push(g) } else { latent.push(g) }
        }
        if parents.len() == 2 && self.chars[father].people != self.chars[mother].people {
            let other = if self.chars[father].people != people { self.chars[father].people } else { self.chars[mother].people };
            genetic.push(gene(&format!("half-{}", ADJ[other])));
        }
        // personality: four of the axes, sometimes echoing a parent
        let n_axes = PERSONALITY.len() / 2;
        let mut axes: Vec<usize> = (0..n_axes).collect();
        for i in 0..4 {
            let j = i + rng.integers(0, (n_axes - i) as i64) as usize;
            axes.swap(i, j);
        }
        let mut personality = Vec::new();
        for &ax in &axes[..4] {
            let (a, b) = (2 * ax, 2 * ax + 1);
            let inherited: Vec<usize> = parents.iter().flat_map(|&p| self.chars[p].personality.iter().copied())
                .filter(|&t| t == a || t == b).collect();
            if !inherited.is_empty() && rng.random() < 0.35 {
                personality.push(inherited[rng.integers(0, inherited.len() as i64) as usize]);
            } else {
                personality.push(if rng.random() < 0.5 { a } else { b });
            }
        }
        let mut attrs = [0.0f64; 6];
        for (i, a) in attrs.iter_mut().enumerate() {
            let mut base = rng.normal(5.0, 2.0);
            if !parents.is_empty() {
                base = 0.5 * base + 0.5 * parents.iter().map(|&p| self.chars[p].attrs[i]).sum::<f64>() / parents.len() as f64;
            }
            *a = base;
        }
        let mut prowess = PROWESS_BASE[people] + rng.normal(0.0, 3.0);
        let mut talent = TALENT_BASE[people] + rng.normal(0.0, 1.1);
        if !parents.is_empty() {
            let inh: f64 = parents.iter().map(|&p| {
                let c = &self.chars[p];
                c.talent - c.genetic.iter().map(|&g| GENETIC_FX[g][7]).sum::<f64>()
            }).sum::<f64>() / parents.len() as f64;
            talent = 0.5 * talent + 0.5 * inh;
        }
        let mut life = LIFESPAN[people] * rng.uniform(0.85, 1.15);
        if genetic.iter().any(|&g| GENETIC[g].starts_with("half-")) {
            let other = if self.chars[father].people != people { self.chars[father].people } else { self.chars[mother].people };
            life = 0.5 * life + 0.5 * LIFESPAN[other];
        }
        for &g in &genetic {
            let fx = GENETIC_FX[g];
            for i in 0..6 { attrs[i] += fx[i]; }
            prowess += fx[6];
            talent += fx[7];
            life *= fx[8];
        }
        for &t in &personality {
            for i in 0..6 { attrs[i] += PERSONALITY_FX[t][i]; }
        }
        for a in attrs.iter_mut() { *a = a.max(0.0).round(); }
        talent = talent.clamp(0.0, 10.0);
        let cls = pick_class(rng, people, talent, &[]);
        // skills and the eight attributes (skills.init_skills)
        let mut attributes = [0.0f64; 8];
        for (i, a) in attributes.iter_mut().enumerate() {
            *a = rng.integers(30, 46) as f64 + RACE_ATTR[people][i];
        }
        if genetic.contains(&gene("strong")) || genetic.contains(&gene("titanblood")) { attributes[0] += 10.0; }
        if genetic.contains(&gene("genius")) { attributes[1] += 10.0; }
        if genetic.contains(&gene("comely")) || genetic.contains(&gene("silver-tongued")) { attributes[6] += 8.0; }
        let mut skills: Vec<f64> = (0..SKILLS.len()).map(|i| rng.integers(3, 13) as f64 + RACE_SKILL[people][i]).collect();
        for &s in CLASS_SKILLS[cls] { skills[s] += 12.0; }
        // legacy: half of each parent's (lineage.inherit_legacy)
        let mut legacy: Vec<(usize, f64)> = Vec::new();
        for &p in &parents {
            for &(kind, pts) in &self.chars[p].legacy {
                match legacy.iter_mut().find(|x| x.0 == kind) {
                    Some(x) => if pts * 0.5 > x.1 { x.1 = pts * 0.5 },
                    None => legacy.push((kind, pts * 0.5)),
                }
            }
        }
        let religion = if mother != NONE { self.chars[mother].religion } else if father != NONE { self.chars[father].religion } else { people };
        let id = self.chars.len();
        let mut c = Character {
            id, name, people, realm, female, born, house, father, mother, spouse: NONE, children: vec![],
            genetic, latent, personality, attrs, prowess, talent, life, classes: vec![(cls, 1)], level: 1, xp: 0.0,
            hp: 100.0, renown: 0.0, branch: vec![], capstones: vec![], attributes, skills, legacy, legitimacy: None,
            tyranny: 0.0, regnal: None, ruled: None, gift: None, religion, hero: false, undead: false, built: 0,
            disgraced_until: 0, titles: vec![], memories: vec![], deeds: vec![], perks: vec![], skill_progress: [0.0; 8],
            battle_arts: 0, lost_art: false, custom: false, concord: false, health: 5.0, epithet: None, duchies: vec![], op_bias: None, view_noise: None, profession: None, lordships: vec![], happy: 0.0, relations: vec![], rival_ruler: NONE, hooks: vec![], rival: NONE, stress: 0.0, loves: vec![], loved_by: vec![],
            vendettas: vec![], grief: 0.0, coping: vec![], pet: None, orientation: 0, affair: NONE, items: vec![], fame: vec![],
            bounty: 0.0, jailed_until: 0, education: None, ls_xp: 0.0, perk_list: vec![], practice: 0, tutored: 0.0, trained_in: None,
            marks: vec![], clan: NONE, element: None, last_deed: None, rite_ready: 0, peak_cr: 0.0, seal: None, merit: 0.0,
            party: NONE, pending: None, kills: 0, beyond_ready: 0, posted: 0.0, beast: None, merged: None, tongues: vec![], high_art: None, tribe: NONE,
            last_peace: -99, ki: 0.0, currents: vec![], sarts: vec![], srank: 0, missions: 0, pirate: false, ship: (String::new(), 0, 0), haven: 0,
            infamy: 0.0, marque: NONE, resume: vec![], guilds: vec![], guild_rank: None, extra: [0.0; 6], alive: true, died: None, cause: None, home: NONE,
            gold: 0.0, origin: "", origin_story: String::new(), birthplace: NONE, ambition: "", ambition_met: None, ambition_judged: false, ambition_seen: 0, orphan: false,
            orphaned_by: NONE, tracked: false, journal: vec![], in_trust: vec![], former: vec![],
        };
        // a gift (arcana.maybe_gift)
        if self.rng.random() < GIFT_CHANCE[0] {
            let g = self.rng.integers(0, GIFTS.len() as i64) as usize;
            c.gift = Some(g);
            match GIFTS[g] {
                "Iron Skin" => c.prowess += 8.0,
                "Unfailing Memory" => c.talent = (c.talent + 1.5).min(10.0),
                "Silver Tongue" => c.attrs[0] += 4.0,
                "Born Captain" => c.attrs[1] += 4.0,
                "Seer's Eye" => c.attrs[3] += 4.0,
                "Beastspeech" if !c.has(gene("beastspeaker")) => { c.genetic.push(gene("beastspeaker")) },
                _ => {}
            }
        }
        c.health = 5.0 + if c.has(gene("hale")) { 1.0 } else { 0.0 } - if c.has(gene("sickly")) { 2.0 } else { 0.0 } + self.rng.normal(0.0, 0.5);
        c.orientation = self.rng.weighted(&[0.86, 0.05, 0.09]) as u8;
        self.chars.push(c);
        self.living.push(id);
        if father != NONE { self.chars[father].children.push(id); }
        if mother != NONE { self.chars[mother].children.push(id); }
        id
    }

    /// Experience, levels and skill points (characters.gain_xp and spend_point).
    pub fn gain_xp(&mut self, cid: usize, xp: f64) {
        let cap = self.chars[cid].level_cap();
        if self.chars[cid].level >= cap || !self.chars[cid].alive { return; }
        self.chars[cid].xp += xp;
        while self.chars[cid].level < cap && self.chars[cid].xp >= xp_needed(self.chars[cid].level) {
            let need = xp_needed(self.chars[cid].level);
            let before_tier = self.tier(&self.chars[cid]);
            let c = &mut self.chars[cid];
            c.xp -= need;
            c.level += 1;
            c.classes.last_mut().unwrap().1 += 1;
            if c.level.is_multiple_of(2) {
                self.spend_point(cid);
            }
            // second and third classes come where the levelled actually live: nobody has ever reached level 38
            if self.chars[cid].level == 30 || self.chars[cid].level == 36 {
                let opts = self.prestige_options(&self.chars[cid]);
                if !opts.is_empty() {
                    let new = opts[self.rng.integers(0, opts.len() as i64) as usize];
                    self.chars[cid].classes.push((new, 0));
                    let name = CLASSES[new].name;
                    let a = if "AEIOU".contains(&name[..1]) { "an" } else { "a" };
                    let text = format!("{} reaches level {} and becomes {a} {name}.", self.who(cid), self.chars[cid].level);
                    self.life(cid, "heroes", format!("Reaches level {} and becomes {a} {name}.", self.chars[cid].level));
                    self.say("heroes", text, false);
                    if name == "Lich" {
                        self.chars[cid].undead = true;
                        let text = format!("**{} casts off the flesh.** A Lich now walks among the {}, and does not age.",
                                           self.who(cid), PEOPLES[self.chars[cid].people]);
                        self.say("magic", text, false);
                    }
                } else {
                    let have: Vec<usize> = self.chars[cid].classes.iter().map(|x| x.0).collect();
                    let (p, t) = (self.chars[cid].people, self.chars[cid].talent);
                    let cls = pick_class(&mut self.rng, p, t, &have);
                    self.chars[cid].classes.push((cls, 0));
                }
            }
            if self.chars[cid].level == LEVEL_CAP_T[1] as u32 {
                let text = format!("**{} reaches the hundred-and-thirtieth level.** The dragon blood has carried them past the summit of mortals.", self.who(cid));
                self.say("heroes", text, false);
            }
            self.tier_rose(cid, before_tier);
        }
    }

    fn spend_point(&mut self, cid: usize) {
        let c = &self.chars[cid];
        let mut options = Vec::new();
        for &(cls, _) in &c.classes {
            if CLASSES[cls].prestige { continue; }
            for b in 0..3 {
                let n = c.branch.iter().find(|x| x.0 == (cls, b)).map(|x| x.1).unwrap_or(0);
                if n < 4 { options.push((cls, b)); }
            }
        }
        if options.is_empty() {
            let caps: Vec<usize> = c.classes.iter().map(|x| x.0).filter(|&k| !CLASSES[k].prestige && !c.capstones.contains(&k)).collect();
            if let Some(&k) = caps.first() { self.chars[cid].capstones.push(k); }
            return;
        }
        let active = c.classes.last().unwrap().0;
        let act: Vec<(usize, usize)> = options.iter().copied().filter(|o| o.0 == active).collect();
        let act = if act.is_empty() { options } else { act };
        let choice = if self.chars[cid].hero { let p = self.chars[cid].people; self.pick_branch(p, &act) } else { act[self.rng.integers(0, act.len() as i64) as usize] };
        let c = &mut self.chars[cid];
        match c.branch.iter_mut().find(|x| x.0 == choice) {
            Some(x) => x.1 += 1,
            None => c.branch.push((choice, 1)),
        }
        let cls = choice.0;
        let full = (0..3).all(|b| c.branch.iter().find(|x| x.0 == (cls, b)).map(|x| x.1).unwrap_or(0) >= 4);
        if full && !c.capstones.contains(&cls) { c.capstones.push(cls); }
    }

    pub fn new_house(&mut self, founder: usize, name: Option<String>) -> usize {
        let f = self.chars[founder].people;
        let name = name.unwrap_or_else(|| { let [a, b] = TOWN_SYL[f]; self.name(a, b) });
        let track = match self.chars[founder].legacy.iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
            Some(&(k, _)) => LEGACY_KINDS[k].to_string(),
            None => rng_pick(&mut self.rng, &["warrior", "ruler", "arcane", "guardian"]).to_string(),
        };
        let id = self.houses.len();
        let legacy = self.chars[founder].legacy.iter().map(|x| x.1).sum::<f64>() * 0.5;
        let origin = format!("founded in year {} by {}", self.year, self.chars[founder].name);
        self.houses.push(House { id, name: HOUSE_STYLE[f].replace("{}", &name), people: f, founder,
                                 founded: self.year, prestige: 0.0, rulers: 0, track, legacy, origin, cursed: false, reign_years: 0, mind: None, parent: NONE,
                                 merchant: (0, NONE) });
        self.chars[founder].house = id;
        id
    }

    /// dynasty.crown for a realm's first ruler; successions come with slice 4.
    pub fn crown(&mut self, k: usize, cid: usize, reason: &str) {
        let kn = self.realms[k].name.clone();
        self.life(cid, "politics", format!("Takes the throne of {kn}."));
        if let Some((held, _, None)) = self.chars[cid].ruled {
            if held != k && !self.realms[held].extinct {
                self.unite_crowns(held, k, cid, reason);
                return;
            }
        }
        let new_dyn = self.chars[cid].house == NONE || self.chars[cid].house != self.realms[k].house;
        let old = self.realms[k].ruler;
        let old_house = if old != NONE { self.chars[old].house } else if !self.realms[k].reigns.is_empty() { self.chars[self.realms[k].reigns.last().unwrap().id].house } else { NONE };
        if new_dyn && old_house != NONE && !self.realms[k].reigns.is_empty() {
            let kin: Vec<usize> = self.living.iter().map(|&i| &self.chars[i]).filter(|m| m.alive && m.house == old_house && m.id != cid).map(|m| m.id).collect();
            for m in kin { self.remember(m, cid, "took my family's throne", -50.0, 0.5); }
        }
        let lead = if new_dyn && !self.realms[k].reigns.is_empty() { "**A new dynasty.** " } else { "" };
        if self.chars[cid].house == NONE {
            let n = self.chars[cid].name.clone();
            self.new_house(cid, Some(n));
        }
        let name = self.chars[cid].name.clone();
        let realm = &mut self.realms[k];
        realm.ruler = cid;
        realm.house = self.chars[cid].house;
        let n = match realm.regnal.iter_mut().find(|x| x.0 == name) {
            Some(x) => { x.1 += 1; x.1 }
            None => { realm.regnal.push((name.clone(), 1)); 1 }
        };
        realm.reigns.push(Reign { id: cid, start: self.year, end: None, how: None, epithet: None, legit: None, tyranny: 0.0 });
        realm.taken = 0;
        realm.lost = 0;
        if reason.contains("seizing") { self.chars[cid].tyranny = (self.chars[cid].tyranny + 30.0).min(100.0); }
        let c = &mut self.chars[cid];
        c.regnal = Some(roman(n));
        c.ruled = Some((k, self.year, None));
        // a ruler belongs to the realm they rule, whatever realm they were born in
        c.realm = k;
        c.hero = false;
        let h = c.house;
        self.houses[h].rulers += 1;
        // the house's mind passes to the new ruler, a little changed (minds::HouseMind)
        self.mind_on_reign(h, k, cid);
        // legitimacy at the crowning (governance.on_crown)
        const CROWN_BASE: [(&str, f64); 12] = [("by right of birth", 70.0), ("as eldest", 68.0), ("chosen by the great of the realm", 62.0),
            ("by strength of arm", 55.0), ("the first of the line", 75.0), ("raised up when the line failed", 45.0),
            ("after a war for the throne", 40.0), ("seizing the throne from the cradle", 12.0), ("a nobody raised up", 30.0),
            ("overthrowing", 35.0), ("leading the war of independence", 52.0), ("restored when the dark was cast down", 70.0)];
        let base = CROWN_BASE.iter().find(|(k, _)| reason.starts_with(k) || reason.contains(k)).map(|x| x.1).unwrap_or(50.0);
        let ruler_kind = LEGACY_KINDS.iter().position(|x| *x == "ruler").unwrap();
        let base = base + self.legacy_level(&self.chars[cid], ruler_kind) as f64 * 5.0;
        let renown = self.chars[cid].renown;
        let leg = base + (renown / 60.0).min(15.0) + self.houses[h].prestige / 200.0;
        self.chars[cid].legitimacy = Some(leg.clamp(0.0, 100.0));
        let c = &self.chars[cid];
        let title = self.title_of(cid);
        // `reason` also sets the legitimacy above, so it is told word for word; only the sentence around it varies
        let (who, realm, leg) = (format!("{} {} of {}", c.name, c.regnal.as_ref().unwrap(), self.houses[h].name), self.realms[k].name.clone(), c.legitimacy.unwrap());
        let text = match crate::prose::pick(self.year, cid, k, 3) {
            0 => format!("{lead}{who} is crowned {title} of {realm}, {reason} (legitimacy {leg:.0})."),
            1 => format!("{lead}{}, {who} takes the crown of {realm} as {title} (legitimacy {leg:.0}).", crate::prose::cap(reason)),
            _ => format!("{lead}{} {} a new {title}: {who}, {reason} (legitimacy {leg:.0}).", if lead.is_empty() { crate::prose::cap(&realm) } else { realm.clone() },
                         crate::prose::agree(&realm, "has", "have")),
        };
        self.say("politics", text, false);
    }

    /// The peoples begin on three continents (two share the greatest) as scattered tribes (world.place_capitals).
    pub fn place_capitals(&mut self, per_people: usize) {
        let (h, w) = (self.map.h, self.map.w);
        let mut conts: Vec<(usize, usize)> = self.map.lands.iter().filter(|l| l.kind == "continent").map(|l| (l.id, l.size)).collect();
        conts.sort_by_key(|x| std::cmp::Reverse(x.1));
        if conts.is_empty() {
            let mut all: Vec<(usize, usize)> = self.map.lands.iter().map(|l| (l.id, l.size)).collect();
            all.sort_by_key(|x| std::cmp::Reverse(x.1));
            conts = all;
        }
        let pick = |i: usize| conts[i.min(conts.len() - 1)].0;
        let homes = [pick(0), pick(0), pick(1), pick(2)];
        let mut order = [0usize, 1, 2, 3];
        for i in (1..4).rev() {
            let j = self.rng.integers(0, i as i64 + 1) as usize;
            order.swap(i, j);
        }
        let mut placed: Vec<(usize, usize)> = Vec::new();
        let mut seats: Vec<(usize, (usize, usize))> = Vec::new();
        for (f, lid) in order.into_iter().zip(homes) {
            // food within three cells (box sum), on the home continent, away from the edge and from the other people
            let food = |r: usize, c: usize, t: &Grid<i8>| FOOD[f][t.at(r, c) as usize];
            let mut base = Grid::new(h, w, -1e9f64);
            let size = self.map.lands[lid].size as f64;
            for r in 6..h.saturating_sub(6) {
                for c in 6..w.saturating_sub(6) {
                    if self.map.terrain.at(r, c) == OCEAN || self.map.landmass.at(r, c) != lid as i32 { continue; }
                    if placed.iter().any(|p| ((r as f64 - p.0 as f64).hypot(c as f64 - p.1 as f64)) < size.sqrt() * 0.35) { continue; }
                    let mut s = 0.0;
                    for rr in r - 3..=r + 3 { for cc in c - 3..=c + 3 { s += food(rr, cc, &self.map.terrain); } }
                    base.set(r, c, s);
                }
            }
            let mut mine: Vec<(usize, usize)> = Vec::new();
            for n in 0..per_people {
                let mut best = (-1e8f64, 0usize);
                for i in 0..h * w {
                    let v = base.v[i] + self.rng.random() * 3.0;
                    if v > best.0 {
                        let (r, c) = (i / w, i % w);
                        if mine.iter().any(|p| ((r as f64 - p.0 as f64).hypot(c as f64 - p.1 as f64)) < 10.0) { continue; }
                        best = (v, i);
                    }
                }
                if best.0 <= -1e8 { break; }
                let (r, c) = (best.1 / w, best.1 % w);
                mine.push((r, c));
                if n == 0 {
                    for i in 0..h * w {
                        if ((i / w) as f64 - r as f64).hypot((i % w) as f64 - c as f64) > size.sqrt() * 0.45 { base.v[i] = -1e9; }
                    }
                }
            }
            placed.extend(&mine);
            seats.extend(mine.into_iter().map(|p| (f, p)));
        }
        self.found_kingdoms(&seats);
    }

    /// Every people begins as small tribes: a chief, their kin, a seat, nothing yet above them.
    fn found_kingdoms(&mut self, seats: &[(usize, (usize, usize))]) {
        for (pid, &(f, pos)) in seats.iter().enumerate() {
            let first = seats.iter().position(|s| s.0 == f).unwrap() == pid;
            let color = if first { COLORS[f] } else {
                let mut c = COLORS[f];
                for v in c.iter_mut() { *v = (*v as f64 * self.rng.uniform(0.6, 1.3)).clamp(30.0, 255.0) as u8; }
                c
            };
            self.realms.push(Realm::new(pid, f, String::new(), String::new(), "tribe", "tribal", color, String::new(), 0));
            let pop = self.rng.integers(120, 260) as f64 * crate::economy::SEAT_PEOPLE[f];
            let cap = self.add_town(pid, pos, pop, true);
            let place = self.towns[cap].name.clone();
            let k = &mut self.realms[pid];
            k.name = ["the {} Tribe", "the Kin of {}", "the {} Clans", "the {} Warband"][f].replace("{}", &place);
            k.short = format!("{} of {}", PEOPLES[f], place);
            k.place = place;
            let lm = self.towns[cap].landmass;
            let k = &mut self.realms[pid];
            k.home_land = lm;
            k.known = vec![lm];
            let adult = ADULT[f] as i64;
            let age = adult + self.rng.integers(5, (adult).max(6));
            let ruler = self.make_character(pid, -age, None, NONE, NONE, NONE);
            let house = self.new_house(ruler, None);
            self.houses[house].prestige = 30.0;
            self.gain_xp(ruler, 100.0 + 20.0 * age.min(60) as f64);
            let sp_age = age + self.rng.integers(-5, 6);
            let rf = self.chars[ruler].female;
            let sp = self.make_character(pid, -sp_age, Some(!rf), NONE, NONE, NONE);
            self.chars[ruler].spouse = sp;
            self.chars[sp].spouse = ruler;
            let (dad, mum) = if rf { (sp, ruler) } else { (ruler, sp) };
            for _ in 0..self.rng.integers(1, 3) {
                let kid_age = self.rng.integers(0, (age - adult).max(1));
                let kid = self.make_character(pid, -kid_age, None, dad, mum, house);
                self.gain_xp(kid, 20.0 * kid_age as f64);
            }
            self.houses[house].track = "ruler".into();
            self.houses[house].origin = format!("chiefs of {}, from year 0", self.realms[pid].name);
            self.crown(pid, ruler, "the first of the line");
            let n_age = adult + self.rng.integers(0, 15);
            let n = self.make_character(pid, -n_age, None, NONE, NONE, NONE);
            self.new_house(n, None);
            self.gain_xp(n, 300.0);
        }
        // power bloodlines: two shown, two carried unseen
        let founders: Vec<usize> = self.houses.iter().map(|h| h.founder).collect();
        let mut picks: Vec<usize> = (0..founders.len()).collect();
        for i in (1..picks.len()).rev() {
            let j = self.rng.integers(0, i as i64 + 1) as usize;
            picks.swap(i, j);
        }
        // (a map too small to seat anyone has no founders: the game refuses such a world, so this only keeps founding
        // from dividing by zero before it can say so)
        for (i, (trait_, shown)) in [("dragonblood", true), ("starblood", true), ("titanblood", false), ("elderblood", false)].into_iter().enumerate() {
            if founders.is_empty() { break; }
            let cid = founders[picks[i % founders.len()]];
            let g = gene(trait_);
            if shown {
                let fx = GENETIC_FX[g];
                let c = &mut self.chars[cid];
                if !c.has(g) { c.genetic.push(g); }
                for k in 0..6 { c.attrs[k] += fx[k]; }
                c.prowess += fx[6];
                c.talent = (c.talent + fx[7]).min(10.0);
                c.life *= fx[8];
                let hn = self.houses[self.chars[cid].house].name.clone();
                self.say("magic", format!("It is whispered that {} runs in {}.", trait_.replace("blood", " blood"), hn), false);
            } else if !self.chars[cid].latent.contains(&g) {
                self.chars[cid].latent.push(g);
            }
        }
    }
}

pub fn rng_pick<'a>(rng: &mut Pcg64, xs: &[&'a str]) -> &'a str {
    xs[rng.integers(0, xs.len() as i64) as usize]
}
