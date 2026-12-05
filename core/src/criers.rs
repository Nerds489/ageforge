//! The criers: what the markets give the chronicle. A price far from what a town is used to, a seat that goes without
//! a good it had, a good first sold far from where it is made, and the busy roads a war or a blockade cuts (told in
//! the war's or the battle's own entry, never on a line of its own). A Legendary piece sold from one realm to another
//! (a lot, `trade.rs` `Lot`) is told too, one a year at most.
//!
//! **Words only.** Nothing here draws from either generator or changes a price, a stock or a purse. It reads the
//! year's markets and writes the chronicle and the markets' memory of what they have told and of the way each town
//! last bought each good (`Market.told`, `way`, `by_sea`, `far`, `Trade.dearths`). A wording is chosen by
//! `prose::pick`, from the year and the ids the line is about.
//!
//! **No price is told without its cause,** found in a fixed order, the first that holds: the town is besieged; the
//! ports its goods came through are blockaded; the road it bought by is shut by a war (the realm is named); pirates or
//! a sea beast take more than a fifth at a harbour on the way; a calamity or raiders have stopped the caravans; the
//! the gods forbid its realm to trade with the seller's, or have shut the roads of the seller or of the town it bought
//! through; pirates or a sea beast take more than a fifth at a harbour on the way; a calamity or raiders have stopped the
//! caravans; the seller has little to spare; the seller has fallen. A cheap price is told when a new seller sends the
//! good, when the town has come to make its own, or when its seller has more than it can sell. A price with none of
//! these is not news.

use crate::goods::*;
use crate::people::NONE;
use crate::prose::{cap, count_words, list, pick};
use crate::state::State;
use crate::trade::{Heard, LeagueNews, Parting, GRUDGE_YEARS};

/// A price is told when it stands at this many times what its town is used to (its norm), or under the inverse.
pub const MOVED: f64 = 2.0;
/// The most price lines told in a year in the whole world: the largest moves that have a cause.
pub const PRICES_A_YEAR: usize = 6;
/// A town's prices are told once in this many years at most.
pub const TOLD_EVERY: i64 = 20;
/// A town is worth a price line when it has more people than this or is a seat.
pub const TOWN_OF_NOTE: f64 = 2000.0;
/// A way a town bought by is a cause only while it is this recent: the span of the norm it is measured against.
const WAY_KEPT: i64 = 20;
/// A seat goes without a good in the chronicle when its want met falls under this share in a year after the realm was
/// supplied with it (`RealmTrade.supplied`: half its want met, or a year of it in store).
const DEARTH: f64 = 0.25;
/// A realm's dearth of a good is told once in this many years at most,
pub const DEARTH_EVERY: i64 = 30;
/// and only once it has lasted this many years more than the one it began in (most last a year or two: a seat's
/// buyers leave a seller the year it runs dry and come back the year after),
const DEARTH_WAIT: i64 = 2;
/// and this many lines in a year at most in the world, the most populous seat first. A realm that holds a deposit of the
/// good is not short of it, whatever its seat's market holds (`supplied_with`), so it is never told.
pub const DEARTHS_A_YEAR: usize = 1;
/// A good is from a new source when a town first sells it over more than this many links.
pub const FAR: usize = 4;
/// The most new sources told in a year.
pub const NEW_A_YEAR: usize = 1;
/// Pirates and sea beasts are a cause when they take more than this share at a harbour.
const PIRATES: f64 = 0.2;
/// A seller is short when its own price stands at this many times its norm; it has a glut under the inverse.
const SHORT: f64 = 1.5;

/// The goods whose price is told: the necessities and the strategic goods a town's own people want. The foods are the
/// harvest's to tell, and the goods only a seat wants (war beasts, the rare ores, dragonbone) the dearth's.
pub fn priced(g: usize) -> bool { g > MEAT && (GOODS[g].need || strategic(g)) && GOODS[g].want.iter().any(|&x| x > 0.0) }

/// A good named in the plural ("horses", "mana crystals") takes a plural verb.
fn many(g: usize) -> bool { GOODS[g].name.ends_with('s') }

fn verb<'a>(g: usize, one: &'a str, more: &'a str) -> &'a str { if many(g) { more } else { one } }

/// A good as it names a trade: "the horse trade", "the arms trade".
fn trade_word(g: usize) -> &'static str {
    let n = GOODS[g].name;
    if !many(g) || g == ARMS || g == WARES { n } else { &n[..n.len() - 1] }
}

/// A phrase as it reads inside a sentence: "A fine steel mace" becomes "a fine steel mace", and a name ("The Edge of
/// Dawn") becomes "the Edge of Dawn".
fn lower_first(s: &str) -> String {
    for (big, small) in [("A ", "a "), ("An ", "an "), ("The ", "the ")] { if let Some(r) = s.strip_prefix(big) { return format!("{small}{r}"); } }
    s.to_string()
}

/// "two years", "a year", or nothing for a war begun this year.
fn shut_for(years: i64) -> String {
    match years { i64::MIN..=0 => "is shut".into(), 1 => "has been shut a year".into(), n => format!("has been shut {}", count_words(n, "year")) }
}

/// The share of a load a harbour loses, in words.
fn share(x: f64) -> &'static str { if x <= 0.25 { "a fifth" } else if x <= 0.3 { "a quarter" } else if x <= 0.4 { "a third" } else { "nearly half" } }

/// A compass point from one place to another ("the north-east"), rows running south.
fn compass(from: (usize, usize), to: (usize, usize)) -> &'static str {
    let (dr, dc) = (to.0 as f64 - from.0 as f64, to.1 as f64 - from.1 as f64);
    let a = (-dr).atan2(dc).to_degrees();
    const P: [&str; 8] = ["the east", "the north-east", "the north", "the north-west", "the west", "the south-west", "the south", "the south-east"];
    P[(((a + 22.5).rem_euclid(360.0)) / 45.0) as usize % 8]
}

impl State {
    pub fn sea_named(&self, sea: i32) -> String {
        self.map.sea_names.iter().find(|x| x.0 as i32 == sea).map(|x| x.1.clone()).unwrap_or_else(|| "the open sea".into())
    }

    /// The sea a living town's quay stands on (`Map.sea_of`), if it has one.
    pub fn sea_of_town(&self, town: usize) -> Option<i32> {
        let lie = &self.trade.lie;
        let i = lie.towns.binary_search(&town).ok()?;
        let ix = *lie.sea.get(i)?;
        self.trade.chart.as_ref()?.seas.get(ix as usize).copied()
    }

    /// Pirates or a sea beast taking more than a fifth at a port's harbour, in words.
    fn harbour_robbed(&self, port: usize) -> Option<String> {
        let s = &self.towns[port];
        if !s.port { return None; }
        let k = s.realm;
        let (pirates, beasts) = (self.piracy.get(k).copied().unwrap_or(0.0), self.sea_terror.get(k).copied().unwrap_or(0.0));
        if pirates + beasts <= PIRATES { return None; }
        let sea = self.sea_of_town(port).map(|x| self.sea_named(x)).unwrap_or_else(|| "the open sea".into());
        let lost = share((pirates + beasts).min(0.5));
        if pirates >= beasts { return Some(format!("Pirates on {sea} take {lost} of what comes into the harbour of {}.", s.name)); }
        let near = |m: usize| { let p = self.monsters[m].pos; (p.0 as f64 - s.pos.0 as f64).hypot(p.1 as f64 - s.pos.1 as f64) };
        let beast = self.beasts.iter().copied().filter(|&m| self.monsters[m].alive && self.monsters[m].sea && near(m) < 30.0)
            .max_by(|&a, &b| self.monsters[a].power.total_cmp(&self.monsters[b].power).then(b.cmp(&a)));
        Some(match beast {
            Some(m) => format!("{} haunts {sea}, and {lost} of what sails for {} is lost.", cap(&self.monsters[m].name), s.name),
            None => format!("Sea beasts haunt {sea}, and {lost} of what sails for {} is lost.", s.name),
        })
    }

    /// Why a town's price of a good has risen, in the fixed order of the module's head, or nothing.
    fn why_dear(&self, mi: usize, g: usize, h: &Heard) -> Option<String> {
        let y = self.year;
        let m = &self.trade.markets[mi];
        let town = &self.towns[m.town];
        let k = town.realm;
        if let Some(r) = h.siege.get(mi).copied().flatten() {
            return Some(if r != NONE && r < self.realms.len() { format!("The host of {} lies before its walls.", self.realms[r].name) }
                        else { "A host of rebels lies before its walls.".into() });
        }
        let (s, via, when) = m.way.get(g).copied().unwrap_or((NONE, NONE, 0));
        let known = s != NONE && s < self.towns.len() && y - when <= WAY_KEPT;
        if !known { return self.why_stopped(k, town.landmass, None); }
        let seller = &self.towns[s];
        let sea = m.by_sea & (1 << g) != 0;
        let lost = m.from.get(g).copied().unwrap_or(NONE) != s;
        if sea && lost {
            for r in [k, seller.realm] {
                if self.realms[r].blockaded > y { return Some(format!("The ports of {} are blockaded.", self.realms[r].name)); }
            }
        }
        if lost {
            for x in [via, if sea { NONE } else { s }] {
                if x == NONE || !self.towns[x].alive { continue; }
                let r = self.towns[x].realm;
                if r != k && self.war[k][r] {
                    return Some(format!("The road from {} {} by the war with {}.", self.towns[x].name, shut_for(y - self.war_since[k][r]), self.realms[r].name));
                }
            }
        }
        if lost {
            // the gods' hand: an embargo between the town's realm and its seller's, or the roads of the seller or of the
            // town it bought through shut
            let r = seller.realm;
            if r != k && seller.alive && self.embargoes().binary_search(&(k.min(r), k.max(r))).is_ok() {
                return Some(format!("The gods forbid all trade between {} and {}.", self.realms[k].name, self.realms[r].name));
            }
            for x in [s, via] {
                if x != NONE && self.trade.closed.iter().any(|c| c.0 == x && c.1 >= y) { return Some(format!("The gods have shut the roads of {}.", self.towns[x].name)); }
            }
        }
        if sea { for p in [m.town, s] { if let Some(t) = self.harbour_robbed(p) { return Some(t); } } }
        if let Some(t) = self.why_stopped(k, town.landmass, Some(s)) { return Some(t); }
        if !seller.alive { return Some(format!("{}, which sold it {}, has fallen.", seller.name, GOODS[g].name)); }
        if let Some(ms) = self.market_of(s) {
            if lost && ms.norm.0[g] > 0.0 && ms.price.0[g] > SHORT * ms.norm.0[g] {
                return Some(format!("{}, which sold it {}, has {} to spare.", seller.name, GOODS[g].name, verb(g, "little", "few")));
            }
        }
        None
    }

    /// A calamity or raiders stopping the caravans of the town's realm or of its seller's.
    fn why_stopped(&self, k: usize, land: i32, seller: Option<usize>) -> Option<String> {
        let y = self.year;
        let mut realms = vec![(k, land)];
        if let Some(s) = seller { if self.towns[s].alive { realms.push((self.towns[s].realm, self.towns[s].landmass)); } }
        for (r, land) in realms {
            if self.realms[r].trade_shock <= y { continue; }
            let calamity = self.beasts.iter().copied().find(|&m| self.monsters[m].alive && self.monsters[m].kind == "calamity" && self.monsters[m].crashed && self.monsters[m].landmass == land);
            return Some(match calamity {
                Some(m) => format!("With {} abroad, no caravan moves on {}.", self.monsters[m].name, self.land_name(land)),
                None => format!("Raiders have frightened the caravans of {} off the roads.", self.realms[r].name),
            });
        }
        None
    }

    /// The market of a realm's seat, if the seat meets under a quarter of its want of a good this year.
    fn seat_short(&self, k: usize, g: usize) -> Option<usize> {
        let seat = self.capital_of(k);
        if seat == NONE { return None; }
        let mi = self.trade.markets.binary_search_by(|m| m.town.cmp(&seat)).ok()?;
        (self.trade.markets[mi].supply.0[g] < DEARTH).then_some(mi)
    }

    /// Why a town's price of a good has fallen, or nothing.
    fn why_cheap(&self, mi: usize, g: usize, h: &Heard) -> Option<String> {
        let y = self.year;
        let m = &self.trade.markets[mi];
        let (s, _, when) = m.way.get(g).copied().unwrap_or((NONE, NONE, 0));
        let known = s != NONE && s < self.towns.len() && y - when <= WAY_KEPT;
        let now = m.from.get(g).copied().unwrap_or(NONE);
        if now != NONE && (!known || now != s) {
            let sea = h.ways.iter().any(|w| w.0 as usize == mi && w.1 as usize == g && w.4);
            let it = verb(g, "it", "them");
            return Some(if sea { format!("now that ships bring {it} from {}", self.towns[now].name) } else { format!("now that {} sends {it}", self.towns[now].name) });
        }
        if known && now == NONE && h.makes.get(mi).is_some_and(|b| b & (1 << g) != 0) {
            return Some(if GOODS[g].mined { "now that it digs its own".into() } else { "now that it has its own".into() });
        }
        if now != NONE && now == s {
            if let Some(ms) = self.market_of(s) {
                if ms.norm.0[g] > 0.0 && ms.price.0[g] * SHORT < ms.norm.0[g] { return Some(format!("now that {} has more than it can sell", self.towns[s].name)); }
            }
        }
        None
    }

    /// The year's lines from the markets (`goods_year` step 10), then the markets' memory of the ways they bought by.
    pub fn cry(&mut self, h: Heard) {
        if self.trade.quiet { return; }
        let y = self.year;
        let mut lines: Vec<(String, bool)> = vec![];

        // prices: the largest moves of the year that have a cause, six at most, a town once in twenty years
        let mut moves: Vec<(f64, usize, usize, bool)> = vec![];
        for (mi, m) in self.trade.markets.iter().enumerate() {
            let t = &self.towns[m.town];
            if !(t.pop > TOWN_OF_NOTE || t.capital) || (m.told > 0 && y - m.told < TOLD_EVERY) { continue; }
            for g in (0..G).filter(|&g| priced(g)) {
                let (p, n) = (m.price.0[g], m.norm.0[g]);
                if !(p > 0.0 && n > 0.0) { continue; }
                if p > MOVED * n { moves.push(((p / n).ln(), mi, g, true)); } else if p * MOVED < n { moves.push(((n / p).ln(), mi, g, false)); }
            }
        }
        moves.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        let mut told: Vec<usize> = vec![];
        for &(_, mi, g, up) in &moves {
            if told.len() == PRICES_A_YEAR { break; }
            if told.contains(&mi) { continue; }
            let m = &self.trade.markets[mi];
            let (good, town) = (cap(GOODS[g].name), self.towns[m.town].name.clone());
            let line = if up {
                self.why_dear(mi, g, &h).map(|why| (format!("**{good} {} in price in {town}.** {why}", verb(g, "doubles", "double")), false))
            } else {
                self.why_cheap(mi, g, &h).map(|why| {
                    let cheap = [verb(g, "is cheap", "are cheap"), verb(g, "sells for little", "sell for little")][pick(y, m.town, g, 2)];
                    (format!("{good} {cheap} in {town} {why}."), true)
                })
            };
            if let Some(l) = line { lines.push(l); told.push(mi); }
        }
        for &mi in &told { self.trade.markets[mi].told = y; }

        // dearths: a strategic good a seat had and has gone without for three years, told with its cause, a realm and
        // good once in thirty years
        let mut dearths = std::mem::take(&mut self.trade.dearths);
        dearths.retain(|d| if d.3 > 0 { y - d.3 < DEARTH_EVERY } else { self.seat_short(d.0, d.1 as usize).is_some() });
        for &(k, before) in &h.supplied {
            if k >= self.realms.len() || self.realms[k].extinct { continue; }
            // a realm that holds a deposit of the good arms, mounts and enchants from it whatever its seat's market holds
            let held = |g: usize| self.realms[k].held.iter().any(|&x| good_of(crate::tables::RESOURCES[x].name) == Some(g));
            for g in (0..G).filter(|&g| strategic(g)) {
                if before & (1 << g) != 0 && !held(g) && self.seat_short(k, g).is_some() && !dearths.iter().any(|d| d.0 == k && d.1 as usize == g) { dearths.push((k, g as u8, y, 0)); }
            }
        }
        // the realms with a dearth due, the most populous seat first; a realm's goods that share a cause are one line
        let mut due: Vec<(f64, usize)> = vec![];
        for d in dearths.iter().filter(|d| d.3 == 0 && y - d.2 >= DEARTH_WAIT) {
            if !due.iter().any(|x| x.1 == d.0) { due.push((self.towns[self.capital_of(d.0)].pop, d.0)); }
        }
        due.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut said = 0;
        for &(_, k) in &due {
            if said == DEARTHS_A_YEAR { break; }
            let mut why: Vec<(String, Vec<usize>)> = vec![];
            let mut seat = NONE;
            // the goods due, then any others the seat has begun to go without for a cause one of them shares
            for due in [true, false] {
                for d in dearths.iter().filter(|d| d.0 == k && d.3 == 0 && (y - d.2 >= DEARTH_WAIT) == due) {
                    let g = d.1 as usize;
                    let Some(mi) = self.seat_short(k, g) else { continue };
                    let Some(w) = self.why_dear(mi, g, &h) else { continue };
                    seat = self.trade.markets[mi].town;
                    match why.iter_mut().find(|x| x.0 == w) { Some(x) => x.1.push(g), None if due => why.push((w, vec![g])), None => {} }
                }
            }
            // the cause that explains the most goods, the first found on a tie
            let Some((w, goods)) = why.into_iter().rev().max_by_key(|x| x.1.len()) else { continue };
            // one good is told with what its lack does; several, with who goes without them
            let goes = if goods.len() == 1 {
                match goods[0] {
                    HORSES => "its riders go unmounted", WAR_BEASTS => "its beast-pens stand empty", IRON => "its smiths go short",
                    TIMBER => "its shipwrights go short", MANA_CRYSTALS => "its mages go without", DRAGONBONE => "its enchanters go without",
                    _ => "its master smiths go without",
                }.to_string()
            } else {
                let mut who: Vec<String> = vec![];
                for &g in &goods {
                    let x = match g { HORSES => "riders", WAR_BEASTS => "beast-handlers", IRON => "smiths", TIMBER => "shipwrights", MANA_CRYSTALS => "mages",
                                      DRAGONBONE => "enchanters", _ => "master smiths" };
                    if !who.iter().any(|y| y == x) { who.push(x.to_string()); }
                }
                format!("its {} go without", list(&who))
            };
            let names: Vec<String> = goods.iter().map(|&g| GOODS[g].name.to_string()).collect();
            let names = match names.len() { 1 => names[0].clone(), n => format!("{} or {}", names[..n - 1].join(", "), names[n - 1]) };
            let reach = if goods.len() > 1 || many(goods[0]) { "reach" } else { "reaches" };
            lines.push((format!("No {names} {reach} the court of {} at {}; {goes}. {w}", self.realms[k].name, self.towns[seat].name), false));
            for d in dearths.iter_mut() { if d.0 == k && goods.contains(&(d.1 as usize)) { d.3 = y; } }
            said += 1;
        }
        self.trade.dearths = dearths;

        // new sources: a good a town sells over more than four links to a market that had no seller of it, once for a
        // town and good, ever, and the farthest first
        // (links, loads, seller, good, buyer, sea)
        let mut far: Vec<(u8, f64, u32, u8, u32, i32)> = h.far.iter().filter(|f| {
            let g = f.1 as usize;
            !matches!(GOODS[g].class, Class::Food | Class::Made) && self.trade.markets[f.0 as usize].far & (1 << g) == 0
                && self.trade.markets[f.2 as usize].way.get(g).is_none_or(|w| w.0 == NONE || y - w.2 > WAY_KEPT)
        }).map(|&(s, g, b, links, sea, loads)| (links, loads, s, g, b, sea)).collect();
        far.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)).then(a.2.cmp(&b.2)).then(a.3.cmp(&b.3)).then(a.4.cmp(&b.4)));
        let mut new = 0;
        for &(_, _, s, g, b, sea) in &far {
            let m = &mut self.trade.markets[s as usize];
            if m.far & (1 << g) != 0 { continue; }
            m.far |= 1 << g;
            let town = m.town;
            if new == NEW_A_YEAR { continue; }
            new += 1;
            let (seller, buyer) = (&self.towns[town], &self.towns[self.trade.markets[b as usize].town]);
            let good = cap(GOODS[g as usize].name);
            lines.push((if sea >= 0 {
                format!("{good} of {} {} {} to the markets of {}.", seller.name, verb(g as usize, "crosses", "cross"), self.sea_named(sea), buyer.name)
            } else {
                match pick(y, town, g as usize, 2) {
                    0 => format!("{good} of {} {} now as far away as {}, in {}.", seller.name, verb(g as usize, "is sold", "are sold"), buyer.name, compass(seller.pos, buyer.pos)),
                    _ => format!("Merchants carry the {} of {} as far as {}, in {}.", GOODS[g as usize].name, seller.name, buyer.name, compass(seller.pos, buyer.pos)),
                }
            }, true));
        }

        // the markets remember the way each town bought each good by this year
        for &(i, g, s, via, sea) in &h.ways {
            let m = &mut self.trade.markets[i as usize];
            if m.way.len() != G { m.way.resize(G, (NONE, NONE, 0)); }
            m.way[g as usize] = (s, via, y);
            if sea { m.by_sea |= 1 << g; } else { m.by_sea &= !(1 << g); }
        }
        for (text, minor) in lines { self.say("trade", text, minor); }
    }

    /// A Legendary piece (or better) bought by `buyer` from the market of realm `from` (a lot, `crafts.rs` `buy_abroad`),
    /// told if no other such sale was told this year: whether it was.
    pub fn cry_item_abroad(&mut self, it: usize, buyer: usize, from: usize) -> bool {
        if self.trade.quiet || self.trade.lots.iter().filter(|l| l.told).count() >= crate::trade::LOT_LINES_A_YEAR { return false; }
        let y = self.year;
        let x = &self.items[it];
        let maker = x.maker;
        // a town of the realm it is in: the maker's or the buyer's home if it lies there, else the seat, else the realm
        let place = |t: usize, k: usize| -> String {
            if t != NONE && self.towns[t].alive && self.towns[t].realm == k { return self.towns[t].name.clone(); }
            let seat = self.capital_of(k);
            if seat != NONE { self.towns[seat].name.clone() } else { self.realms[k].name.clone() }
        };
        let k = self.chars[buyer].realm;
        let forge = place(if maker != NONE { self.chars[maker].home } else { NONE }, from);
        let to = place(self.chars[buyer].home, k);
        let (forge, to) = if forge == to { (self.realms[from].name.clone(), self.realms[k].name.clone()) } else { (forge, to) };
        // a named piece by its name and what it is, another by what it is; armour but a shield is a suit of it; and the
        // enchantments that make it what it is
        let base = x.desc.as_deref().unwrap_or(&x.name).to_lowercase();
        let what = if x.kind == "armor" && !base.ends_with("shield") { format!("a suit of {base}") } else { crate::prose::a(&base) };
        // (as the enchanter's own line names them: "a Grand Flame enchantment"; the same one twice is "two")
        let mut spells: Vec<(String, i64)> = vec![];
        for (e, t) in &x.enchants {
            let s = format!("{t} {e}");
            match spells.iter_mut().find(|x| x.0 == s) { Some(x) => x.1 += 1, None => spells.push((s, 1)) }
        }
        let what = match spells.as_slice() {
            [] => what,
            [(s, 1)] => format!("{what} bearing a {s} enchantment"),
            [(s, n)] => format!("{what} bearing {} {s} enchantments", match n { 2 => "two", 3 => "three", _ => "several" }),
            more => format!("{what} bearing {} enchantments", list(&more.iter().map(|x| x.0.clone()).collect::<Vec<_>>())),
        };
        let thing = match &x.desc { Some(_) => format!("{}, {what}", cap(&x.name)), None => cap(&what) };
        let gold = crate::economy::thousands(x.value);
        let who = self.who(buyer);
        let line = match pick(y, it, buyer, 3) {
            0 => format!("{thing}, forged in {forge}, is sold in {to}."),
            1 => format!("Merchants carry {} from the forges of {forge} to {to}, where {who} buys it for {gold} gold.", lower_first(&thing)),
            _ => format!("{who} of {to} buys {}, forged in {forge}, for {gold} gold.", lower_first(&thing)),
        };
        self.say("trade", line, x.rarity < 5);
        true
    }

    /// A merchant house rises (`crafts.rs` `merchant_houses`): once a house, in its own line. It names the good that
    /// passes through its market for the most gold, and the sea where that market is a port that ships, and where else
    /// the house trades.
    pub fn house_rises(&mut self, h: usize, merchant: usize, t: usize) {
        if self.trade.quiet { return; }
        let y = self.year;
        let house = cap(&self.houses[h].name);
        let town = self.towns[t].name.clone();
        let worth = |m: &crate::trade::Market, g: usize| (m.sold.0[g] + m.bought.0[g]) * m.price.0[g];
        let m = self.market_of(t);
        let good = m.and_then(|m| (0..G).filter(|&g| worth(m, g) > 0.0).max_by(|&a, &b| worth(m, a).total_cmp(&worth(m, b)).then(b.cmp(&a))));
        let place = match (m.is_some_and(|m| m.shipped > 0.0), self.sea_of_town(t)) { (true, Some(s)) => self.sea_named(s), _ => town.clone() };
        let lead = match good {
            Some(g) => match pick(y, h, t, 3) {
                0 => format!("**{house} grows great on the {} of {place}.**", GOODS[g].name),
                1 => format!("**{house} grows rich on the {} trade of {place}.**", trade_word(g)),
                _ => format!("**{house} is master of the {} trade in {town}.**", trade_word(g)),
            },
            None => format!("**{house} grows great on the trade of {town}.**"),
        };
        // the other towns where the house's merchants trade
        let mut towns: Vec<usize> = vec![];
        for &i in &self.living {
            let c = &self.chars[i];
            if !c.alive || c.house != h || c.profession != Some("merchant") || c.home == NONE || c.home == t || !self.towns[c.home].alive { continue; }
            if !towns.contains(&c.home) { towns.push(c.home); }
        }
        let named = place == town || lead.contains("trade in");
        let tail = if towns.is_empty() {
            format!(" Its counting-house is {}, under {}.", if named { "there".to_string() } else { format!("in {town}") }, self.chars[merchant].name)
        } else {
            let names: Vec<String> = towns.iter().map(|&x| self.towns[x].name.clone()).collect();
            format!(" Its factors trade in {} as well.", list(&names))
        };
        self.say("trade", lead + &tail, false);
    }

    /// A league's rise, its embargo and its end (`trade.rs` `leagues_year`), each told once, in the league's own line.
    pub fn cry_league(&mut self, news: LeagueNews) {
        if self.trade.quiet { return; }
        let y = self.year;
        let towns = |s: &State, v: &[usize]| list(&v.iter().map(|&t| s.towns[t].name.clone()).collect::<Vec<_>>());
        let (line, minor) = match news {
            LeagueNews::Rose(li) => {
                let l = &self.trade.leagues[li];
                let (name, sea, ports) = (l.name.clone(), self.sea_named(l.sea), towns(self, &l.members));
                (match pick(y, l.seat, l.members.len(), 3) {
                    0 => format!("**The ports of {sea} bind themselves into {name}.** {ports} will take no toll of each other's ships, and sail in convoy against the pirates."),
                    1 => format!("**{} is sworn at {}.** The merchants of {ports} will pay no toll in each other's harbours and sail {sea} together.", cap(&name), self.towns[l.seat].name),
                    _ => format!("**{ports} swear {name}:** no toll between them, and convoys on {sea}."),
                }, false)
            }
            LeagueNews::Shut(li, loan, out) => {
                let l = &self.trade.leagues[li];
                let (name, realm, sea) = (cap(&l.name), self.realms[l.grudge].name.clone(), self.sea_named(l.sea));
                let why = if loan { "whose crown has seized its merchants' gold".to_string() } else { "which has walled its markets with a tenth on all that enters".to_string() };
                let put = if out.is_empty() { String::new() } else { format!(" {} {} put out of the league.", towns(self, &out), if out.len() == 1 { "is" } else { "are" }) };
                (format!("**{name} shuts the harbours of {realm}**, {why}: no ship of the league will put in on {sea} for {}.{put}", crate::prose::count_words(GRUDGE_YEARS, "year")), false)
            }
            LeagueNews::Ended(li, why) => {
                let l = &self.trade.leagues[li];
                let name = cap(&l.name);
                let cause = match why {
                    Parting::Fell(t) if !self.towns[t].alive => format!("{} has fallen", self.towns[t].name),
                    Parting::Fell(t) => format!("{} no longer trades on {}", self.towns[t].name, self.sea_named(l.sea)),
                    Parting::War(a, b) => format!("{} and {} are at war", self.realms[a].name, self.realms[b].name),
                    Parting::Out(k) => format!("the ports of {} are put out of it", self.realms[k].name),
                    Parting::Away => format!("the trade of {} has gone elsewhere", self.sea_named(l.sea)),
                };
                (format!("**{name} breaks apart:** {cause}, and too few ports are left to keep it."), false)
            }
        };
        self.say("trade", line, minor);
    }

    /// What a new war between two realms cuts of last year's busiest lanes, as a sentence to close the war's entry
    /// (empty when it cuts none): a lane is cut when a road on it joins a town of one to a town of the other.
    pub fn roads_cut(&self, a: usize, b: usize) -> String {
        let cut = |x: usize, z: usize| x != NONE && z != NONE && { let (p, q) = (self.towns[x].realm, self.towns[z].realm); (p == a && q == b) || (p == b && q == a) };
        self.lanes_cut(&cut, false)
    }

    /// The same for a realm whose ports are blockaded: a lane is cut when it puts to sea from one of its ports or lands at one.
    pub fn sea_cut(&self, k: usize) -> String {
        let cut = |x: usize, z: usize| (x == NONE) != (z == NONE) && self.towns[if x == NONE { z } else { x }].realm == k;
        self.lanes_cut(&cut, true)
    }

    pub(crate) fn lanes_cut(&self, cut: &dyn Fn(usize, usize) -> bool, by_sea: bool) -> String {
        let alive = |t: usize| self.towns.get(t).is_some_and(|t| t.alive);
        let hit: Vec<&crate::trade::Lane> = self.trade.lanes.iter().filter(|l| alive(l.from) && alive(l.to) && l.way.windows(2).any(|w| cut(w[0], w[1]))).collect();
        let Some(l) = hit.first() else { return String::new() };
        let more = if hit.len() > 1 { format!(", and {} with it", count_words(hit.len() as i64 - 1, "other")) } else { String::new() };
        let (good, from, to) = (GOODS[l.good as usize].name, &self.towns[l.from].name, &self.towns[l.to].name);
        if by_sea { format!(" {} from {from} no longer {} by sea to {to}{more}.", cap(good), verb(l.good as usize, "comes", "come")) }
        else { format!(" The road that brought {good} from {from} to {to} is cut{more}.") }
    }
}
