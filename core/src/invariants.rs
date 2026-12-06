//! What must be true of a world between years, whatever its seed, its size or the acts done to it. One net under
//! every system: a rule that leaves the world in a shape no other rule expects is caught in the year it happens,
//! instead of as a wrong index or a NaN some decades on.
//!
//! `State::check_invariants` reads the world and changes nothing. `run_years` calls it after every year in a debug
//! build, and `tests/world.rs` calls it after every year over several seeds and sizes; a release build never does.

use crate::people::NONE;
use crate::state::State;

/// `x` is `NONE` or an index below `n`.
fn opt(x: usize, n: usize) -> bool { x == NONE || x < n }

impl State {
    /// The first thing found wrong with the world, or `Ok` when it holds together:
    ///
    /// - every row sits at its own id, and every id a living person, a standing town, a realm or a house keeps
    ///   names a row that exists (`NONE` where absence is allowed);
    /// - the list of the living is in id order and holds everyone alive;
    /// - the towns-by-realm index is in id order, names only towns that exist, and holds every standing town under
    ///   its own realm (unless it has declared itself partial);
    /// - populations, stores and purses are numbers: no NaN, no infinity, no standing town of fewer than no people;
    /// - every living person belongs to a realm that exists;
    /// - the tables between realms have a row and a column for every realm.
    pub fn check_invariants(&self) -> Result<(), String> {
        let (nc, nt, nk, nh) = (self.chars.len(), self.towns.len(), self.realms.len(), self.houses.len());
        let y = self.year;

        // rows at their own ids
        // (of the people and the things, those kept: the forgotten read as shades, and the living are never among them)
        if let Some(i) = self.chars.ids().find(|&i| self.chars[i].id != i) { return Err(format!("year {y}: person {i} carries id {}", self.chars[i].id)); }
        if let Some(&c) = self.living.iter().find(|&&c| !self.chars.has(c)) { return Err(format!("year {y}: person {c} is on the living list and forgotten")); }
        if self.chars.count() as u64 + self.forgotten.people != nc as u64 { return Err(format!("year {y}: {} people kept and {} forgotten do not make the {nc} ever born", self.chars.count(), self.forgotten.people)); }
        if self.items.count() as u64 + self.forgotten.things != self.items.len() as u64 { return Err(format!("year {y}: {} things kept and {} forgotten do not make the {} ever made", self.items.count(), self.forgotten.things, self.items.len())); }
        if self.log.len() != self.log_kind.len() || self.battles_fought.len() != self.battle_sides.len() { return Err(format!("year {y}: a record and the list beside it have parted in length")); }
        if let Some(i) = (0..nt).find(|&i| self.towns[i].id != i) { return Err(format!("year {y}: town {i} carries id {}", self.towns[i].id)); }
        if let Some(i) = (0..nk).find(|&i| self.realms[i].id != i) { return Err(format!("year {y}: realm {i} carries id {}", self.realms[i].id)); }
        if let Some(i) = self.houses.ids().find(|&i| self.houses[i].id != i) { return Err(format!("year {y}: house {i} carries id {}", self.houses[i].id)); }

        // the living list: in id order, in range, and holding everyone alive
        if let Some(w) = self.living.windows(2).find(|w| w[0] >= w[1]) { return Err(format!("year {y}: the living list is out of order at {} then {}", w[0], w[1])); }
        if let Some(&c) = self.living.iter().find(|&&c| c >= nc) { return Err(format!("year {y}: the living list names person {c} of {nc}")); }
        let alive = self.chars.iter().filter(|c| c.alive).count();
        let listed = self.living.iter().filter(|&&c| self.chars[c].alive).count();
        if alive != listed {
            let missing = self.chars.iter().find(|c| c.alive && self.living.binary_search(&c.id).is_err()).map(|c| c.id).unwrap_or(NONE);
            return Err(format!("year {y}: {alive} people are alive but the living list holds {listed} of them (person {missing} is missing)"));
        }

        // people: a realm that exists, kin and house that exist, a purse that is a number
        for &i in &self.living {
            let c = &self.chars[i];
            if !c.alive { continue; }
            if c.realm >= nk { return Err(format!("year {y}: {} (person {i}) belongs to realm {} of {nk}", c.name, c.realm)); }
            if c.people >= 4 { return Err(format!("year {y}: {} (person {i}) is of people {}", c.name, c.people)); }
            if !opt(c.house, nh) { return Err(format!("year {y}: {} (person {i}) is of house {} of {nh}", c.name, c.house)); }
            for (what, x) in [("father", c.father), ("mother", c.mother), ("spouse", c.spouse)] {
                if !opt(x, nc) { return Err(format!("year {y}: {} (person {i}) has {what} {x} of {nc}", c.name)); }
            }
            if let Some(&k) = c.children.iter().find(|&&k| k >= nc) { return Err(format!("year {y}: {} (person {i}) has child {k} of {nc}", c.name)); }
            if let Some(&f) = c.former.iter().find(|&&f| f >= nc || f == c.spouse) { return Err(format!("year {y}: {} (person {i}) has earlier spouse {f} of {nc}, or wed to them still", c.name)); }
            if !opt(c.home, nt) { return Err(format!("year {y}: {} (person {i}) is at home in town {} of {nt}", c.name, c.home)); }
            if !c.gold.is_finite() { return Err(format!("year {y}: {} (person {i}) has gold {}", c.name, c.gold)); }
        }

        // houses
        for h in &self.houses {
            if h.founder >= nc { return Err(format!("year {y}: house {} was founded by person {} of {nc}", h.name, h.founder)); }
            if h.people >= 4 { return Err(format!("year {y}: house {} is of people {}", h.name, h.people)); }
        }

        // towns: a realm that exists, a place on the map, and numbers for people and stores
        for t in &self.towns {
            if t.realm >= nk { return Err(format!("year {y}: {} (town {}) is of realm {} of {nk}", t.name, t.id, t.realm)); }
            if t.pos.0 >= self.map.h || t.pos.1 >= self.map.w { return Err(format!("year {y}: {} (town {}) stands at {:?}, off a {} x {} map", t.name, t.id, t.pos, self.map.w, self.map.h)); }
            if !t.pop.is_finite() { return Err(format!("year {y}: {} (town {}) has {} people", t.name, t.id, t.pop)); }
            // (a fallen town may be left holding a count below nothing: what felled it took more than were there)
            if !t.alive { continue; }
            if t.pop < 0.0 { return Err(format!("year {y}: {} (town {}) stands with {} people", t.name, t.id, t.pop)); }
            if !t.wealth.is_finite() || !t.food.is_finite() { return Err(format!("year {y}: {} (town {}) has wealth {} and food {}", t.name, t.id, t.wealth, t.food)); }
            // the food it bought and ate: nought or more, and never more than was on its table
            if !(t.fed.is_finite() && t.fed >= 0.0 && t.fed <= t.food) { return Err(format!("year {y}: {} (town {}) ate {} bought food of {} on its table", t.name, t.id, t.fed, t.food)); }
            // what trade paid it: a gain of nought or more, and a market nought to ten busy
            if !(t.trade_gain.is_finite() && t.trade_gain >= 0.0 && (0.0..=10.0).contains(&t.trade)) {
                return Err(format!("year {y}: {} (town {}) gains {} from trade and is {} busy", t.name, t.id, t.trade_gain, t.trade));
            }
            // its coin: a number (below nought where it owes for what it bought on credit)
            if t.coin.is_some_and(|c| !c.is_finite()) { return Err(format!("year {y}: {} (town {}) holds {:?} in coin", t.name, t.id, t.coin)); }
            // its stores: its granary and its merchants' grain, nought or more (rules 24)
            if !(t.merchant_grain.is_finite() && t.merchant_grain >= 0.0 && t.granary.is_none_or(|g| g.is_finite() && g >= 0.0)) {
                return Err(format!("year {y}: {} (town {}) holds {:?} in its granary and {} with its merchants", t.name, t.id, t.granary, t.merchant_grain));
            }
            if !opt(t.lord, nc) { return Err(format!("year {y}: {} (town {}) has lord {} of {nc}", t.name, t.id, t.lord)); }
        }

        // realms: a ruler and a house that exist, a purse that is a number
        for k in &self.realms {
            if k.people >= 4 { return Err(format!("year {y}: {} (realm {}) is of people {}", k.name, k.id, k.people)); }
            if !k.gold.is_finite() { return Err(format!("year {y}: {} (realm {}) has gold {}", k.name, k.id, k.gold)); }
            if !(k.public_grain.is_finite() && k.public_grain >= 0.0) { return Err(format!("year {y}: {} (realm {}) holds {} in its granary", k.name, k.id, k.public_grain)); }
            if !opt(k.ruler, nc) { return Err(format!("year {y}: {} (realm {}) is ruled by person {} of {nc}", k.name, k.id, k.ruler)); }
            if !opt(k.house, nh) { return Err(format!("year {y}: {} (realm {}) is of house {} of {nh}", k.name, k.id, k.house)); }
            if !opt(k.overlord, nk) { return Err(format!("year {y}: {} (realm {}) answers to realm {} of {nk}", k.name, k.id, k.overlord)); }
        }

        // the towns-by-realm index
        if !self.realm_towns_partial {
            for (k, v) in self.realm_towns.iter().enumerate() {
                if let Some(w) = v.windows(2).find(|w| w[0] >= w[1]) { return Err(format!("year {y}: realm {k}'s towns are out of order at {} then {}", w[0], w[1])); }
                if let Some(&t) = v.iter().find(|&&t| t >= nt) { return Err(format!("year {y}: realm {k}'s towns name town {t} of {nt}")); }
            }
            for t in self.towns.iter().filter(|t| t.alive) {
                if !self.realm_towns.get(t.realm).is_some_and(|v| v.binary_search(&t.id).is_ok()) {
                    return Err(format!("year {y}: {} (town {}) is of realm {} but is not among that realm's towns", t.name, t.id, t.realm));
                }
            }
        }

        // the map of owners names towns that exist
        if let Some(&o) = self.owner.v.iter().find(|&&o| o < -1 || o >= nt as i64) { return Err(format!("year {y}: a cell is owned by town {o} of {nt}")); }

        // the markets: in the order of their towns, holding numbers a market can hold, and bounded
        let tr = &self.trade;
        if let Some(w) = tr.markets.windows(2).find(|w| w[0].town >= w[1].town) { return Err(format!("year {y}: the markets are out of order at towns {} then {}", w[0].town, w[1].town)); }
        for m in &tr.markets {
            if m.town >= nt { return Err(format!("year {y}: a market is of town {} of {nt}", m.town)); }
            for g in 0..crate::goods::G {
                let d = &crate::goods::GOODS[g];
                let (s, p, f) = (m.stock.0[g], m.price.0[g], m.supply.0[g]);
                if !(s >= 0.0 && s.is_finite()) { return Err(format!("year {y}: the market of {} holds {s} of {}", self.towns[m.town].name, d.name)); }
                if !(p == 0.0 || (p >= 0.09 * d.base && p <= 10.0 * d.base)) { return Err(format!("year {y}: {} is {p} a load in {}, against a base of {}", d.name, self.towns[m.town].name, d.base)); }
                if !(0.0..=1.0).contains(&f) { return Err(format!("year {y}: {} is supplied with {f} of its want of {}", self.towns[m.town].name, d.name)); }
                if !(m.demand.0[g] >= 0.0 && m.demand.0[g].is_finite()) { return Err(format!("year {y}: {} is asked for {} of {}", self.towns[m.town].name, m.demand.0[g], d.name)); }
            }
            // what it paid in tolls and what it could not pay for: gold, nought or more
            if !(m.tolls >= 0.0 && m.tolls.is_finite() && m.short >= 0.0 && m.short.is_finite() && m.coin.is_finite()) {
                return Err(format!("year {y}: the market of {} paid {} in tolls and fell {} short", self.towns[m.town].name, m.tolls, m.short));
            }
        }
        if tr.lanes.len() > crate::trade::LANES || tr.hist.len() > 4 || tr.hist.iter().any(|h| h.len() > crate::trade::RING) {
            return Err(format!("year {y}: the markets keep {} lanes and rings of {:?}", tr.lanes.len(), tr.hist.iter().map(|h| h.len()).collect::<Vec<_>>()));
        }
        if let Some(l) = tr.lanes.iter().find(|l| l.from >= nt || l.to >= nt || l.good as usize >= crate::goods::G) { return Err(format!("year {y}: a lane runs from town {} to town {} of {nt} in good {}", l.from, l.to, l.good)); }
        if let Some(r) = tr.realms.iter().find(|r| r.realm >= nk) { return Err(format!("year {y}: the markets keep books for realm {} of {nk}", r.realm)); }

        // the tables between realms cover every realm
        for (what, rows, cols) in [("relation", self.relation.len(), self.relation.iter().map(|r| r.len()).min()),
                                   ("war", self.war.len(), self.war.iter().map(|r| r.len()).min()),
                                   ("truce", self.truce.len(), self.truce.iter().map(|r| r.len()).min())] {
            if rows < nk || cols.is_some_and(|c| c < nk) { return Err(format!("year {y}: the {what} table is {rows} x {} for {nk} realms", cols.unwrap_or(0))); }
        }
        if let Some(x) = self.relation.iter().flatten().find(|x| x.is_nan()) { return Err(format!("year {y}: a relation between realms is {x}")); }
        Ok(())
    }
}
