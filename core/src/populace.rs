//! The common people (populace.py): the estates' moods, risings, and plague along the roads and sea lanes trade used.

use crate::economy::thousands;
use crate::people::*;
use crate::state::State;
use crate::trade::Reads;

const DISEASE_A: [&str; 10] = ["Grey", "Red", "Black", "Sweating", "Pale", "Weeping", "Burning", "Spotted", "Bone", "Blue"];
const DISEASE_B: [&str; 9] = ["Death", "Fever", "Cough", "Pox", "Rot", "Flux", "Wasting", "Sickness", "Plague"];
/// What a great pestilence carries when it comes back. Set against the immunity its last passage left, about half
/// of a town sickens (`RETURN_SICK`).
const RETURN_LOAD: f64 = 0.2;
const RETURN_SICK: f64 = 0.5;
/// The share of the people it reaches that a return kills: its first, its second and its later returns (England:
/// 10-20 in a hundred in 1361-62, 10-15 in 1369, 5-10 after).
const RETURN_DEATHS: [(f64, f64); 3] = [(0.10, 0.20), (0.10, 0.15), (0.05, 0.10)];

use crate::prose::cap;

/// Mood a burgher town gains for each share of its comforts (wine, spices, furs, silk) its market met above the world's
/// mean, and loses below it; and the smaller the same for wares (rules 15). A good the town had and lost sours it.
pub const COMFORT_MOOD: f64 = 10.0;
pub const WARES_MOOD: f64 = 4.0;
/// How far herbs supplied above the world's mean cut the share of a town that sickens in a pestilence, and so of those
/// who die of it, and how far going without them raises it (rules 15). Who catches it, and where it spreads, is not
/// theirs to change.
pub const HERBS_CURE: f64 = 0.2;
/// A sickness goes where people and goods go (rules 17): along the roads the markets used and the sea legs their
/// ships sailed that year, as well as between near neighbours on a road (`trade::Ways`). A way's busyness is
/// `loads / (loads + half)`, a half at `ROAD_HALF` loads of bulk 1 a year on a road (about the median of the roads
/// trade uses) and at `SEA_HALF` on a sea leg (a ship's hold, where the median leg carries well under one). At its
/// busiest a road carries a sickness `BY_ROAD` times as readily as the meeting of neighbours does, and a sea leg
/// `BY_SEA` times: a galley fleet took the Black Death from Caffa to Messina in 1347, and it went up the Italian and
/// Hanseatic routes from the ports it landed at, while a town whose roads and harbour were shut was spared longer.
pub const ROAD_HALF: f64 = 8.0;
pub const SEA_HALF: f64 = 1.0;
pub const BY_ROAD: f64 = 3.0;
pub const BY_SEA: f64 = 4.0;

impl State {
    pub fn moods_year(&mut self) {
        let y = self.year;
        // the comforts each town's market met, against the mean town of those whose moods are set this year
        let towns: Vec<usize> = (0..self.realms.len()).filter(|&k| self.active(k)).flat_map(|k| self.alive_towns_of(k)).collect();
        let mut comfort = vec![0.0; self.towns.len()];
        for ((&t, c), w) in towns.iter().zip(self.above_mean(&towns, Reads::Comforts, false)).zip(self.above_mean(&towns, Reads::Wares, false)) {
            comfort[t] = COMFORT_MOOD * c + WARES_MOOD * w;
        }
        for k in 0..self.realms.len() {
            if !self.active(k) { continue; }
            let r = self.realms[k].ruler;
            let (tax, relief, people) = (self.realms[k].tax_now * (1.0 + crate::stewardship::SURTAX_MOOD * self.realms[k].surtax), self.realms[k].tax_relief > y, self.realms[k].people);
            let protect = self.realms[k].trade_protectionist;
            let tyranny = self.chars[r].tyranny;
            let at_war = self.war[k].iter().any(|&w| w);
            let rel = self.chars[r].religion;
            for t in self.alive_towns_of(k) {
                let faith_ok = self.faith_of_town(t) == rel;
                let lord_good = self.towns[t].lord != NONE && self.chars[self.towns[t].lord].legitimacy.unwrap_or(0.0) >= 60.0;
                let guild = self.cultures[self.towns[t].culture].innovations.contains("Guild Charters");
                let s = &mut self.towns[t];
                let mp = s.mood_p.unwrap_or(10.0);
                // (a town's faith and its lord join with slices 4 and 5: until then the ruler's faith is the town's)
                let occupied = s.occupied_by != NONE;
                let p = 12.0 - 120.0 * s.famine - if occupied { 20.0 } else { 0.0 } - 60.0 * s.sick_now - 60.0 * (tax - 0.25) - 6.0 * at_war as u8 as f64
                    - tyranny / 3.0 - if faith_ok { 0.0 } else { 10.0 } + if lord_good { 5.0 } else { 0.0 } + if relief { 15.0 } else { 0.0 } + s.econ_mood
                    - if s.culture != people { 12.0 } else { 0.0 };
                let b = 10.0 + 3.0 * s.trade.min(10.0) - 40.0 * s.crime - 40.0 * (tax - 0.25) - if protect { 15.0 } else { 0.0 } + comfort[t];
                let mp = mp + 0.3 * (p - mp);
                s.mood_p = Some(mp);
                s.mood_b += 0.3 * (b - s.mood_b);
                let share = 0.06 + 0.04 * s.port as u8 as f64 + 0.04 * guild as u8 as f64;
                s.burghers += 0.05 * (share - s.burghers);
                if s.rising.is_some_and(|ry| y - ry > 30) { s.rising = None; }
                if mp < -15.0 && s.rising.is_none() && s.pop > 200.0 && self.rng.random() < 0.05 * (-mp - 15.0) / 20.0 {
                    self.rise(k, t);
                }
            }
        }
    }

    fn rise(&mut self, k: usize, t: usize) {
        let age = 25 + self.rng.integers(0, 20);
        let leader = self.make_character(k, self.year - age, None, NONE, NONE, NONE);
        self.chars[leader].home = t;
        let brave = crate::tables::PERSONALITY.iter().position(|p| *p == "brave").unwrap();
        if !self.chars[leader].personality.contains(&brave) { self.chars[leader].personality.push(brave); }
        let s = &self.towns[t];
        let why = if s.famine > 0.05 { "bread" } else if s.sick_now > 0.05 { "the plague" }
            else if self.realms[k].tax_now > 0.3 { "the taxes" } else if self.chars[self.realms[k].ruler].tyranny >= 50.0 { "the tyrant" }
            else { "their lord" };
        let (pos, land) = (s.pos, s.landmass);
        self.towns[t].rising = Some(self.year);
        for o in self.alive_towns_of(k) {
            let os = &self.towns[o];
            if o != t && os.landmass == land && os.mood_p.unwrap_or(0.0) < -10.0
                && (os.pos.0 as f64 - pos.0 as f64).hypot(os.pos.1 as f64 - pos.1 as f64) < 18.0 {
                let add = os.pop * 0.08;
                self.towns[o].rising = Some(self.year);
                self.towns[t].rallied += add;
            }
        }
        self.risings.push((self.year, t, k, why));
        self.raise_rebels(k, t, leader, why);
        let text = format!("**A rising.** The peasants of {} rise against {} over {why}, led by {}.",
                           self.towns[t].name, self.realms[k].name, self.chars[leader].name);
        let minor = self.towns[t].pop < 1500.0;
        self.say("people", text, minor);
    }

    pub fn plague_year(&mut self) {
        let y = self.year;
        let towns: Vec<usize> = (0..self.towns.len()).filter(|&t| self.towns[t].alive).collect();
        if towns.is_empty() { return; }
        for &t in &towns { let s = &mut self.towns[t]; s.immune *= 0.96; s.sick_now = 0.0; }
        // a great pestilence comes back: every six to thirteen years for a century and a half after its first
        // coming, and weaker each time (England after 1348: 1361, 1369, 1375 and on to the 1480s)
        let due: Vec<usize> = (0..self.epidemics.len()).filter(|&e| self.epidemics[e].again == y).collect();
        for e in due {
            let src = towns[self.rng.integers(0, towns.len() as i64) as usize];
            let gap = self.rng.integers(6, 14);
            let wave = self.epidemics[e].wave + 1;
            let (lo, hi) = RETURN_DEATHS[(wave as usize - 1).min(2)];
            let fatality = self.rng.uniform(lo, hi) / RETURN_SICK;
            let ep = &mut self.epidemics[e];
            ep.again = 0;
            let (name, spread, first) = (ep.name.clone(), ep.spread, ep.first);
            let again = if y + gap - first <= 150 { y + gap } else { 0 };
            self.epidemics.push(Epidemic { name: name.clone(), start: y, fatality, spread, great: false, deaths: 0.0, at_risk: 0.0, wave, first, again,
                towns: Default::default(), front: vec![(src, RETURN_LOAD)], end: None });
            let text = format!("{} comes again, {} after it first came: it breaks out in {}.", cap(&name), crate::prose::count(y - first, "year"), self.towns[src].name);
            self.say("people", text, wave > 1);
            self.last_plague = y;
        }
        let great = self.rng.random() < 0.004 && y - self.last_pandemic > 300;
        if great || self.rng.random() < 0.025 {
            let src = towns[self.rng.integers(0, towns.len() as i64) as usize];
            let name = format!("the {} {}", DISEASE_A[self.rng.integers(0, 10) as usize], DISEASE_B[self.rng.integers(0, 9) as usize]);
            let fatality = if great { self.rng.uniform(0.42, 0.6) } else { self.rng.uniform(0.05, 0.2) };
            let spread = if great { self.rng.uniform(0.5, 0.8) } else { self.rng.uniform(0.2, 0.45) };
            self.epidemics.push(Epidemic { name: name.clone(), start: y, fatality, spread, great, deaths: 0.0, at_risk: 0.0, wave: 0, first: y, again: 0,
                towns: Default::default(), front: vec![(src, if great { 0.3 } else { 0.1 })], end: None });
            if great {
                self.last_pandemic = y;
                let land = self.towns[src].landmass;
                let ln = if land >= 0 { self.map.lands[land as usize].name.clone() } else { "the open sea".into() };
                let text = format!("**A great pestilence.** {} breaks out in {} on {ln}.", cap(&name), self.towns[src].name);
                self.say("people", text, false);
            }
            self.last_plague = y;
        }
        let live: Vec<usize> = (0..self.epidemics.len()).filter(|&e| self.epidemics[e].end.is_none()).collect();
        if live.is_empty() { return; }
        // healers: priests and masters of restoration (professions and the physician join with slice 5)
        let resto = crate::stewardship::skill("Restoration");
        let mut heal = vec![0.0; self.realms.len()];
        for c in self.living.iter().map(|&i| &self.chars[i]) { if c.alive && c.realm < heal.len() && c.skills[resto] >= 70.0 { heal[c.realm] += 0.04; } }
        for h in heal.iter_mut() { *h = f64::min(0.4, *h); }
        let learning = self.learning_in();
        // herbs: the share of each town that sickens, against the mean town, by people
        let mut cure = vec![1.0; self.towns.len()];
        for (&t, h) in towns.iter().zip(self.above_mean(&towns, Reads::Herbs, true)) { cure[t] = 1.0 - HERBS_CURE * h; }
        // the year's ways between the towns, drawn by the markets (or, while they sleep, the roads between neighbours)
        let ways = if self.scratch.ways.year == y { std::mem::take(&mut self.scratch.ways) } else { self.ways_now() };
        let busy = |loads: f64, half: f64| loads / (loads + half);
        for e in live {
            let front = std::mem::take(&mut self.epidemics[e].front);
            let (fat, spread) = (self.epidemics[e].fatality, self.epidemics[e].spread);
            // a small outbreak weakens as it travels; a great pestilence and its returns do not (a third to a half
            // died wherever the Black Death reached)
            let carry = if self.epidemics[e].great || self.epidemics[e].wave > 0 { 1.0 } else { 0.8 };
            let mut new: Vec<(usize, f64)> = vec![];
            // a great pestilence in its first coming is told when a ship first brings it to a land it had not reached
            let told = self.epidemics[e].great && self.epidemics[e].wave == 0;
            let mut lands: Vec<i32> = vec![];
            if told {
                lands = self.epidemics[e].towns.iter().chain(front.iter().map(|f| &f.0)).map(|&t| self.towns[t].landmass).collect();
                lands.sort_unstable();
                lands.dedup();
            }
            let mut ashore: Vec<(usize, usize)> = vec![];
            for (tid, load) in front {
                if !self.towns[tid].alive { continue; }
                let s = &self.towns[tid];
                let attack = (load * (1.0 - s.immune) * 3.0 * (1.0 + s.crowded.min(1.0))).min(0.9);
                let sick = attack * cure[tid];
                let mend = (20.0 * s.arcane).min(0.3);
                let dead = s.pop * sick * fat * (1.0 - (heal[s.realm] + mend + 0.05 * learning[tid][0]).min(0.7));
                let realm = s.realm;
                if !self.epidemics[e].towns.contains(&tid) { self.epidemics[e].at_risk += self.towns[tid].pop; }
                let s = &mut self.towns[tid];
                s.pop -= dead;
                s.immune = (s.immune + attack).min(0.95);
                s.sick_now = s.sick_now.max(sick);
                self.epidemics[e].deaths += dead;
                self.epidemics[e].towns.insert(tid);
                if attack < 0.02 { continue; }
                for c in ways.of(tid) {
                    let o = ways.towns[c.to as usize];
                    if !self.towns[o].alive { continue; }
                    let way = if c.by_sea { BY_SEA * busy(c.loads, SEA_HALF) } else { c.near + BY_ROAD * busy(c.loads, ROAD_HALF) };
                    if self.rng.random() < spread * attack * way
                        && (!self.epidemics[e].towns.contains(&o) || self.rng.random() < 0.1) {
                        match new.iter_mut().find(|x| x.0 == o) { Some(x) => x.1 = x.1.max(load * carry), None => new.push((o, load * carry)) }
                        if told && c.by_sea {
                            let land = self.towns[o].landmass;
                            if let Err(at) = lands.binary_search(&land) { lands.insert(at, land); ashore.push((o, tid)); }
                        }
                    }
                }
                if dead > 50.0 && self.rng.random() < 0.3 {
                    let here: Vec<usize> = self.living.iter().map(|&i| &self.chars[i]).filter(|c| c.alive && c.realm == realm && c.home == tid && !c.undead).map(|c| c.id).collect();
                    let name = self.epidemics[e].name.clone();
                    for c in here { if self.rng.random() < attack * fat * 0.4 { self.kill(c, format!("died of {name}")); } }
                }
            }
            for (o, from) in ashore {
                let land = self.towns[o].landmass;
                let ln = if land >= 0 { self.map.lands[land as usize].name.clone() } else { "the open sea".into() };
                let text = format!("{} comes ashore at {} on {ln}, carried by ship from {}.", cap(&self.epidemics[e].name), self.towns[o].name, self.towns[from].name);
                self.say("people", text, false);
            }
            let ended = new.is_empty();
            self.epidemics[e].front = new;
            if ended {
                let gap = if self.epidemics[e].great { self.rng.integers(6, 14) } else { 0 };
                let ep = &mut self.epidemics[e];
                ep.end = Some(y);
                if ep.great { ep.again = y + gap; }
                if ep.deaths > 2000.0 || ep.great {
                    let b = if ep.great { "**" } else { "" };
                    let text = format!("{b}{} burns out after {}: {}, some {} dead.{b}", cap(&ep.name), crate::prose::count(y - ep.start + 1, "year"),
                                       crate::prose::count(ep.towns.len() as i64, "town"), thousands(ep.deaths));
                    let minor = !ep.great && ep.deaths < 20000.0;
                    self.say("people", text, minor);
                }
            }
        }
        self.scratch.ways = ways;
    }
}
