//! Forgetting: a world of a hundred thousand years cannot keep everyone who ever lived in it.
//!
//! Every few years the world lets go of the long dead and the long lost. It is part of the rules, and it is
//! decided by the world alone (its year and what it holds), so a world grown twice forgets the same things in the
//! same years, and a saved world replays exactly. What is forgotten reads as a shade from then on (`roll.rs`):
//! "one long forgotten", dead, of no house. The totals count the forgotten still (`Forgotten`, and a roll's `len`).
//!
//! Kept whatever their age: the living; the forebears of the living to the third generation, whom the laws of
//! kinship and succession read; everyone who reigned over a realm that still stands; and a thing someone or
//! something still holds.

use std::collections::HashSet;

use crate::people::NONE;
use crate::state::State;

/// How long the dead and the lost are remembered, in years.
pub const HORIZON: i64 = 1000;
/// The world looks for what to forget once in this many years.
const EVERY: i64 = 25;

/// How much a world has forgotten.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Forgotten {
    pub people: u64,
    pub things: u64,
    /// Chronicle entries let go, how many of them were minor, and how many of each kind (in the order of
    /// `prose::KINDS`).
    pub entries: u64,
    pub minor: u64,
    pub kinds: Vec<u64>,
    /// Entries let go from the other records, in the order of `RECORDS`.
    pub records: Vec<u64>,
}

/// The records that keep a window of `memory_years` and a count of what fell out of it.
pub const RECORDS: [&str; 24] = ["realms", "towns", "wars", "battles", "naval battles", "risings", "bankruptcies", "famines", "calamities", "delves", "myths", "payments",
    "merges", "gates", "tiers", "rites", "riders", "pirate kings", "doctrine turns", "breakaways", "sovereigns", "hall", "curses", "epidemics"];

/// The towns and realms that anyone remembered named when the world last looked (`forget_year`), and how many
/// people had been born by then. A new town or realm asking for a place on the roll (`free_town`, `free_realm`)
/// reads this and looks only at the living and at those born since, in place of everyone remembered: the dead do
/// not move house. It is part of the world, and written with it, so a world grown twice or loaded half way gives
/// the same places.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Named {
    pub chars: usize,
    pub towns: Vec<bool>,
    pub realms: Vec<bool>,
}

/// What the world keeps between years to spare working it out again. Never written, and never read before it is
/// checked against the world as it stands.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Scratch {
    /// `threat_year`: each town's place as the rows last saw it (standing, where, which landmass), and for each
    /// living beast of the land how near every town is to it.
    pub threat_towns: Vec<(bool, (usize, usize), i32)>,
    pub threat_rows: Vec<ThreatRow>,
    /// `town_distance`: the standing towns (place on the roll, where) the distance grid was last worked out from, in
    /// roll order. Empty when it is not known (a new world, or one just read).
    pub dist_towns: Vec<(usize, (usize, usize))>,
    /// `goods_year`: the year's ways between the towns, for `plague_year` (`trade::Ways`, which says what year it is for).
    pub ways: crate::trade::Ways,
    /// `governance::grow_tyranny`: this year's ledger of acts, (person, year, tyranny their acts added, of it by risings
    /// crushed). An entry of another year is never read, so a world read back between years loses nothing.
    pub tyranny: Vec<(usize, i64, f64, f64)>,
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct ThreatRow { pub id: usize, pub pos: (usize, usize), pub land: i32, pub reach: f64, pub near: Vec<f64> }

impl Forgotten {
    /// How many entries of a record have been let go.
    pub fn of(&self, record: &str) -> u64 { RECORDS.iter().position(|r| *r == record).and_then(|i| self.records.get(i)).copied().unwrap_or(0) }
    fn add(&mut self, record: &str, n: usize) {
        if self.records.len() < RECORDS.len() { self.records.resize(RECORDS.len(), 0); }
        if let Some(i) = RECORDS.iter().position(|r| *r == record) { self.records[i] += n as u64; }
    }
}

/// Drop the entries older than `before` from the front of a record kept in year order; how many went.
fn drop_old<T>(v: &mut Vec<T>, before: i64, year: impl Fn(&T) -> i64) -> usize {
    let n = v.iter().take_while(|e| year(e) < before).count();
    v.drain(..n);
    n
}

impl State {
    pub fn forget_year(&mut self) {
        if self.memory_years <= 0 || self.year % EVERY != 0 { return; }
        self.forget_people();
        self.forget_houses();
        self.forget_beasts();
        self.forget_works();
        self.forget_ruins();
        self.forget_things();
        self.forget_records();
        self.forget_ties();
        self.name_places();
    }

    /// Note which towns and realms anyone remembered names (`Named`).
    fn name_places(&mut self) {
        let (nt, nk) = (self.towns.len(), self.realms.len());
        let (mut towns, mut realms) = (vec![false; nt], vec![false; nk]);
        for c in self.chars.iter() { Self::name_of(c, &mut towns, &mut realms); }
        self.named = Named { chars: self.chars.len(), towns, realms };
    }

    fn name_of(c: &crate::people::Character, towns: &mut [bool], realms: &mut [bool]) {
        for t in [c.home, c.birthplace].into_iter().chain(c.lordships.iter().copied()) { if t < towns.len() { towns[t] = true; } }
        if c.realm < realms.len() { realms[c.realm] = true; }
        if let Some(r) = c.ruled { if r.0 < realms.len() { realms[r.0] = true; } }
    }

    /// The towns and realms named by anyone remembered: by the last look, by those born since, and by the living.
    fn named_places(&self) -> (Vec<bool>, Vec<bool>) {
        let (nt, nk) = (self.towns.len(), self.realms.len());
        let (mut towns, mut realms) = (self.named.towns.clone(), self.named.realms.clone());
        towns.resize(nt, false);
        realms.resize(nk, false);
        for c in (self.named.chars..self.chars.len()).filter_map(|c| self.chars.get(c)) { Self::name_of(c, &mut towns, &mut realms); }
        for &c in &self.living { Self::name_of(&self.chars[c], &mut towns, &mut realms); }
        (towns, realms)
    }

    /// A house no one remembered belongs to any more: none of the living, none of the dead still kept, no realm
    /// that stands, no curse still lying, no heirloom still in the world. Its last member died a thousand years
    /// ago or more. A branch of it that lives on is a house of its own from now.
    fn forget_houses(&mut self) {
        let n = self.houses.len();
        let mut named = vec![false; n];
        let mut mark = |h: usize| if h < n { named[h] = true; };
        for c in self.chars.iter() { mark(c.house); }
        for k in self.realms.iter().filter(|k| !k.extinct) { mark(k.house); }
        for cu in self.curses.iter().filter(|cu| cu.lifted.is_none()) { mark(cu.house); }
        for w in self.works.iter().filter(|w| w.lost.is_none()) { mark(w.house); }
        let gone: Vec<usize> = self.houses.ids().filter(|&h| !named[h]).collect();
        if gone.is_empty() { return; }
        for h in gone {
            // its name is free again: the bare name under the style of its people
            let name = std::mem::take(&mut self.houses[h].name);
            for style in crate::tables::HOUSE_STYLE {
                let (a, b) = style.split_once("{}").unwrap_or((style, ""));
                if let Some(bare) = name.strip_prefix(a).and_then(|x| x.strip_suffix(b)) { self.used_names.remove(bare); }
            }
            self.houses.forget(h);
        }
        self.houses.settle();
        for h in self.houses.iter_mut() { if h.parent < n && !named[h.parent] { h.parent = NONE; } }
    }

    /// The beasts dead longer than memory. Kept: one a living beast was born of, the body a dominion wears, an
    /// alpha, one watched, the lord of the gates, one a town was raided by or the hall has a notice for.
    fn forget_beasts(&mut self) {
        let (y, before) = (self.year, self.year - self.memory_years);
        for m in self.monsters.iter_mut() { if !m.alive && m.gone == 0 { m.gone = y; } }
        let mut keep: HashSet<usize> = HashSet::new();
        for m in self.monsters.iter().filter(|m| m.alive) { keep.extend(m.parents.iter().copied()); }
        for cy in &self.cycles { keep.insert(cy.monster); }
        for a in &self.eco.alphas { keep.insert(a.0); }
        keep.extend(self.watch.iter().copied());
        if let Some(g) = &self.gates { keep.insert(g.lord); }
        for t in self.towns.iter().filter(|t| t.alive) { keep.insert(t.raided_by); }
        for q in self.hall.quests.iter().filter(|q| q.target.0 == 'm') { keep.insert(q.target.1); }
        let gone: Vec<usize> = self.monsters.ids().filter(|&m| { let mo = &self.monsters[m]; !mo.alive && mo.gone < before && !keep.contains(&m) }).collect();
        if gone.is_empty() { return; }
        for m in gone {
            let name = std::mem::take(&mut self.monsters[m].name);
            let bare = name.split(", ").next().unwrap_or(&name);
            self.used_names.remove(bare.split(" (").next().unwrap_or(bare));
            self.monsters.forget(m);
        }
        self.monsters.settle();
    }

    /// A work lost longer than memory is forgotten: no one is left who knows there was such a thing to look for.
    fn forget_works(&mut self) {
        let before = self.year - self.memory_years;
        // what befell a work longer ago than memory goes with it, all but its making: an heirloom gains a line each
        // time it changes hands, for as long as its house lasts
        for w in self.works.iter_mut() {
            if w.history.len() > 1 && w.history[1].0 < before {
                let mut first = true;
                w.history.retain(|e| std::mem::take(&mut first) || e.0 >= before);
            }
        }
        let gone: Vec<usize> = self.works.ids().filter(|&w| self.works[w].lost.is_some_and(|l| l < before)).collect();
        if gone.is_empty() { return; }
        for w in gone { self.works.forget(w); }
        self.works.settle();
    }

    /// A ruin falls in and grows over when no one has reached its bottom within memory, and it is older than
    /// memory itself: what lay in it is lost with it. One the hall has a notice for, or where a lost work is still
    /// said to lie, stands a while longer.
    fn forget_ruins(&mut self) {
        let (y, before) = (self.year, self.year - self.memory_years);
        for r in self.ruins.iter_mut() { if r.made == 0 { r.made = y; } }
        let mut keep: HashSet<usize> = HashSet::new();
        for q in self.hall.quests.iter().filter(|q| q.target.0 == 'r') { keep.insert(q.target.1); }
        for w in self.works.iter() { keep.insert(w.ruin); }
        let gone: Vec<usize> = self.ruins.ids().filter(|&r| { let ru = &self.ruins[r];
            ru.made < before && !ru.conquests.last().is_some_and(|c| c.0 >= before) && !keep.contains(&r) }).collect();
        if gone.is_empty() { return; }
        for r in gone {
            let name = self.ruins[r].name.clone();
            self.used_names.remove(name.strip_prefix("the ").unwrap_or(&name));
            self.ruins.forget(r);
        }
        self.ruins.settle();
        self.ruin_squares.clear();
    }

    /// What a realm long gone was still said to be to the standing: a mother realm, an overlord, an ally. Its place on
    /// the roll can then be taken (`free_realm`). A town it occupied is free of it from the year it ended
    /// (`war::lift_occupations`, rules 9), so an occupation no longer holds a gone realm's place.
    fn forget_ties(&mut self) {
        let before = self.year - self.memory_years;
        let gone: Vec<bool> = self.realms.iter().map(|k| k.extinct && k.ended.is_some_and(|e| e < before)).collect();
        if !gone.iter().any(|&g| g) { return; }
        let is = |k: usize| k < gone.len() && gone[k];
        for k in self.realms.iter_mut().filter(|k| !k.extinct) {
            if is(k.overlord) { k.overlord = NONE; }
            if is(k.parent) { k.parent = NONE; }
            k.allies.retain(|&a| !is(a));
        }
    }

    /// The chronicle and the other records keep the last `memory_years`; what falls out is counted.
    fn forget_records(&mut self) {
        let before = self.year - self.memory_years;
        let n = self.log.iter().take_while(|e| e.0 < before).count().min(self.log_kind.len());
        if n > 0 {
            if self.forgotten.kinds.len() < crate::prose::KINDS.len() { self.forgotten.kinds.resize(crate::prose::KINDS.len(), 0); }
            for (e, kind) in self.log[..n].iter().zip(&self.log_kind[..n]) {
                if e.1 { self.forgotten.minor += 1; }
                if let Some(i) = crate::prose::KINDS.iter().position(|k| k == kind) { self.forgotten.kinds[i] += 1; }
            }
            self.forgotten.entries += n as u64;
            self.log.drain(..n);
            self.log_kind.drain(..n);
        }
        let n = self.battles_fought.iter().take_while(|e| e.0 < before).count().min(self.battle_sides.len());
        self.battles_fought.drain(..n);
        self.battle_sides.drain(..n);
        self.forgotten.add("battles", n);
        let f = &mut self.forgotten;
        f.add("wars", drop_old(&mut self.war_log, before, |e| e.0));
        f.add("naval battles", drop_old(&mut self.naval_battles, before, |e| e.0));
        f.add("risings", drop_old(&mut self.risings, before, |e| e.0));
        f.add("bankruptcies", drop_old(&mut self.bankruptcies, before, |e| e.0));
        f.add("famines", drop_old(&mut self.famines, before, |e| e.0));
        f.add("calamities", drop_old(&mut self.calamity_log, before, |e| e.1));
        f.add("delves", drop_old(&mut self.dungeon_log, before, |e| e.0));
        f.add("myths", drop_old(&mut self.myths, before, |e| e.0));
        f.add("payments", drop_old(&mut self.tx, before, |e| e.0));
        f.add("merges", drop_old(&mut self.merges, before, |e| e.0));
        f.add("gates", drop_old(&mut self.gate_history, before, |e| e.0));
        f.add("tiers", drop_old(&mut self.tier_events, before, |e| e.0));
        f.add("rites", drop_old(&mut self.rites, before, |e| e.0));
        f.add("riders", drop_old(&mut self.dragon_riders, before, |e| e.0));
        f.add("pirate kings", drop_old(&mut self.pirate_kings, before, |e| e.0));
        f.add("doctrine turns", drop_old(&mut self.doctrine_turns, before, |e| e.0));
        f.add("breakaways", drop_old(&mut self.breakaways, before, |e| e.0));
        f.add("sovereigns", drop_old(&mut self.sovereign_line, before, |e| e.0));
        f.add("hall", drop_old(&mut self.hall.log, before, |e| e.0));
        // curses lifted and sicknesses ended before memory begins
        let n = self.curses.len();
        self.curses.retain(|cu| !cu.lifted.is_some_and(|l| l < before));
        f.add("curses", n - self.curses.len());
        let n = self.epidemics.len();
        self.epidemics.retain(|e| !e.end.is_some_and(|x| x < before));
        f.add("epidemics", n - self.epidemics.len());
        // the ledgers of years out of memory
        self.ledger = self.ledger.split_off(&(before, 0));
        drop_old(&mut self.eco.events, before, |e| e.0);
        drop_old(&mut self.climate.eruptions, before, |e| e.0);
        drop_old(&mut self.climate.history, before, |e| e.0);
    }

    /// The place on the roll of a realm that ended more than `memory_years` ago and that nothing still names: a
    /// new realm may take it. The realms' tables (who is at war with whom, who thinks what of whom) are square in
    /// the length of the roll, and every pass over the realms walks it, so a roll that kept every realm that ever
    /// was would grow a world's year without end. By then the realm's own people, wars and records are out of
    /// memory too. A realm still named by anyone kept, a standing town, a title, a host or a war keeps its
    /// place; a work it held passes to whoever holds the town it stands in, or is lost (`clear_realm_place`).
    pub fn free_realm(&self) -> Option<usize> {
        if self.memory_years <= 0 { return None; }
        let before = self.year - self.memory_years;
        let n = self.realms.len();
        let gone = |k: &crate::people::Realm| k.extinct && k.ended.is_some_and(|e| e < before);
        if !self.realms.iter().any(gone) { return None; }
        let mut named = self.named_places().1;
        let mut mark = |k: usize| if k < n { named[k] = true; };
        for t in self.towns.iter().filter(|t| t.alive) { mark(t.realm); mark(t.occupied_by); }
        for k in self.realms.iter().filter(|k| !k.extinct) { mark(k.overlord); mark(k.parent); for &a in &k.allies { mark(a); } }
        for a in &self.armies { mark(a.realm); mark(a.rebel_of); }
        for w in &self.wars { mark(w.attacker); mark(w.defender); }
        for d in self.duchies.values() { mark(d.ctrl); }
        for t in self.ktitles.values() { mark(t.ctrl); }
        for d in &self.recent_decl { mark(d.0.0); }
        for k in [self.avenge_goal.0, self.avenge_goal.1, self.avenge_goal.2] { mark(k); }
        for m in self.monsters.iter().filter(|m| m.alive) { for t in &m.tributaries { mark(t.0); } for w in &m.wrath { mark(w.0); } }
        (0..n).find(|&k| gone(&self.realms[k]) && !named[k])
    }

    /// The place on the roll of a town that fell more than `memory_years` ago and that nothing still names: a new
    /// town may take it, so the roll of towns is the standing and the lately fallen, not every town there ever was.
    pub fn free_town(&self) -> Option<usize> {
        if self.memory_years <= 0 { return None; }
        let before = self.year - self.memory_years;
        let n = self.towns.len();
        let gone = |t: &crate::people::Town| !t.alive && t.fell < before;
        if !self.towns.iter().any(gone) { return None; }
        let mut named = self.named_places().0;
        let mut mark = |t: usize| if t < n { named[t] = true; };
        for t in self.towns.iter().filter(|t| t.alive) { mark(t.metropole); }
        for &o in &self.owner.v { if o >= 0 { mark(o as usize); } }
        for a in &self.armies { mark(a.home); }
        for m in self.monsters.iter().filter(|m| m.alive) { for b in &m.bounties { mark(b.0); } }
        for cy in &self.cycles { mark(cy.kept_at); }
        for r in self.religions.iter().filter(|r| !r.dead) { mark(r.holy_site); }
        for e in self.epidemics.iter().filter(|e| e.start >= before) { for &t in &e.towns { mark(t); } for f in &e.front { mark(f.0); } }
        for k in self.realms.iter().filter(|k| !k.extinct) { for &t in &k.corrupt_seats { mark(t); } }
        for q in self.hall.quests.iter().filter(|q| q.target.0 == 'x') { mark(q.target.1); }
        (0..n).find(|&t| gone(&self.towns[t]) && !named[t])
    }

    /// Clear what still pointed at the fallen town whose place `t` a new town is about to take: copies of books it
    /// held, its line in the towns-by-realm index, its name. A work that still stood in it is lost with the last
    /// memory of the town.
    pub fn clear_town_place(&mut self, t: usize) {
        self.forgotten.add("towns", 1);
        let (y, was) = (self.year, self.towns[t].name.clone());
        for w in self.works.iter_mut() {
            w.copies.retain(|&x| x != t);
            if w.town != t { continue; }
            w.town = NONE;
            if w.lost.is_none() {
                w.lost = Some(y);
                w.realm = NONE;
                w.history.push((y, format!("lost: {was}, where it stood, is long fallen and no one remembers the way")));
            }
        }
        for v in self.realm_towns.iter_mut() { v.retain(|&x| x != t); }
        let name = std::mem::take(&mut self.towns[t].name);
        self.used_names.remove(&name);
    }

    /// Make the tables ready for the new realm now standing at place `k`: it meets the others as a realm new to
    /// the roll does (`grow_tables`), with no war, truce or weariness left from the realm that stood there.
    pub fn clear_realm_place(&mut self, k: usize) {
        self.forgotten.add("realms", 1);
        // what the realm long gone was still said to hold passes to whoever holds it now, or is lost
        let y = self.year;
        for w in self.works.all() {
            if self.works[w].realm != k || self.works[w].lost.is_some() { continue; }
            let (town, holder) = (self.works[w].town, self.works[w].holder);
            if holder != NONE && self.chars[holder].alive { self.works[w].realm = self.chars[holder].realm; }
            else if town < self.towns.len() && self.towns[town].alive { self.works[w].realm = self.towns[town].realm; }
            else {
                self.works[w].lost = Some(y);
                self.works[w].realm = NONE;
                self.works[w].history.push((y, "lost: the realm that kept it is long gone and no one remembers where it lay".into()));
            }
        }
        let n = self.realms.len();
        for j in 0..n {
            let (pk, pj) = (self.realms[k].people, self.realms[j].people);
            let rel = if j == k { 0.0 } else { crate::tables::BASE_REL[pk][pj] - if pk == pj { 20.0 } else { 0.0 } };
            self.relation[k][j] = rel;
            self.relation[j][k] = if j == k { 0.0 } else { crate::tables::BASE_REL[pj][pk] - if pk == pj { 20.0 } else { 0.0 } };
            self.war[k][j] = false; self.war[j][k] = false;
            self.war_since[k][j] = 0; self.war_since[j][k] = 0;
            self.weariness[k][j] = 0.0; self.weariness[j][k] = 0.0;
            self.truce[k][j] = 0; self.truce[j][k] = 0;
        }
        if let Some(p) = self.policy.get_mut(k) { *p = [0.0; crate::minds::POLICY_N]; }
        if let Some(p) = self.piracy.get_mut(k) { *p = 0.0; }
        if let Some(p) = self.sea_terror.get_mut(k) { *p = 0.0; }
        if let Some(t) = self.realm_towns.get_mut(k) { t.clear(); }
    }

    fn forget_people(&mut self) {
        let before = self.year - self.memory_years;
        let mut keep: HashSet<usize> = HashSet::new();
        // the forebears of the living, three generations up
        let mut line: Vec<usize> = self.living.clone();
        for _ in 0..3 {
            let mut up = vec![];
            for &c in &line {
                for p in [self.chars[c].father, self.chars[c].mother] { if p != NONE && keep.insert(p) { up.push(p); } }
            }
            line = up;
        }
        // those who reigned over a realm that stands
        for k in self.realms.iter().filter(|k| !k.extinct) { for r in &k.reigns { keep.insert(r.id); } }
        let gone: Vec<usize> = self.chars.iter().filter(|c| !c.alive && c.died.is_some_and(|d| d < before) && !keep.contains(&c.id)).map(|c| c.id).collect();
        self.forgotten.people += gone.len() as u64;
        for c in gone {
            let name = std::mem::take(&mut self.chars[c].name);
            self.used_names.remove(&name);
            self.chars.forget(c);
        }
        self.chars.settle();
    }

    fn forget_things(&mut self) {
        let before = self.year - self.memory_years;
        let mut held: HashSet<usize> = HashSet::new();
        for c in self.chars.iter() { held.extend(c.items.iter().copied()); }
        // what a realm holds: its market and treasury (`Realm.made` is the metals its smiths forged in the year, by index
        // into the metals table, not items)
        for k in self.realms.iter() { held.extend(k.market.iter().chain(&k.treasury).copied()); }
        for r in self.ruins.iter() { held.extend(r.loot.iter().copied()); }
        for m in self.monsters.iter() { held.extend(m.items.iter().copied()); }
        for cy in self.cycles.iter() { held.insert(cy.relic); held.insert(cy.blade); }
        for cu in self.curses.iter() { held.insert(cu.item); }
        let gone: Vec<usize> = self.items.ids().filter(|&i| self.items[i].year < before && !held.contains(&i)).collect();
        self.forgotten.things += gone.len() as u64;
        for i in gone { self.items.forget(i); }
        self.items.settle();
    }
}
