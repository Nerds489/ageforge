//! The crown's purse and who runs it: the council, taxes and the levy (civics.armies_year), trade between realms
//! (markets.trade_year), gold and credit (markets.money_year), and the ruler's stewardship of the economy
//! (stewardship.py): buildings, relief, and the realm's judgement of its ruler.

use crate::economy::thousands;
use crate::people::*;
use crate::state::State;
use crate::tables::*;

pub const BUILDINGS: [(&str, f64, &str, Option<&str>); 8] = [
    ("Mill and Granary", 6.0, "farm", None), ("Mine Works", 8.0, "mine", None), ("Workshops", 7.0, "craft", None),
    ("Market Hall", 7.0, "trade", Some("Coinage")), ("Harbour", 10.0, "trade", Some("Longships")),
    ("School", 9.0, "skill", Some("Monastery Schools")), ("Housing", 4.0, "housing", None),
    ("Arcane College", 9.0, "arcane", Some("Monastery Schools")),
];
pub const B_MILL: usize = 0;
pub const B_MINE: usize = 1;
pub const B_WORKSHOPS: usize = 2;
pub const B_MARKET: usize = 3;
pub const B_HARBOUR: usize = 4;
pub const B_SCHOOL: usize = 5;
pub const B_HOUSING: usize = 6;
pub const B_COLLEGE: usize = 7;
const MAX_LEVEL: u8 = 5;
const SEAT_TITLES: [&str; 6] = ["Marshal", "Steward", "Spymaster", "Court Mage", "Loremaster", "Lord Admiral"];
const SECTOR_OF: [&str; 7] = ["farm", "mine", "craft", "trade", "clergy", "service", "arcane"];

/// Years the lenders remember a default: no second settlement inside them.
pub const DEFAULT_GAP: i64 = 25;
/// The share of a defaulted debt the lenders write off; the rest is rescheduled.
pub const HAIRCUT: f64 = 0.5;
/// Lenders treat only with a crown whose yearly revenue would keep one regiment (MAA cost 1.0 x 8).
pub const LENDERS_FLOOR: f64 = 8.0;
/// Years of revenue a crown may still owe its own people when it first strikes coin.
pub const COIN_ARREARS: f64 = 1.0;
/// How far a crown in crisis can raise its taxes above the customary rate.
pub const SURTAX_MAX: f64 = 0.4;
/// The share of what a crown that strikes coin spent at home in the year (`HOME_SPENDING`) that reaches its own towns
/// as coin, shared by their people: wages, upkeep and works are paid where people live (rules 19).
pub const PAID_IN: f64 = 0.1;
/// The share of a crown's taxes of the year that its towns pay in coin, each by the coin it holds and at most
/// `TAKEN_MOST` of it (rules 19).
pub const TAKEN: f64 = 0.2;
pub const TAKEN_MOST: f64 = 0.3;
/// The share of a town's debt for goods bought on credit that is written off in a year (rules 19).
pub const EASE: f64 = 0.25;
/// What a crown spends at home, by its books: its soldiers, its court, its buildings and works, and its poor relief.
/// Interest, tribute and patronage go to lenders, other crowns and named people, not to the towns.
pub const HOME_SPENDING: [&str; 10] = ["army upkeep", "regiments", "muster", "court", "decisions", "buildings", "buildings upkeep",
                                       "poor relief", "great works", "monuments"];
/// How much of that surtax the towns feel in their mood.
pub(crate) const SURTAX_MOOD: f64 = 1.0;
/// The fixed part of a court's cost is at most this share of revenue.
pub(crate) const COURT_FLOOR_SHARE: f64 = 0.1;

pub fn stage(inn: &std::collections::HashSet<&'static str>) -> u32 {
    if inn.contains("Banking Houses") { 2 } else if inn.contains("Coinage") { 1 } else { 0 }
}

impl State {
    /// The year's bookings go into the ledger (events.book): sums by year, realm and category, and the notable
    /// movements by name.
    pub fn settle_books(&mut self) {
        self.coin_round();
        let y = self.year;
        for (k, cat, amount, note, who) in std::mem::take(&mut self.books) {
            if amount == 0.0 { continue; }
            let row = self.ledger.entry((y, k)).or_default();
            match row.iter_mut().find(|x| x.0 == cat) { Some(x) => x.1 += amount, None => row.push((cat, amount)) }
            if !note.is_empty() || amount.abs() >= 1000.0 { self.tx.push((y, k, cat, amount, note, who)); }
        }
        if self.tx.len() > 20000 { self.tx.drain(..5000); }
    }

    /// The year's coin round (rules 19), run on the year's books before they are settled. A crown that strikes coin
    /// takes `TAKEN` of its taxes in coin from its towns that hold coin, by what each holds, and pays `PAID_IN` of
    /// what it spent at home into its towns' coin by their people, so coin reaches towns that sell nothing. Then every
    /// town's debt for goods bought on credit that is left eases by `EASE`, written off: its sellers were paid in full
    /// when it bought, so no one is owed it. The crown's gold is not touched: its books already hold the taxes and the
    /// spending. Each part is kept in `State::coin_books`.
    pub fn coin_round(&mut self) {
        let n = self.realms.len();
        let (mut spent, mut taxes) = (vec![0.0; n], vec![0.0; n]);
        for &(k, cat, amount, _, _) in &self.books {
            if k >= n { continue; }
            if cat == "taxes" { taxes[k] += amount.max(0.0); } else if HOME_SPENDING.contains(&cat) { spent[k] -= amount.min(0.0); }
        }
        for k in 0..n {
            if !self.active(k) || self.realms[k].credit.is_none() || spent[k] + taxes[k] <= 0.0 { continue; }
            let towns: Vec<usize> = self.alive_towns_of(k).into_iter().filter(|&t| self.towns[t].coin.is_some()).collect();
            if towns.is_empty() { continue; }
            let have: f64 = towns.iter().map(|&t| self.towns[t].coin.unwrap().max(0.0)).sum();
            let take = (TAKEN * taxes[k]).min(TAKEN_MOST * have);
            let people: f64 = towns.iter().map(|&t| self.towns[t].pop).sum();
            let pay = PAID_IN * spent[k];
            for &t in &towns {
                let s = &mut self.towns[t];
                let c = s.coin.unwrap();
                let out = if take > 0.0 { take * c.max(0.0) / have } else { 0.0 };
                let back = if people > 0.0 { pay * s.pop / people } else { pay / towns.len() as f64 };
                s.coin = Some(c - out + back);
            }
            self.coin_books[0] += pay;
            self.coin_books[1] += take;
        }
        if EASE > 0.0 {
            for s in self.towns.iter_mut() {
                if let Some(c) = s.coin.filter(|&c| c < 0.0 && s.alive) { s.coin = Some(c * (1.0 - EASE)); self.coin_books[2] -= c * EASE; }
            }
        }
    }

    /// The living towns of a realm, in id order. Read from the towns-by-realm index (`State::realm_towns`), so it
    /// costs the realm's own towns, not every town ever founded.
    pub fn alive_towns_of(&self, k: usize) -> Vec<usize> {
        let walk = || (0..self.towns.len()).filter(|&t| self.towns[t].alive && self.towns[t].realm == k).collect::<Vec<usize>>();
        if self.realm_towns_partial { return walk(); }
        // sized from the index's row, which the sweep keeps close to the realm's living towns: no regrowing as it fills
        let out: Vec<usize> = self.realm_towns.get(k).map(|v| {
            let mut out = Vec::with_capacity(v.len());
            out.extend(v.iter().copied().filter(|&t| self.towns[t].alive && self.towns[t].realm == k));
            out
        }).unwrap_or_default();
        debug_assert_eq!(out, walk(), "the towns-by-realm index missed a change of realm");
        out
    }

    pub fn active(&self, k: usize) -> bool {
        !self.realms[k].extinct && self.realms[k].ruler != NONE
    }

    /// A new realm needs a row and a column in the tables of war and peace (world.grow_tables).
    pub fn grow_tables(&mut self) {
        let n = self.realms.len();
        let old = self.relation.len();
        for row in self.relation.iter_mut() { row.resize(n, 0.0); }
        while self.relation.len() < n { self.relation.push(vec![0.0; n]); }
        // a new realm meets the others as its people meet theirs: the peoples' table, less a little for kin rivals
        for i in 0..n {
            for j in 0..n {
                if (i >= old || j >= old) && i != j {
                    let (pi, pj) = (self.realms[i].people, self.realms[j].people);
                    self.relation[i][j] = crate::tables::BASE_REL[pi][pj] - if pi == pj { 20.0 } else { 0.0 };
                }
            }
        }
        for row in self.war.iter_mut() { row.resize(n, false); }
        while self.war.len() < n { self.war.push(vec![false; n]); }
        for row in self.war_since.iter_mut() { row.resize(n, 0); }
        while self.war_since.len() < n { self.war_since.push(vec![0; n]); }
        for row in self.weariness.iter_mut() { row.resize(n, 0.0); }
        while self.weariness.len() < n { self.weariness.push(vec![0.0; n]); }
        for row in self.truce.iter_mut() { row.resize(n, 0); }
        while self.truce.len() < n { self.truce.push(vec![0; n]); }
    }

    /// Which luxury and strategic deposits each realm holds this year (resources.realm_resources), and which goods
    /// its seat was supplied with (`Realm.supplied`, read through `Realm::has_resource`).
    pub fn realm_resources(&mut self) {
        let mut held: Vec<Vec<usize>> = vec![vec![]; self.realms.len()];
        for i in 0..self.map.h * self.map.w {
            let (g, o) = (self.res_grid.v[i], self.owner.v[i]);
            if g < 0 || o < 0 { continue; }
            let k = self.towns[o as usize].realm;
            let r = g as usize;
            if !held[k].contains(&r) { held[k].push(r); }
        }
        for (k, h) in held.into_iter().enumerate() {
            self.realms[k].goods = h.iter().copied().filter(|&r| matches!(RESOURCES[r].kind, "luxury" | "strategic")).collect();
            self.realms[k].held = h;
            // and what its seat's market met: last year's, since this year's markets run after (`goods_year`). A realm
            // with no town has no seat and no market, and is supplied with nothing.
            self.realms[k].supplied = self.realm_trade(k).map_or(0, |r| r.supplied);
        }
    }

    /// The council (dynasty.council): weighed afresh every five years, on a new ruler, or when a seat falls empty.
    pub fn councils(&mut self) {
        let y = self.year;
        let mut by_realm: Vec<Vec<usize>> = vec![vec![]; self.realms.len()];
        // the living, in id order (`State::living`): the dead need not be walked to be passed over
        for c in self.living.iter().map(|&i| &self.chars[i]) {
            if c.alive && c.adult(y) && c.realm < self.realms.len() { by_realm[c.realm].push(c.id); }
        }
        for k in 0..self.realms.len() {
            if !self.active(k) { continue; }
            let r = self.realms[k].ruler;
            let cands: Vec<usize> = by_realm[k].iter().copied()
                .filter(|&c| c != r && self.chars[c].disgraced_until <= y).collect();
            let fresh = (y + k as i64) % 5 == 0 || self.realms[k].council_for != r;
            self.realms[k].council_for = r;
            let prev = self.realms[k].council;
            let mut taken: Vec<usize> = vec![];
            // what the ruling house weighs beside the seat's own skill (minds::COUNCIL_FEATURES); skill alone until its mind drifts otherwise
            let cw = self.court_weights(k).map(|x| x.0).unwrap_or(crate::minds::COUNCIL_START);
            let rh = if r != NONE { self.chars[r].house } else { NONE };
            for seat in 0..6 {
                let cur = self.realms[k].council[seat];
                if !fresh && cur != NONE && self.chars[cur].alive && self.chars[cur].realm == k && cur != r && !taken.contains(&cur) {
                    taken.push(cur);
                    continue;
                }
                // (powerful vassals expecting a seat come with titles, slice 4)
                let score = |c: &Character| -> f64 {
                    let skill = match seat {
                        0 => c.attr(1, y),
                        1 => c.attr(2, y) + c.skills[skill("Mercantile")] / 25.0,
                        2 => c.attr(3, y),
                        3 => -1.0, // the court mage needs tiers of magic (slice 6)
                        4 => c.attr(5, y),
                        _ => 0.0,  // seamanship (slice 6)
                    };
                    if seat == 3 || seat == 5 { return skill; }
                    let loyal = if r != NONE { self.opinion(c.id, r) / 10.0 } else { 0.0 };
                    let kin = (rh != NONE && c.house == rh) as u8 as f64 * 5.0;
                    cw[0] * skill + cw[1] * loyal + cw[2] * kin + cw[3] * c.renown / 200.0 + cw[4] * c.age(y) as f64 / 20.0
                };
                // Only the best is seated, and among equals the first in id order (as a stable sort left it). One pass
                // finds it; sorting everyone weighed each candidate's opinion of the ruler at every comparison.
                let mut pick: Option<usize> = None;
                let mut best = 0.0;
                for c in cands.iter().copied().filter(|c| !taken.contains(c)) {
                    let s = score(&self.chars[c]);
                    if pick.is_none() || s.total_cmp(&best) == std::cmp::Ordering::Greater { pick = Some(c); best = s; }
                }
                match pick {
                    Some(p) if seat != 3 => {
                        taken.push(p);
                        if self.realms[k].council[seat] != p {
                            self.realms[k].council[seat] = p;
                            let t = format!("{} of {} from year {}", SEAT_TITLES[seat], self.realms[k].name, y);
                            self.chars[p].titles.push(t);
                            self.chars[p].memories.push((r, "appointed me to the council", 15.0, 0.5, y));
                            let old = prev[seat];
                            if old != NONE && self.chars[old].alive {
                                self.chars[old].memories.push((r, "removed me from the council", -20.0, 1.0, y));
                            }
                        }
                    }
                    _ => self.realms[k].council[seat] = NONE,
                }
            }
        }
    }

    /// What the year's trade paid: each town gains from what its market sold and bought (`trade`), and is as busy as
    /// the goods that passed through it; each realm's books are what crossed its borders, and its crown takes the
    /// tolls paid on loads entering its towns. It reads the markets' year (`goods_year`, run in the land's year) and
    /// moves no goods itself. The tolls are the coin the buying towns paid (rules 19), so a crown takes them in even
    /// if it has lapsed since the market ran: coin paid is never lost on the way.
    pub fn trade_year(&mut self) {
        // last year's are cleared everywhere, so a town that fell or has no market yet keeps none
        for t in self.towns.iter_mut() { t.trade_gain = 0.0; t.trade = 0.0; }
        for k in 0..self.realms.len() { let r = &mut self.realms[k]; r.trade_val = 0.0; r.trade_net = 0.0; r.partners = 0; }
        for m in &self.trade.markets {
            let Some(s) = self.towns.get_mut(m.town) else { continue };
            if !s.alive { continue; }
            let dealt = m.sales + m.purchases;
            s.trade_gain = crate::trade::GAIN * dealt;
            // how busy its market is for its size: the gold that changed hands or passed through, against its income
            s.trade = (crate::trade::BUSY * (dealt + m.through) / s.income.max(1.0)).min(10.0);
        }
        for i in 0..self.trade.realms.len() {
            let (k, exports, imports, customs, partners) = { let r = &self.trade.realms[i]; (r.realm, r.exports, r.imports, r.customs, r.partners) };
            if k >= self.realms.len() { continue; }
            // tolls are only levied where there is coin to pay them in (`trade::routes`), so a realm without it takes
            // none, and only a buyer with coin pays them (a town that barters pays none)
            if customs > 0.0 {
                self.realms[k].gold += customs;
                self.books.push((k, "customs", customs, String::new(), NONE));
            }
            if !self.active(k) { continue; }
            let realm = &mut self.realms[k];
            realm.trade_val = exports + imports;
            realm.trade_net = exports - imports;
            realm.partners = partners;
        }
    }

    /// What the lenders will carry for realm k (money_year's capacity); None while the realm has no coin.
    pub fn credit_line(&self, k: usize) -> Option<f64> {
        let realm = &self.realms[k];
        let credit = realm.credit?;
        let st = stage(&self.cultures[realm.people].innovations);
        let revenue = (realm.income * realm.tax_now * realm.collect).max(1.0);
        Some((0.5 * revenue).max(revenue * if st == 2 { 4.0 } else { 2.0 } * credit / 60.0) * self.houses_lend(k))
    }

    /// How much more the lenders carry for a crown whose realm has great merchant houses (`crafts::great_houses`): a
    /// house that has grown great on its markets lends to its crown, two at most counted.
    fn houses_lend(&self, k: usize) -> f64 {
        1.0 + crate::crafts::HOUSE_LENDS * self.great_houses(k).len().min(2) as f64
    }

    /// The most a crown with coin can put on the table today: its treasury and what is left of its credit.
    pub fn can_raise(&self, k: usize) -> Option<f64> {
        self.credit_line(k).map(|line| (self.realms[k].gold + line).max(0.0))
    }

    /// Gold coin, the mines, lending, and the crown's choices when the lenders say no. The balance of trade is no longer
    /// settled here: coin moves with every sale in the market (rules 19, `trade::goods_year`).
    pub fn money_year(&mut self) {
        // mine royalties (rules 15): the crowns that strike coin take in all what they took when royalties were a tenth
        // of the bullion their lands gave, and share it by what their towns' deposits sold for (`Town.res_wealth`), so
        // the world's royalties are what they were and a realm whose mines and quarries sell takes them. Where no
        // deposit sold anything, each takes its tenth of its own bullion, as before
        let mut bullion = vec![0.0; self.realms.len()];
        let mut sold = vec![0.0; self.realms.len()];
        for k in 0..self.realms.len() {
            if !self.active(k) || stage(&self.cultures[self.realms[k].people].innovations) == 0 { continue; }
            for t in self.alive_towns_of(k) {
                let s = &self.towns[t];
                bullion[k] += s.bullion * (0.6 + 0.8 * s.skill.map(|x| x[1]).unwrap_or(0.35));
                sold[k] += s.res_wealth;
            }
        }
        let (all_bullion, all_sold): (f64, f64) = (bullion.iter().sum(), sold.iter().sum());
        let royalty = |k: usize| if all_sold > 0.0 { 0.1 * all_bullion * sold[k] / all_sold } else { 0.1 * bullion[k] };
        for k in 0..self.realms.len() {
            if !self.active(k) { continue; }
            let towns = self.alive_towns_of(k);
            if towns.is_empty() { continue; }
            let y = self.year;
            let r = self.realms[k].ruler;
            let st = stage(&self.cultures[self.realms[k].people].innovations);
            self.realms[k].income = towns.iter().map(|&t| self.towns[t].income).sum();
            self.realms[k].real_gdp = towns.iter().map(|&t| self.towns[t].real_income).sum();
            let steward = self.realms[k].council[1];
            let ste = if steward != NONE { self.chars[steward].attr(2, y) } else { self.chars[r].attr(2, y) * 0.7 };
            let mint = self.realms[k].mint_skill;
            self.realms[k].collect = (0.75 + 0.02 * ste + 0.05 * mint.min(1.0)).min(1.2);
            if st == 0 {
                let floor = -(20.0f64).max(0.5 * self.realms[k].income);
                if self.realms[k].gold < floor {
                    self.realms[k].gold = floor;
                    let l = self.chars[r].legitimacy.unwrap_or(50.0);
                    self.chars[r].legitimacy = Some((l - 2.0).max(0.0));
                    if self.rng.random() < 0.1 {
                        let t = format!("The warriors of {} go unpaid; {} has nothing left to give them.", self.realms[k].name, self.who(r));
                        self.say("economy", t, true);
                    }
                }
                continue;
            }
            // a realm's first coin: every town of it holds a quarter of its real income in coin, on top of any its
            // traders took in while it bartered; a town that comes to the realm later without coin holds the same
            let first = self.realms[k].credit.is_none();
            if first {
                self.realms[k].credit = Some(45.0 + 10.0 * st as f64);
                // what a coinless crown owed, it owed to its own warriors, not to lenders: the first coin settles the old arrears
                let rev = (self.realms[k].income * self.realms[k].tax_now * self.realms[k].collect).max(1.0);
                self.realms[k].gold = self.realms[k].gold.max(-COIN_ARREARS * rev);
                let t = format!("**Coin.** The mint of {} strikes its first gold.", self.realms[k].name);
                self.say("economy", t, true);
            }
            let wear = 0.996 + 0.002 * mint.min(1.0);
            let mut mined = 0.0;
            for &t in &towns {
                // gold and silver in the town's own land (counted in land_year)
                let bullion = self.towns[t].bullion;
                let s = &mut self.towns[t];
                let coin = match s.coin { None => s.real_income / 4.0, Some(c) if first => c + s.real_income / 4.0, Some(c) => c };
                let m = bullion * (0.6 + 0.8 * s.skill.map(|x| x[1]).unwrap_or(0.35));
                // coin held wears; a town's debt for what it bought on credit does not
                s.coin = Some(if coin > 0.0 { coin * wear } else { coin } + m * 0.9);
                mined += m;
            }
            let money: f64 = towns.iter().map(|&t| self.towns[t].coin.unwrap_or(0.0)).sum();
            let lend = self.houses_lend(k);
            let realm = &mut self.realms[k];
            realm.money = money;
            let royalties = royalty(k);
            realm.gold += royalties;
            self.books.push((k, "mine royalties", royalties, String::new(), NONE));
            self.mined += mined;
            let debt = (-realm.gold).max(0.0);
            let revenue = (realm.income * realm.tax_now * realm.collect).max(1.0);
            let credit = realm.credit.unwrap();
            let line = |c: f64| (0.5 * revenue).max(revenue * if st == 2 { 4.0 } else { 2.0 } * c / 60.0) * lend;
            // credit mends only in the years the crown owes no more than the lenders agreed to carry
            let mend = if debt > line(credit) { 0.0 } else { 1.0 };
            let credit = (credit + mend - 0.8 * (debt / revenue - 3.0).max(0.0)).clamp(0.0, 100.0);
            realm.credit = Some(credit);
            let base = if st == 2 { 0.06 } else { 0.12 };
            realm.rate = (base + 0.02 * debt / revenue + (50.0 - credit).max(0.0) / 250.0).min(0.25);
            let capacity = line(credit);
            if debt > 0.0 { let i = debt.min(capacity) * realm.rate; realm.gold -= i; self.books.push((k, "interest", -i, String::new(), NONE)); }
            if debt > capacity { self.crisis(k, debt, capacity, revenue, ste); }
            else if self.realms[k].surtax > 0.0 { self.realms[k].surtax = (self.realms[k].surtax - 0.1).max(0.0); }
        }
    }

    /// The lenders will lend no more; what the ruler does depends on who the ruler is (markets.crisis).
    fn crisis(&mut self, k: usize, debt: f64, capacity: f64, revenue: f64, ste: f64) {
        let r = self.realms[k].ruler;
        let has = |t: &str| self.chars[r].personality.contains(&PERSONALITY.iter().position(|p| *p == t).unwrap());
        let gap = debt - capacity;
        let honest = has("honest") as i32 + has("just") as i32 + (ste >= 12.0) as i32;
        let venal = has("greedy") as i32 + has("deceitful") as i32 + has("arbitrary") as i32 + has("cruel") as i32;
        // (limits_year rebuilds tax_mult every year, so the crisis levy has its own field and stays until the crisis is over)
        if self.realms[k].surtax < SURTAX_MAX - 0.05 {
            self.realms[k].surtax += 0.1;
            let t = format!("{} raises new taxes to pay the lenders of {}.", self.who(r), self.realms[k].name);
            self.say("economy", t, true);
            self.tyrant_act(r, crate::governance::ACT_SURTAX, "the new taxes");
            self.realms[k].reform += crate::civics::REFORM_SURTAX;
        }
        let loans = self.lean(k, crate::minds::P_LOANS);
        if venal as f64 + crate::minds::LOANS_WEIGHT * loans > honest as f64 && self.rng.random() < 0.6 && self.year - self.realms[k].last_forced >= 5 {
            self.realms[k].last_forced = self.year;
            let towns: Vec<usize> = self.alive_towns_of(k).into_iter().filter(|&t| self.towns[t].coin.unwrap_or(0.0) > 0.0).collect();
            let have: f64 = towns.iter().map(|&t| self.towns[t].coin.unwrap()).sum();
            let take = (gap * 0.8).min(0.3 * have);
            if take > 0.0 {
                for &t in &towns { let c = self.towns[t].coin.unwrap(); self.towns[t].coin = Some(c - take * c / have); }
                self.realms[k].gold += take;
                self.realms[k].credit = Some((self.realms[k].credit.unwrap() - 10.0).max(0.0));
                self.stats_forced.push((self.year, k));
                self.books.push((k, "forced loans", take, String::new(), NONE));
                let first = self.rob_great_houses(k);
                let what = if take >= 1.0 { format!("{} gold", thousands(take)) } else { "the last coin".into() };
                let t = format!("**A forced loan in {}.** {} seizes {what} from the merchants and guilds, {first}against promises no one believes.",
                                self.realms[k].name, self.who(r));
                self.say("economy", t, take < revenue);
                self.tyrant_act(r, crate::governance::ACT_FORCED_LOAN, "the forced loans");
                self.realms[k].reform += crate::civics::REFORM_FISCAL;
                return;
            }
        }
        // austerity: the court is stripped and regiments are paid off until the lenders are satisfied
        let l = self.chars[r].legitimacy.unwrap_or(50.0);
        self.chars[r].legitimacy = Some((l - 1.0).max(0.0));
        self.austerity(k, capacity);
        let owed = (-self.realms[k].gold).max(0.0);
        let limit = (capacity * 1.5).max(revenue);
        if owed <= limit { return; }
        if revenue >= LENDERS_FLOOR && self.year - self.realms[k].last_default >= DEFAULT_GAP {
            self.realms[k].last_default = self.year;
            self.stats_defaults.push((self.year, k));
            self.realms[k].credit = Some((self.realms[k].credit.unwrap() - 40.0).max(0.0));
            self.realms[k].defaults += 1;
            self.bankrupt(k, owed);
            self.tyrant_act(r, crate::governance::ACT_DEFAULT, "breaking the crown's bonds");
            self.realms[k].reform += crate::civics::REFORM_FISCAL;
        } else {
            // a petty crown has no lenders to settle with, and one that defaulted within their memory gets no second
            // hearing: no one advances another coin, and what cannot be paid goes unpaid (as it does before coin)
            let unpaid = -limit - self.realms[k].gold;
            self.realms[k].gold = -limit;
            self.books.push((k, "debts unpaid", unpaid, String::new(), NONE));
            let l = self.chars[r].legitimacy.unwrap_or(50.0);
            self.chars[r].legitimacy = Some((l - 1.0).max(0.0));
            if self.rng.random() < 0.1 {
                let t = format!("No one will lend {} another coin; the crown's soldiers and servants go unpaid.", self.realms[k].name);
                self.say("economy", t, true);
            }
        }
    }

    /// A forced loan falls first on the great merchant houses of the realm, which lent to the crown: their merchants
    /// there lose `HOUSE_ROBBED` of their purses, and a house lends no more until it has held its market
    /// `RISES_AFTER` years again. The houses robbed, for the chronicle's line ("House Varn first, "), or nothing.
    pub fn rob_great_houses(&mut self, k: usize) -> String {
        let y = self.year;
        let great = self.great_houses(k);
        if great.is_empty() { return String::new(); }
        for &i in &self.living {
            let c = &mut self.chars[i];
            if c.alive && c.realm == k && c.profession == Some("merchant") && great.contains(&c.house) { c.gold *= 1.0 - crate::crafts::HOUSE_ROBBED; }
        }
        for e in self.trade.houses.iter_mut() { if great.contains(&e.0) && self.chars[e.1].realm == k { e.3 = y; } }
        let names: Vec<String> = great.iter().map(|&h| self.houses[h].name.clone()).collect();
        format!("{} first, ", crate::prose::list(&names))
    }

    /// A crown the lenders have stopped strips its court and pays off regiments, dearest first, until it owes no more
    /// than `down_to` (economy.austerity, which sold until the crown was out of debt altogether).
    fn austerity(&mut self, k: usize, down_to: f64) {
        if let Some(ct) = self.realms[k].court.as_mut() { ct.amen = [1; 4]; }
        let mut sold = 0;
        while !self.realms[k].maa.is_empty() && -self.realms[k].gold > down_to {
            let realm = &mut self.realms[k];
            let j = (0..realm.maa.len()).max_by(|&a, &b| MAA[realm.maa[a].0].2.total_cmp(&MAA[realm.maa[b].0].2)).unwrap();
            let back = MAA[realm.maa[j].0].2 * 20.0;                    // arms and horses sold back
            realm.maa[j].1 -= 1;
            if realm.maa[j].1 == 0 { realm.maa.remove(j); }
            realm.gold += back;
            self.books.push((k, "austerity", back, String::new(), NONE));
            sold += 1;
        }
        if sold > 0 {
            let t = format!("{} is deep in debt: {sold} regiment{} paid off and the court is stripped bare.", self.realms[k].name, if sold == 1 { " is" } else { "s are" });
            self.say("economy", t, true);
        }
    }

    /// A default is a settlement, not a clean slate (economy.bankrupt): the lenders write off part of what they are
    /// owed and reschedule the rest, at most what the crown's ruined credit will carry. The part written off comes out
    /// of the merchants' coin; half the regiments go, the court is stripped, and the great vassals remember.
    fn bankrupt(&mut self, k: usize, owed: f64) {
        let r = self.realms[k].ruler;
        let keep = ((1.0 - HAIRCUT) * owed).min(self.credit_line(k).unwrap_or(0.0));
        let lost = owed - keep;
        self.realms[k].gold = -keep;
        self.books.push((k, "debts written off", lost, String::new(), NONE));
        let towns: Vec<usize> = self.alive_towns_of(k).into_iter().filter(|&t| self.towns[t].coin.unwrap_or(0.0) > 0.0).collect();
        let have: f64 = towns.iter().map(|&t| self.towns[t].coin.unwrap()).sum();
        let hit = lost.min(0.3 * have);
        if hit > 0.0 { for &t in &towns { let c = self.towns[t].coin.unwrap(); self.towns[t].coin = Some(c - hit * c / have); } }
        let realm = &mut self.realms[k];
        for m in realm.maa.iter_mut() { m.1 /= 2; }
        realm.maa.retain(|m| m.1 > 0);
        if let Some(ct) = realm.court.as_mut() { ct.amen = [1; 4]; }
        let holders: Vec<usize> = self.duchies.values().filter(|d| d.ctrl == k && d.holder != NONE && d.holder != r).map(|d| d.holder).collect();
        for h in holders { self.remember(h, r, "the crown defaulted on its debts", -15.0, 1.0); }
        let l = self.chars[r].legitimacy.unwrap_or(50.0);
        self.chars[r].legitimacy = Some((l - 15.0).max(0.0));
        self.bankruptcies.push((self.year, k));
        let t = format!("**{} is bankrupt.** {} cannot pay the soldiers or the lenders; the lenders write off {} gold and take the rest in slow payments, half the regiments melt away and the court goes threadbare.",
                        self.realms[k].name, self.who(r), thousands(lost));
        self.say("economy", t, false);
    }

    /// The ruler's stewardship: read the realm, build, relieve the poor, and be judged (stewardship.manage_year).
    pub fn manage_year(&mut self) {
        let y = self.year;
        for k in 0..self.realms.len() {
            if !self.active(k) { continue; }
            let towns = self.alive_towns_of(k);
            if towns.is_empty() { continue; }
            let r = self.realms[k].ruler;
            let e = self.realm_economy(k, &towns);
            let steward = self.realms[k].council[1];
            let s = if steward != NONE { self.chars[steward].attr(2, y) } else { 0.0 };
            let rc = &self.chars[r];
            let has = |t: &str| rc.personality.contains(&PERSONALITY.iter().position(|p| *p == t).unwrap());
            let attention = (0.35 + 0.025 * rc.attr(2, y) + 0.02 * s + 0.3 * has("diligent") as u8 as f64 - 0.3 * has("lazy") as u8 as f64
                             - 0.1 * has("content") as u8 as f64 + 0.1 * has("ambitious") as u8 as f64).clamp(0.05, 0.95);
            let judgement = (rc.attr(2, y) + 1.3 * s) / 2.0;
            let (compassionate, just, generous, impatient, greedy) = (has("compassionate"), has("just"), has("generous"), has("impatient"), has("greedy"));
            let upkeep: f64 = towns.iter().map(|&t| (0..8).map(|b| BUILDINGS[b].1 * self.towns[t].bld[b] as f64).sum::<f64>()).sum::<f64>() * 0.01;
            self.realms[k].gold -= upkeep;
            if upkeep > 0.0 { self.books.push((k, "buildings upkeep", -upkeep, String::new(), NONE)); }
            if self.rng.random() > attention {
                self.reckoning(k, &e);
                continue;
            }
            // the house's doctrine moves the bar a ruler's judgement must clear (minds::POLICY)
            let (l_relief, l_tax) = (self.lean(k, crate::minds::P_RELIEF) * crate::minds::RELIEF_BAR_SHIFT, self.lean(k, crate::minds::P_TAX_RELIEF) * crate::minds::RELIEF_BAR_SHIFT);
            if e.poverty > 0.5 && (compassionate || just || judgement > crate::minds::RELIEF_BAR - l_relief) && self.realms[k].gold > 50.0 {
                self.realms[k].gold -= 0.04 * e.gdp;
                self.books.push((k, "poor relief", -0.04 * e.gdp, String::new(), NONE));
                for &t in &towns { if self.towns[t].poverty > 0.45 { self.towns[t].relief = y + 3; } }
                if self.rng.random() < 0.2 {
                    let t = format!("{} opens the granaries and funds the almshouses of {}.", self.who(r), self.realms[k].name);
                    self.say("economy", t, true);
                }
            }
            if e.poverty > 0.6 && self.realms[k].tax_relief <= y && e.debt_ratio < 2.0 && (compassionate || generous || judgement > crate::minds::TAX_RELIEF_BAR - l_tax) {
                self.realms[k].tax_relief = y + 5;
                let t = format!("{} lifts part of the taxes of {} while the poor recover.", self.who(r), self.realms[k].name);
                self.say("economy", t, true);
            }
            let thrift = self.lean(k, crate::minds::P_THRIFT);
            let prudent = judgement >= crate::minds::THRIFT_BAR - crate::minds::THRIFT_BAR_SHIFT * thrift && !impatient;
            let mut budget = self.realms[k].gold - if prudent { 3.0 } else { 0.5 } * (1.0 + crate::minds::THRIFT_RESERVE_SHARE * thrift) * e.revenue.max(10.0) * 0.3;
            let mut opts = self.build_options(k, &e, &towns);
            if opts.is_empty() { self.reckoning(k, &e); continue; }
            let coinage = self.cultures[self.realms[k].people].innovations.contains("Coinage");
            for _ in 0..1 + (judgement > 12.0) as usize {
                let pick = if greedy && self.rng.random() < 0.4 {
                    let cap = towns.iter().copied().find(|&t| self.towns[t].capital)
                        .unwrap_or_else(|| *towns.iter().max_by(|&&a, &&b| self.towns[a].pop.total_cmp(&self.towns[b].pop)).unwrap());
                    (0.0, cap, if coinage { B_MARKET } else { B_WORKSHOPS })
                } else if self.rng.random() < (judgement / 18.0).min(0.9) {
                    *opts.iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap()
                } else {
                    opts[self.rng.integers(0, opts.len() as i64) as usize]
                };
                let (_, t, b) = pick;
                let cost = BUILDINGS[b].1;          // (the Royal Architect's saving comes with courts, slice 4)
                if cost > budget { break; }
                self.towns[t].bld[b] += 1;
                if b == B_HOUSING {
                    let s = &mut self.towns[t];
                    s.housing = Some(s.housing.unwrap_or(s.pop) + 300.0);
                }
                self.realms[k].gold -= cost;
                self.books.push((k, "buildings", -cost, format!("builds {} in {}", BUILDINGS[b].0, self.towns[t].name), NONE));
                budget -= cost;
                self.chars[r].built += 1;
                if self.towns[t].bld[b] >= 3 {
                    let name = BUILDINGS[b].0;
                    let a = if b != B_HOUSING && b != B_WORKSHOPS { format!("{} ", crate::prose::article(name)) } else { String::new() };
                    let text = format!("{} builds {a}{name} at {} (level {}).", self.who(r), self.towns[t].name, self.towns[t].bld[b]);
                    self.say("economy", text, true);
                }
                opts.retain(|o| !(o.1 == t && o.2 == b));
                if opts.is_empty() { break; }
            }
            self.reckoning(k, &e);
        }
    }

    fn build_options(&self, k: usize, e: &Econ, towns: &[usize]) -> Vec<(f64, usize, usize)> {
        let inn = &self.cultures[self.realms[k].people].innovations;
        let mut out = vec![];
        for &t in towns {
            let s = &self.towns[t];
            let sk = s.skill.unwrap_or([0.5; 7]);
            let weight = s.pop.sqrt();
            for (b, &(_, _, aim, need)) in BUILDINGS.iter().enumerate() {
                if s.bld[b] >= MAX_LEVEL || need.is_some_and(|n| !inn.contains(n)) { continue; }
                if b == B_HARBOUR && !s.port { continue; }
                if b == B_MINE && s.jobs[1] <= 0.0 { continue; }
                let gain = match aim {
                    "housing" => 4.0 * s.crowded + 0.5 * (s.poverty - 0.4).max(0.0),
                    "skill" => 0.6 * (1.0 - sk.iter().sum::<f64>() / 7.0) + 0.3 * (e.poverty - 0.4).max(0.0),
                    "farm" => 0.5 * s.labour_short + 0.3 * (1.0 - s.food_prod / s.pop.max(1.0)).max(0.0) + 0.1,
                    _ => {
                        let j = SECTOR_OF.iter().position(|x| *x == aim).unwrap();
                        3.0 * s.jobless + 0.4 * (1.0 - sk[j]) + 0.05
                    }
                };
                out.push((gain * weight / (1.0 + s.bld[b] as f64), t, b));
            }
        }
        out
    }

    fn realm_economy(&mut self, k: usize, towns: &[usize]) -> Econ {
        let pop = { let p: f64 = towns.iter().map(|&t| self.towns[t].pop).sum(); if p == 0.0 { 1.0 } else { p } };
        let (mut poor, mut people) = (0.0, 0.0);
        for &t in towns { for c in 0..3 { let (n, _, pv) = self.towns[t].cls[c]; poor += n * pv; people += n; } }
        let poverty = if people > 0.0 { poor / pop } else { 0.0 };
        let work = { let w: f64 = towns.iter().map(|&t| 0.55 * self.towns[t].pop).sum(); if w == 0.0 { 1.0 } else { w } };
        let jobless = towns.iter().map(|&t| self.towns[t].jobless * 0.55 * self.towns[t].pop).sum::<f64>() / work;
        let realm = &self.realms[k];
        let debt = (-realm.gold).max(0.0);
        let revenue = (realm.income * realm.tax_now * realm.collect).max(1.0);
        let debt_ratio = debt / revenue;
        let distress = (((debt_ratio - 1.5) / 4.0).max(0.0) + (poverty - 0.45).max(0.0) * 2.0 + jobless * 3.0).clamp(0.0, 1.0);
        self.realms[k].econ_distress = distress;
        Econ { poverty, debt_ratio, revenue, gdp: self.realms[k].real_gdp, distress }
    }

    /// The realm judges its ruler by how it fares.
    fn reckoning(&mut self, k: usize, e: &Econ) {
        let r = self.realms[k].ruler;
        let prev = self.realms[k].econ_prev_gdp;
        self.realms[k].econ_prev_gdp = Some(e.gdp);
        let l = self.chars[r].legitimacy.unwrap_or(50.0);
        if e.distress < 0.1 && e.poverty < 0.45 {
            self.chars[r].legitimacy = Some((l + 0.4).min(100.0));
            if let Some(p) = prev { if e.gdp > p * 1.01 {
                let b = self.chars[r].built as f64;
                self.chars[r].renown += 0.5 + 0.1 * b.sqrt();
            } }
        } else if e.distress > 0.5 {
            self.chars[r].legitimacy = Some((l - e.distress).max(0.0));
            // (the lords' blame lands on duchy holders: titles, slice 4)
            if self.rng.random() < 0.2 && self.rng.random() < 0.3 {
                let why = if e.debt_ratio > 3.0 { "debts" } else if e.poverty > 0.5 { "hunger and want" } else { "idle hands" };
                let t = format!("The lords of {} blame {} for the {why} that grip the realm.", self.realms[k].name, self.who(r));
                self.say("politics", t, false);
            }
        }
    }

    /// How the chronicle names a person (world.who, for rulers and the rest).
    pub fn who(&self, cid: usize) -> String {
        let c = &self.chars[cid];
        let full = match &c.regnal { Some(n) => format!("{} {}", c.name, n), None => c.name.clone() };
        if let Some((_, _, None)) = c.ruled {
            return format!("{} {full}", self.title_of(cid));
        }
        let cls = CLASSES[c.classes.last().unwrap().0].name;
        format!("{full} ({} {cls} {})", SINGULAR[c.people], c.level)
    }
}

pub struct Econ {
    pub poverty: f64,
    pub debt_ratio: f64,
    pub revenue: f64,
    pub gdp: f64,
    pub distress: f64,
}

/// A skill's index by its name (`power::skill_ix`, under the name this file has always used).
pub use crate::power::skill_ix as skill;
