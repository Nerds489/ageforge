//! Titles, vassals, factions and the birth of new realms (titles.py), with partition of tribal inheritances and
//! the union of two crowns on one head (dynasty.partition, dynasty.unite_crowns, civics.absorb).

use crate::people::*;
use crate::state::State;
use crate::tables::*;

const DUCHY: i32 = 24;
const KTITLE: i32 = 72;
const PARTITION: [f64; 4] = [0.35, 0.35, 0.35, 1.0];
/// A duke who would join a liberty faction is this much bolder for each town the realm lost this reign, up to
/// `LIBERTY_BOLD_TOWNS` towns (rules 26): a crown beaten abroad is feared less at home.
const LIBERTY_BOLD_PER_TOWN: f64 = 5.0;
const LIBERTY_BOLD_TOWNS: u32 = 5;

pub fn style(people: usize, rank: &str, place: &str) -> String {
    let f = match rank {
        "empire" => ["the Empire of {}", "the High Court of {}", "the Deep Empire of {}", "the Great Horde of {}"][people],
        "kingdom" => REALM_STYLE[people],
        "hegemony" => "the Hegemony of {}",
        _ => ["the Duchy of {}", "the Elven March of {}", "the Hold of {}", "the Warband of {}"][people],
    };
    f.replace("{}", place)
}

pub fn style_for(people: usize, gov: &str, rank: &str, place: &str) -> String {
    match (gov, rank) {
        ("republic", _) => format!("the Republic of {place}"),
        ("theocracy", _) => format!("the Holy See of {place}"),
        (_, "tribe") => ["the {} Tribe", "the Kin of {}", "the {} Clans", "the {} Warband"][people].replace("{}", place),
        (_, "chiefdom") => format!("the Chiefdom of {place}"),
        _ => style(people, rank, place),
    }
}

/// What the ruler of a realm is called (rules 22): the realm's government, rank and people, as `style_for` names the
/// realm, in the ruler's own sex. The kingdom row is the old table (`RULER_TITLE_M/F`); each people keeps its own
/// voice up to empire and down to tribe, and a style every people shares (chiefdom, hegemony, republic, see) has one
/// title for all. Orcs use one form for both sexes, as Warchief always did.
pub fn ruler_title(people: usize, gov: &str, rank: &str, female: bool) -> &'static str {
    let p = people.min(3);
    let pair: (&'static str, &'static str) = match (gov, rank) {
        ("republic", _) => ("Consul", "Consul"),
        ("theocracy", _) => ("Pontiff", "Pontiff"),
        (_, "tribe") => [("Chieftain", "Chieftainess"), ("Elder", "Elder"), ("Clan-Father", "Clan-Mother"), ("Chieftain", "Chieftain")][p],
        (_, "chiefdom") => ("Chief", "Chief"),
        (_, "duchy") => [("Duke", "Duchess"), ("Marchlord", "Marchlady"), ("Thane", "Thane"), ("Warlord", "Warlord")][p],
        (_, "empire") => [("Emperor", "Empress"), ("Elf-Emperor", "Elf-Empress"), ("Under-Emperor", "Under-Empress"), ("Overlord", "Overlord")][p],
        (_, "hegemony") => ("Hegemon", "Hegemon"),
        _ => (RULER_TITLE_M[p], RULER_TITLE_F[p]),
    };
    if female { pair.1 } else { pair.0 }
}

/// The title of a realm's ruler as the world names it now. Three names are given outside `style_for`, whatever the
/// realm's government, and the title follows the name the realm carries: the dominion of the dark (`legends.rs`,
/// its rank kept underneath), the Great Empire of a continent and the Hegemony (`war.rs`). Every other realm's
/// ruler is styled by its rank and government.
pub fn realm_ruler_title(realm: &crate::people::Realm, female: bool) -> &'static str {
    let n = realm.name.as_str();
    if n.starts_with("the Dominion of ") { return if female { "Dark Lady" } else { "Dark Lord" }; }
    if n.starts_with("the Great Empire of ") { return ruler_title(realm.people, "", "empire", female); }
    if n.starts_with("the Hegemony of ") { return ruler_title(realm.people, "", "hegemony", female); }
    ruler_title(realm.people, realm.gov, realm.rank, female)
}

impl State {
    /// How a ruler is styled: by the realm they rule (or last ruled), not by their own people. Every chronicle line
    /// and every book names a ruler through this.
    pub fn title_of(&self, cid: usize) -> &'static str {
        let c = &self.chars[cid];
        match c.ruled {
            Some((k, _, _)) if k < self.realms.len() => realm_ruler_title(&self.realms[k], c.female),
            _ => if c.female { RULER_TITLE_F[c.people.min(3)] } else { RULER_TITLE_M[c.people.min(3)] },
        }
    }

    pub fn capital_of(&self, k: usize) -> usize {
        let walk = || self.towns.iter().find(|t| t.alive && t.realm == k && t.capital).map(|t| t.id).unwrap_or(NONE);
        if self.realm_towns_partial { return walk(); }
        let out = self.realm_towns.get(k).and_then(|v| v.iter().map(|&t| &self.towns[t]).find(|t| t.alive && t.realm == k && t.capital)).map(|t| t.id).unwrap_or(NONE);
        debug_assert_eq!(out, walk(), "the towns-by-realm index missed a change of realm");
        out
    }

    pub fn land_name(&self, l: i32) -> String {
        if l >= 0 { self.map.lands[l as usize].name.clone() } else { "the open sea".into() }
    }

    /// Who gets what a person leaves (governance.heir_of): the eldest child of their people, the spouse, the
    /// eldest of the house.
    pub fn heir_of(&self, c: usize) -> usize {
        let cc = &self.chars[c];
        let mut kids: Vec<usize> = cc.children.iter().copied().filter(|&i| self.chars[i].alive && self.chars[i].people == cc.people).collect();
        kids.sort_by_key(|&i| self.chars[i].born);
        if let Some(&k) = kids.first() { return k; }
        if cc.spouse != NONE && self.chars[cc.spouse].alive { return cc.spouse; }
        if cc.house != NONE {
            return self.living.iter().map(|&i| &self.chars[i]).filter(|x| x.alive && x.house == cc.house).min_by_key(|x| x.born).map(|x| x.id).unwrap_or(NONE);
        }
        NONE
    }

    pub fn ensure_titles(&mut self) {
        for t in 0..self.towns.len() {
            if !self.towns[t].alive { continue; }
            let (l, r, c) = (self.towns[t].landmass, self.towns[t].pos.0 as i32, self.towns[t].pos.1 as i32);
            let dk = (l, r / DUCHY, c / DUCHY);
            let kt = (l, r / KTITLE, c / KTITLE);
            if !self.duchies.contains_key(&dk) {
                let name = format!("the Duchy of {}", self.towns[t].name);
                self.duchies.insert(dk, Duchy { name, holder: NONE, kt, since: self.year, land: l, ctrl: NONE });
            }
            if !self.ktitles.contains_key(&kt) {
                let small = l >= 0 && self.map.lands[l as usize].size < 3000;
                let name = if small { format!("the Kingdom of {}", self.land_name(l)) } else { format!("the Kingdom of {}", self.towns[t].name) };
                self.ktitles.insert(kt, KTitle { name, ctrl: NONE });
            }
            self.towns[t].duchy = Some(dk);
        }
    }

    /// Who controls each duchy (most of its towns) and each kingdom title (most of its duchies), this year.
    pub fn control(&mut self) {
        let mut counts: std::collections::BTreeMap<DKey, Vec<(usize, u32)>> = Default::default();
        for t in self.towns.iter().filter(|t| t.alive) {
            let v = counts.entry(t.duchy.unwrap()).or_default();
            match v.iter_mut().find(|x| x.0 == t.realm) { Some(x) => x.1 += 1, None => v.push((t.realm, 1)) }
        }
        let mut kc: std::collections::BTreeMap<DKey, Vec<(usize, u32)>> = Default::default();
        for (dk, d) in self.duchies.iter_mut() {
            d.ctrl = counts.get(dk).and_then(|c| c.iter().max_by_key(|x| x.1).map(|x| x.0)).unwrap_or(NONE);
            if d.ctrl != NONE {
                let v = kc.entry(d.kt).or_default();
                match v.iter_mut().find(|x| x.0 == d.ctrl) { Some(x) => x.1 += 1, None => v.push((d.ctrl, 1)) }
            }
        }
        for (kt, kd) in self.ktitles.iter_mut() {
            kd.ctrl = kc.get(kt).and_then(|c| c.iter().max_by_key(|x| x.1).map(|x| x.0)).unwrap_or(NONE);
        }
    }

    /// A realm's rank follows the kingdom titles it holds.
    pub fn rank_names(&mut self) {
        let mut held = vec![0u32; self.realms.len()];
        for kd in self.ktitles.values() { if kd.ctrl != NONE { held[kd.ctrl] += 1; } }
        for k in 0..self.realms.len() {
            if self.realms[k].extinct { continue; }
            let n = held[k];
            let rank = if n >= 3 { "empire" } else if n >= 1 { "kingdom" } else { "duchy" };
            if rank == self.realms[k].rank { continue; }
            let cap = self.capital_of(k);
            if self.realms[k].place.is_empty() { self.realms[k].place = if cap != NONE { self.towns[cap].name.clone() } else { self.realms[k].short.clone() }; }
            let old = self.realms[k].name.clone();
            // a republic or a see keeps its own name whatever its rank (it was "the Kingdom of" once it held a crown)
            let new = style_for(self.realms[k].people, self.realms[k].gov, rank, &self.realms[k].place);
            let was = self.realms[k].rank;
            let r = self.realms[k].ruler;
            // the ruler's title before and after, told where it changes (rules 22)
            let fem = r != NONE && self.chars[r].female;
            let t0 = realm_ruler_title(&self.realms[k], fem);
            self.realms[k].name = new.clone();
            self.realms[k].rank = rank;
            let t1 = realm_ruler_title(&self.realms[k], fem);
            let styled = if r != NONE && t0 != t1 { format!(", and its {t0} is styled {t1}") } else { String::new() };
            if rank == "empire" {
                self.say("politics", format!("**An empire.** Holding {n} kingdom titles, {old} proclaims itself {new}{styled}."), false);
            } else if was == "empire" {
                self.say("politics", format!("{old} has lost its kingdoms; it is {new} now{styled}."), false);
            } else if rank == "kingdom" && was == "duchy" {
                self.say("politics", format!("{old} raises itself to a kingdom: {new}{styled}."), true);
            } else if was == "kingdom" {
                // the fall from a kingdom was not told (rules 22): its ruler's title changes with it
                self.say("politics", format!("{old} holds no kingdom title now; it is {new}{styled}."), true);
            }
        }
    }

    fn grant_duchies(&mut self) {
        let y = self.year;
        let keys: Vec<DKey> = self.duchies.keys().copied().collect();
        for k in 0..self.realms.len() {
            if !self.active(k) { continue; }
            let r = self.realms[k].ruler;
            let cap = self.capital_of(k);
            let cap_duchy = if cap != NONE { self.towns[cap].duchy } else { None };
            for &dk in &keys {
                if self.duchies[&dk].ctrl != k { continue; }
                let h = self.duchies[&dk].holder;
                if Some(dk) == cap_duchy { self.duchies.get_mut(&dk).unwrap().holder = r; continue; }
                if h != NONE && self.chars[h].alive && self.chars[h].realm == k && h != r { continue; }
                if h != NONE && !self.chars[h].alive {
                    let heir = self.heir_of(h);
                    if heir != NONE && self.chars[heir].alive && self.chars[heir].realm == k && heir != r {
                        self.give_duchy(heir, dk, k, true);
                        continue;
                    }
                }
                let cands: Vec<usize> = self.living.iter().map(|&i| &self.chars[i]).filter(|c| c.alive && c.realm == k && c.adult(y) && c.id != r && !c.undead
                    && c.disgraced_until <= y && c.duchies.len() < 2 && (c.house != NONE || c.renown >= 200.0)).map(|c| c.id).collect();
                if cands.is_empty() { self.duchies.get_mut(&dk).unwrap().holder = NONE; continue; }
                let near: Vec<usize> = cands.iter().copied().filter(|&c| self.chars[c].lordships.iter()
                    .any(|&s| self.towns[s].alive && self.towns[s].duchy == Some(dk))).collect();
                let pool = if near.is_empty() { cands } else { near };
                let rh = self.chars[r].house;
                let mut best = (f64::MIN, NONE);
                for c in pool {
                    let cc = &self.chars[c];
                    let s = cc.renown / 50.0 + if cc.house != NONE { self.houses[cc.house].prestige / 200.0 } else { 0.0 }
                        + if cc.house == rh { 8.0 } else { 0.0 } + self.rng.random() * 5.0;
                    if s > best.0 { best = (s, c); }
                }
                self.give_duchy(best.1, dk, k, false);
            }
        }
    }

    pub fn give_duchy_of(&mut self, c: usize, dk: DKey, k: usize) { self.give_duchy(c, dk, k, false); }

    fn give_duchy(&mut self, c: usize, dk: DKey, k: usize, inherited: bool) {
        let old = self.duchies[&dk].holder;
        if old != NONE { self.chars[old].duchies.retain(|&x| x != dk); }
        self.duchies.get_mut(&dk).unwrap().holder = c;
        self.chars[c].duchies.push(dk);
        let r = self.realms[k].ruler;
        if !inherited && r != NONE { self.remember(c, r, "granted me a title", 25.0, 0.5); }
        let place = self.duchies[&dk].name.replace("the Duchy of ", "");
        let t = format!("{} of {place} from year {}", if self.chars[c].female { "Duchess" } else { "Duke" }, self.year);
        self.chars[c].titles.push(t);
        if self.chars[c].legitimacy.is_none() { self.chars[c].legitimacy = Some(55.0); }
        let cc = &self.chars[c];
        if !inherited && cc.house != NONE && r != NONE && self.rng.random() < 0.3 && self.houses[cc.house].founder != c
            && cc.father != NONE && self.houses[cc.house].rulers > 0 {
            let parent = cc.house;
            let name = HOUSE_STYLE[cc.people].replace("{}", &place);
            if self.houses.iter().any(|h| h.name == name) { return; }
            let track = self.houses[parent].track.clone();
            let h = self.new_house(c, Some(place.clone()));
            self.mind_on_branch(parent, h);
            let pname = self.houses[parent].name.clone();
            let full = self.chars[c].name.clone();
            let ttl = if self.chars[c].female { "Duchess" } else { "Duke" };
            let pp = self.houses[parent].prestige;
            let ph = &mut self.houses[h];
            ph.track = track;
            ph.origin = format!("a cadet branch of {pname}, founded in year {} by {full}, {ttl} of {place}", self.year);
            ph.prestige = pp * 0.1;
            let text = format!("{} founds {}, a cadet branch of {pname}.", self.who(c), self.houses[h].name);
            self.say("politics", text, true);
        }
    }

    /// A duke's opinion of their liege: the full opinion, the pull of distance and of their own power.
    fn duke_opinion(&mut self, duke: usize, k: usize, r: usize, dk: DKey) -> f64 {
        if self.chars[duke].op_bias.is_none() { self.chars[duke].op_bias = Some(self.rng.normal(0.0, 10.0)); }
        let d = &self.duchies[&dk];
        let cap = self.capital_of(k);
        let mut op = self.opinion(duke, r) + 15.0;
        if cap != NONE && d.land != self.towns[cap].landmass { op -= 35.0 + 10.0 * ((self.year - d.since) / 100).min(5) as f64; }
        op -= self.duchies.values().filter(|x| x.ctrl == k).count() as f64 / 8.0;
        op -= 2.0 * self.alive_towns_of(k).iter().filter(|&&t| self.towns[t].duchy == Some(dk)).count() as f64;
        let dc = &self.chars[duke];
        if dc.has_trait("ambitious") { op -= 10.0; }
        if dc.has_trait("content") { op += 10.0; }
        op
    }

    fn factions_year(&mut self) {
        let y = self.year;
        for k in 0..self.realms.len() {
            if !self.active(k) { continue; }
            let r = self.realms[k].ruler;
            if !self.chars[r].adult(y) { continue; }
            let cap = self.capital_of(k);
            if cap == NONE { continue; }
            let cap_land = self.towns[cap].landmass;
            let mut groups: Vec<((&'static str, i32), Vec<(usize, DKey)>)> = vec![];
            let keys: Vec<DKey> = self.duchies.iter().filter(|(_, d)| d.ctrl == k && d.holder != NONE && d.holder != r).map(|(k, _)| *k).collect();
            for dk in keys {
                let duke = self.duchies[&dk].holder;
                if !self.chars[duke].alive || self.chars[duke].realm != k { continue; }
                let op = self.duke_opinion(duke, k, r, dk);
                let land = self.duchies[&dk].land;
                let key = if land != cap_land || self.chars[duke].people != self.chars[r].people { ("independence", land) }
                          else if self.chars[r].tyranny >= 40.0 { ("liberty", -1) } else { ("claimant", -1) };
                // defeat emboldens (rules 26): against a tyrant, each town the realm lost this reign makes a duke bolder
                let bold = self.boldness(duke) + if key.0 == "liberty" { LIBERTY_BOLD_PER_TOWN * self.realms[k].lost.min(LIBERTY_BOLD_TOWNS) as f64 } else { 0.0 };
                if self.dread(r) > bold || self.chars[r].hooks.iter().any(|h| h.0 == duke) { continue; }
                let dc = &self.chars[duke];
                let unhappy = dc.happy < -30.0;
                if op >= 0.0 && !(op < 20.0 && (dc.has_trait("ambitious") || unhappy)) && !dc.vendettas.iter().any(|v| v.0 == r) { continue; }
                match groups.iter_mut().find(|g| g.0 == key) { Some(g) => g.1.push((duke, dk)), None => groups.push((key, vec![(duke, dk)])) }
            }
            self.realms[k].factions.clear();
            let keys: Vec<(&str, i32)> = groups.iter().map(|g| g.0).collect();
            self.realms[k].faction_since.retain(|f| keys.contains(&f.0));
            let at_war = self.war[k].iter().any(|&w| w);
            for ((kind, land), members) in groups {
                let dks: Vec<DKey> = members.iter().map(|m| m.1).collect();
                let strength = |t: &Town| t.pop * MARTIAL[t.culture];
                let fp0: f64 = self.towns.iter().filter(|t| t.alive && t.duchy.is_some_and(|d| dks.contains(&d))).map(strength).sum();
                let rest: Vec<usize> = self.alive_towns_of(k).into_iter().filter(|&t| !self.towns[t].duchy.is_some_and(|d| dks.contains(&d))).collect();
                let bm = self.realms[k].battle_mult.min(2.0);
                let lp = if kind == "independence" {
                    let local: f64 = rest.iter().filter(|&&t| self.towns[t].landmass == land).map(|&t| strength(&self.towns[t])).sum();
                    let carried: f64 = rest.iter().filter(|&&t| self.towns[t].landmass != land).map(|&t| strength(&self.towns[t])).sum::<f64>()
                        * (0.05 * (1.0 + self.realms[k].ship_tier as f64) * self.realms[k].warships.max(1.0).sqrt()).min(0.5);
                    (local + carried) * bm
                } else {
                    rest.iter().map(|&t| strength(&self.towns[t])).sum::<f64>() * bm
                };
                let mut uniq: Vec<usize> = members.iter().map(|m| m.0).collect();
                uniq.sort();
                uniq.dedup();
                let leader = *uniq.iter().max_by(|&&a, &&b| {
                    let s = |c: usize| self.chars[c].renown + self.chars[c].attr(1, y) * 10.0;
                    s(a).total_cmp(&s(b))
                }).unwrap();
                // a war leader worth following, and grievances that harden with the years, both before the ratio
                let since = self.realms[k].faction_since.iter().find(|f| f.0 == (kind, land)).map(|f| f.1).unwrap_or(y);
                let fp0 = fp0 * (1.0 + self.chars[leader].attr(1, y) / 30.0) * (1.0 + ((y - since) as f64 / 30.0).min(1.0));
                let mut ratio = fp0 / lp.max(1.0);
                if at_war { ratio *= 1.25; }
                if !self.realms[k].faction_since.iter().any(|f| f.0 == (kind, land)) { self.realms[k].faction_since.push(((kind, land), y)); }
                self.realms[k].factions.push((kind, land, uniq.clone(), leader, ratio));
                // a liberty faction also waits out the last charter, however it was won (rules 26)
                let cool = self.realms[k].cooldown(kind).max(if kind == "liberty" { self.realms[k].cooldown("charter") } else { 0 });
                if ratio < 0.7 || y < cool { continue; }
                self.realms[k].set_cooldown(kind, y + 15);
                self.ultimatum(k, r, kind, land, &members, &uniq, leader, ratio);
                break;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ultimatum(&mut self, k: usize, r: usize, kind: &'static str, land: i32, members: &[(usize, DKey)], uniq: &[usize], leader: usize, ratio: f64) {
        let demand = match kind {
            "independence" => if land >= 0 { format!("the freedom of {}", self.land_name(land)) } else { "independence".into() },
            "liberty" => "an end to tyranny".into(),
            _ => "a new ruler".into(),
        };
        let rc = &self.chars[r];
        let accept = ratio > 1.6 || (rc.has_trait("content") && kind != "claimant") || (kind == "liberty" && rc.has_trait("kind"));
        let mut names = uniq.iter().take(4).map(|&d| self.who(d)).collect::<Vec<_>>().join(", ");
        if uniq.len() > 4 { names += &format!(" and {} more", uniq.len() - 4); }
        if accept {
            let text = format!("**An ultimatum.** {names} {} {demand} of {}, who yields.", if uniq.len() == 1 { "demands" } else { "demand" }, self.who(r));
            self.say("politics", text, false);
            self.resolve(k, r, kind, members, leader, true, 0);
            return;
        }
        let yrs = self.rng.integers(1, 6);
        let fp = ratio * self.rng.uniform(0.6, 1.4);
        let lp = self.rng.uniform(0.6, 1.4) * (1.0 + 0.1 * self.realms[k].allies.len() as f64);
        let won = fp > lp;
        for t in self.alive_towns_of(k) { let f = 1.0 - self.rng.uniform(0.03, 0.12); self.towns[t].pop *= f; }
        let text = format!("**{} war.** {names} {} {demand}; {} refuses. After {} of war the faction {}.", crate::prose::cap(&crate::prose::a(kind)),
                           if uniq.len() == 1 { "demands" } else { "demand" }, self.who(r), crate::prose::count(yrs, "year"), if won { "wins" } else { "is crushed" });
        self.say("politics", text, false);
        self.resolve(k, r, kind, members, leader, won, yrs);
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve(&mut self, k: usize, r: usize, kind: &str, members: &[(usize, DKey)], leader: usize, won: bool, war_years: i64) {
        if !won {
            for &(d, dk) in members {
                self.duchies.get_mut(&dk).unwrap().holder = NONE;
                self.chars[d].duchies.retain(|&x| x != dk);
                self.remember(d, r, "revoked my title", -40.0, 0.5);
                self.tyrant_act(r, crate::governance::ACT_REVOCATION, "taking the dukes' titles");
                if d == leader && self.chars[d].alive && self.rng.random() < 0.6 && self.come_for(d, k, false) == crate::fates::Fate::Dies {
                    self.remember_kin(d, r, "executed my kin", -60.0);
                    self.reluct(r, "execute", "an execution");
                    let why = format!("was executed for leading a {kind} faction against {} {}", self.chars[r].name, self.chars[r].regnal.clone().unwrap_or_default());
                    self.kill_by(d, why, true, r);
                    self.add_tyranny(r, crate::governance::ACT_EXECUTION, "the executions");
                } else {
                    self.chars[d].disgraced_until = self.year + 30;
                }
            }
            let l = self.chars[r].legitimacy.unwrap_or(50.0);
            self.chars[r].legitimacy = Some((l + 5.0).min(100.0));
            return;
        }
        match kind {
            "independence" => { let dks: Vec<DKey> = members.iter().map(|m| m.1).collect(); self.secede(k, &dks, leader, war_years); }
            "liberty" => {
                for &(d, _) in members { let b = self.chars[d].op_bias.unwrap_or(0.0); self.chars[d].op_bias = Some(b + 15.0); }
                self.grant_charter(k, r, "binds the crown");
            }
            _ => {
                let cands: Vec<usize> = self.pool_of(k).into_iter().filter(|&c| c != r).collect();
                let claimant = if cands.is_empty() { leader } else {
                    let mut best = (f64::MIN, NONE);
                    for c in cands { let s = self.claim_of(c); if s > best.0 { best = (s, c); } }
                    best.1
                };
                if self.come_for(r, k, true) == crate::fates::Fate::Dies { self.kill_by(r, "was deposed by a faction of the great and did not survive it".into(), true, NONE); }
                self.end_reign(k, "deposed by a faction");
                self.crown(k, claimant, "raised up when the line failed");
            }
        }
    }

    /// A charter of liberties (rules 26): one outcome for a liberty faction that wins and for the great's reform
    /// (`civics.rs` `reform_year`). The crown's authority comes down a level (to no lower than the first), the ruler
    /// loses 35 of tyranny and 10 of legitimacy, the pressure for reform is spent, and no charter is sought again for
    /// `CHARTER_COOLDOWN` years. `how` is what the ruler does, told before the charter.
    pub fn grant_charter(&mut self, k: usize, r: usize, how: &str) {
        let y = self.year;
        let realm = &mut self.realms[k];
        realm.crown_law = realm.crown_law.saturating_sub(1).max(1);
        realm.reform = 0.0;
        realm.set_cooldown("charter", y + crate::civics::CHARTER_COOLDOWN);
        let rc = &mut self.chars[r];
        rc.tyranny = (rc.tyranny - 35.0).max(0.0);
        rc.legitimacy = Some((rc.legitimacy.unwrap_or(50.0) - 10.0).max(0.0));
        let text = format!("{} {how}: a charter of liberties for the great of {}.", self.who(r), self.realms[k].name);
        self.say("politics", text, false);
    }

    /// Give duchies a realm of their own, with a leader on the throne.
    pub fn secede(&mut self, k: usize, dks: &[DKey], leader: usize, war_years: i64) {
        let towns: Vec<usize> = (0..self.towns.len()).filter(|&t| self.towns[t].alive && self.towns[t].duchy.is_some_and(|d| dks.contains(&d))).collect();
        if towns.is_empty() { return; }
        let cap = *towns.iter().max_by(|&&a, &&b| self.towns[a].pop.total_cmp(&self.towns[b].pop)).unwrap();
        let mut by_culture = [0.0; 4];
        for &t in &towns { by_culture[self.towns[t].culture] += self.towns[t].pop; }
        let culture = (0..4).max_by(|&a, &b| by_culture[a].total_cmp(&by_culture[b])).unwrap();
        let place = self.towns[cap].name.clone();
        let mut color = COLORS[culture];
        for v in color.iter_mut() { *v = (*v as f64 * self.rng.uniform(0.55, 1.25)).clamp(30.0, 255.0) as u8; }
        let gov = self.realms[k].gov;
        let rank = if towns.len() >= 12 { "duchy" } else { "chiefdom" };
        let name = style_for(culture, gov, rank, &place);
        let nid = self.new_realm(culture, name, format!("{} of {place}", PEOPLES[culture]), rank, gov, color, place.clone());
        let law = self.realms[k].law;
        let crown_law = self.realms[k].crown_law;
        let (hl, known) = (self.towns[cap].landmass, self.realms[k].known.clone());
        let pf = self.realms[k].faith;
        let nk = &mut self.realms[nid];
        nk.faith = pf;
        nk.home_land = hl;
        nk.known = known;
        nk.parent = k;
        nk.founded_year = self.year;
        nk.law = law;
        nk.crown_law = crown_law;
        for &t in &towns { self.towns[t].capital = false; self.set_town_realm(t, nid); }
        self.towns[cap].capital = true;
        for i in self.living.clone() {
            let c = &self.chars[i];
            if !c.alive || c.realm != k { continue; }
            let home_here = c.home != NONE && self.towns[c.home].realm == nid;
            if home_here || i == leader || c.duchies.iter().any(|d| dks.contains(d)) || c.spouse == leader || self.chars[leader].children.contains(&i) {
                self.chars[i].realm = nid;
            }
        }
        self.relation[k][nid] = -40.0;
        self.relation[nid][k] = -40.0;
        self.truce[k][nid] = self.year + 20;
        self.truce[nid][k] = self.year + 20;
        let lname = self.land_name(self.towns[cap].landmass);
        let (old, new, lead) = (self.realms[k].name.clone(), self.realms[nid].name.clone(), self.chars[leader].name.clone());
        let after = if war_years > 0 { format!(" after {} of war", crate::prose::count(war_years, "year")) } else { String::new() };
        let n = crate::prose::count_words(towns.len() as i64, "town");
        let text = match crate::prose::pick(self.year, nid, k, 3) {
            0 => format!("**A new realm.** {new} breaks from {old}{after}: {n} on {lname}, with {lead} on its throne."),
            1 => format!("**A new realm.** {lead} leads {n} of {lname} out of {old}{after} and founds {new}."),
            _ => format!("**A new realm.** {old} {} {n} on {lname}{after}; they are {new} now, and {lead} rules them.", crate::prose::agree(&old, "loses", "lose")),
        };
        self.say("politics", text, false);
        self.breakaways.push((self.year, nid, k, leader));
        self.crown(nid, leader, "leading the war of independence");
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_realm(&mut self, people: usize, name: String, short: String, rank: &'static str, gov: &'static str, color: [u8; 3], place: String) -> usize {
        // a new realm takes the place on the roll of one long gone, if there is one (`memory.rs`)
        if let Some(id) = self.free_realm() {
            self.realms[id] = Realm::new(id, people, name, short, rank, gov, color, place, self.year);
            self.clear_realm_place(id);
            return id;
        }
        let id = self.realms.len();
        self.realms.push(Realm::new(id, people, name, short, rank, gov, color, place, self.year));
        self.grow_tables();
        id
    }

    /// A realm folds into another: its towns and people change allegiance (civics.absorb).
    pub fn absorb(&mut self, k: usize, o: usize) {
        for t in 0..self.towns.len() { if self.towns[t].alive && self.towns[t].realm == o { self.set_town_realm(t, k); self.towns[t].capital = false; } }
        for c in self.chars.iter_mut() { if c.alive && c.realm == o { c.realm = k; } }
        if self.realms[o].ruler != NONE { let n = format!("swore fealty to {}", self.realms[k].name); self.end_reign(o, &n); }
        self.realms[o].extinct = true;
        for i in 0..self.realms.len() { self.war[o][i] = false; self.war[i][o] = false; }
        self.realms[o].ended = Some(self.year);
    }

    /// A ruler who comes into a second crown holds both titles in one realm (dynasty.unite_crowns).
    pub fn unite_crowns(&mut self, mine: usize, other: usize, c: usize, reason: &str) {
        let old = self.realms[other].ruler;
        if old != NONE && old != c && self.chars[old].ruled.is_some_and(|r| r.2.is_none()) { self.end_reign(other, "the crowns were united"); }
        let name = self.realms[other].name.clone();
        self.absorb(mine, other);
        self.ensure_titles();
        self.control();
        self.rank_names();
        let text = format!("**Two crowns, one head.** {}, already ruling {}, comes into the crown of {name} ({reason}); both titles are held now by {}.",
                           self.who(c), self.realms[mine].name, self.realms[mine].name);
        self.say("politics", text, false);
    }

    /// Tribal and clan custom divides a dead ruler's lands among the grown children (dynasty.partition).
    pub fn partition(&mut self, k: usize, old: usize, heir: usize) {
        let y = self.year;
        if self.realms[k].extinct || !matches!(self.realms[k].gov, "tribal" | "clan") || self.rng.random() > PARTITION[self.realms[k].people] { return; }
        let kids: Vec<usize> = self.chars[old].children.iter().copied().filter(|&c| {
            let cc = &self.chars[c];
            cc.alive && c != heir && cc.adult(y) && cc.realm == k && cc.ruled.is_none()
        }).collect();
        if kids.is_empty() { return; }
        self.ensure_titles();
        self.control();
        let seat = self.capital_of(k);
        let seat_duchy = if seat != NONE { self.towns[seat].duchy } else { None };
        let seat_kt = seat_duchy.and_then(|d| self.duchies.get(&d)).map(|d| d.kt);
        let crowns: Vec<DKey> = self.ktitles.iter().filter(|(kt, kd)| kd.ctrl == k && Some(**kt) != seat_kt).map(|(kt, _)| *kt).collect();
        let old_name = self.chars[old].name.clone();
        if !crowns.is_empty() {
            let mut shares: Vec<(usize, Vec<DKey>, DKey)> = vec![];
            for (&c, &kt) in kids.iter().zip(crowns.iter()) {
                let dks: Vec<DKey> = self.duchies.iter().filter(|(_, d)| d.kt == kt && d.ctrl == k).map(|(dk, _)| *dk).collect();
                if !dks.is_empty() { shares.push((c, dks, kt)); }
            }
            if !shares.is_empty() {
                let parts: Vec<String> = shares.iter().map(|(c, _, kt)| format!("{} takes {}", self.chars[*c].name, self.ktitles[kt].name)).collect();
                let text = format!("**The crowns are divided.** By the custom of {}, the kingdoms of {old_name} go to their children: {}.", self.realms[k].name, parts.join(", "));
                self.say("politics", text, false);
                for (c, dks, _) in shares { self.secede(k, &dks, c, 0); }
                return;
            }
        }
        let towns = self.alive_towns_of(k);
        let mut dks: Vec<DKey> = towns.iter().filter_map(|&t| self.towns[t].duchy).filter(|d| Some(*d) != seat_duchy).collect();
        dks.sort();
        dks.dedup();
        dks.sort_by_key(|dk| std::cmp::Reverse(towns.iter().filter(|&&t| self.towns[t].duchy == Some(*dk)).count()));
        let shares: Vec<(usize, DKey)> = kids.into_iter().zip(dks).collect();
        if shares.is_empty() { return; }
        let text = if shares.len() > 1 {
            format!("**The inheritance is divided.** By the custom of {}, the lands of {old_name} are shared among their children: {} each take a land of their own.",
                    self.realms[k].name, shares.iter().map(|s| self.chars[s.0].name.clone()).collect::<Vec<_>>().join(", "))
        } else {
            format!("**The inheritance is divided.** By the custom of {}, the lands of {old_name} are divided: {} takes a land of their own.", self.realms[k].name, self.chars[shares[0].0].name)
        };
        self.say("politics", text, false);
        for (c, dk) in shares { self.secede(k, &[dk], c, 0); }
    }

    pub fn titles_year(&mut self) {
        self.ensure_titles();
        self.control();
        self.grant_duchies();
        self.factions_year();
    }
}
