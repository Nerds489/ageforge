//! The land's year (economy.py and the labour half of markets.py): the harvest, grain moved within a realm, eating
//! and storing, famine and flight, then work, skill, income, the classes and their poverty, and new towns.
//!
//! Systems that later slices bring (culture innovations, buildings, masters, trade, garrisons, monsters' threat,
//! the bound dead, occupation) enter here at their year-0 values: none yet.

use crate::goods::{good_of, FISH, GOODS, GRAIN, MEAT};
use crate::people::{Town, NONE};
use crate::state::State;
use crate::tables::*;
use crate::trade::{grain_on_offer, Reads, BOUGHT_MOST};

const VITAL: [(f64, f64); 4] = [(0.040, 0.035), (0.014, 0.010), (0.022, 0.018), (0.050, 0.043)];
// ---- settlement (rules of the land and its towns) ----
/// What a food point of land feeds in a year, before seed, beasts and losses.
const YIELD: f64 = 18.0;
/// A harvest needs hands: the most a town reaps, per head, however wide its land. The rest lies fallow.
const PLENTY: f64 = 1.15;
/// Fertility by what is eaten per head: none of the plenty bonus at `LEAN`, all of it `LEAN_SPAN` above (bounded 0.3 to `FERTILE`).
const LEAN: f64 = 0.61;
const LEAN_SPAN: f64 = 0.3;
const FERTILE: f64 = 1.4;
/// Deaths rise by `HUNGER` times the share of need that is missing under `WANT`, up to `HUNGER_MOST` missing.
const HUNGER: f64 = 3.0;
const WANT: f64 = 1.06;
const HUNGER_MOST: f64 = 0.2;
/// A shortfall up to `BELT` of need is borne without famine; of what is short beyond it, `FAMINE` die. It was a tenth
/// while granaries held up to a year (rules 24): with stores of the record's size a sixth short is met by eating worse
/// (pulses, fodder grain, the seed corn), and famine came with a quarter to a half short or with bad years in a row.
const BELT: f64 = 0.15;
const FAMINE: f64 = 0.15;
/// The urban graveyard: deaths rise by `GRAVEYARD` for each e-fold of a town's size past `GRAVEYARD_FROM`.
const GRAVEYARD: f64 = 0.3;
const GRAVEYARD_FROM: f64 = 2000.0;
/// The seat's grain: the share of each harvest a realm's towns owe its seat, and how much the seat calls for (its need and a margin to store).
pub const SEAT_SHARE: f64 = 0.15;
const SEAT_STORE: f64 = 1.05;
/// The road to the seat: the share of a realm's people who take it each year while the seat has bread to give.
const SEAT_ROAD: f64 = 0.01;
/// The grain market: the greatest town of a landmass, once it is a town of `MARKET_MIN`, buys up to `MARKET_SHARE` of what the
/// other towns there have to spare after their own need.
const MARKET_SHARE: f64 = 0.5;
const MARKET_MIN: f64 = 3000.0;
/// How much of its store a granary keeps over the year for each share of its town's want of salt met above the mean
/// town's, and loses below it (rules 15). The mean town keeps what every town kept before: 0.95, less the wet.
pub const SALT_KEEP: f64 = 0.03;
/// What a town's supply of timber and stone, above or below the mean town's (by people), adds to how fast it builds
/// houses (rules 15), on top of whether its realm holds them at all (1 if it does, 0.6 if not).
pub const BUILD_SUPPLY: f64 = 0.4;
/// The young go where the bread is: the most of a town who leave in a year, the supply per head at which only a fifth of them still go,
/// how much better supplied a town must be to draw them, and how far they go (cells).
const FLIGHT: f64 = 0.03;
const FLIGHT_AT: f64 = 1.2;
const FLIGHT_GAP: f64 = 0.1;
const FLIGHT_REACH: f64 = 25.0;
/// Settlers go out when the land could give less than `HIVE_AT` per head on it, from a town of at least `HIVE_MIN` of its people's
/// `SETTLE_AT`; `SETTLERS` of those on the land go, to open land within `SETTLE_REACH` cells and no nearer than `SPACING` to any town.
const HIVE_AT: f64 = 1.3;
const HIVE_MIN: f64 = 0.3;
const SETTLERS: f64 = 0.2;
const SETTLE_REACH: f64 = 14.0;
const SPACING: f64 = 5.0;
/// The homelands: how many times a seat sends villages out before the first year, and the least town that does.
const HOME_ROUNDS: usize = 3;
const HOME_MIN: f64 = 500.0;
/// The first seats, by people: how many times the old draw of 120 to 260 a seat holds before its villages go out.
pub const SEAT_PEOPLE: [f64; 4] = [20.0, 1.5, 6.0, 10.0];
/// The town's granary (rules 24): it holds at most `GRANARY_YEARS` of its need, and keeps `GRANARY_KEEP` of its store
/// over the year (with `SALT_KEEP` and the wet). Three months is the most any store of the record held (Holland's
/// city stocks were two weeks to two months of bread), and grain in store lost a tenth to a fifth a year. A fed town
/// puts by the share of its gap to the cap that its surplus is of the cap, so a store fills fast when it is low and
/// slowly when it is nearly full: the median town eats 6% to 8% past its need a year, and with every surplus put by
/// half the towns sat at any cap of a few months. It was a year, kept at 0.95, with every surplus put by, before
/// rules 24.
pub const GRANARY_YEARS: f64 = 0.25;
pub const GRANARY_KEEP: f64 = 0.85;
/// Merchants' stores (rules 24, `Town::merchant_grain`): they buy only what the town ate past its need that its own
/// granary had no room for (the glut after a full harvest, lost before rules 24), up to `MERCHANT_CAP` of its need,
/// and keep `MERCHANT_KEEP` of it a year. The record's carryover from one harvest to the next was about 2% of a
/// harvest, and below 5%; the rest of the quarter it cost to hold grain a year (the barn and the interest) is paid
/// within the town, which is why they buy only grain that would otherwise be lost. They sell into their own town
/// what it lacks after its granary, and offer the rest on the market with the town's own spare grain.
pub const MERCHANT_CAP: f64 = 0.05;
pub const MERCHANT_KEEP: f64 = 0.85;
/// The crown's granary at its seat (rules 24, `Realm::public_grain`): it buys from the seat's glut, after the seat's
/// granary and before its merchants, up to `PUBLIC_YEARS` of the seat's need (a month: Haarlem's), at the seat's grain
/// price while its gold covers it; it keeps `PUBLIC_KEEP` a year (rotated, so fresher than a household's); and in a dear
/// year, when the seat lacks bread after its granary, it sells the seat what it lacks at the usual price less
/// `PUBLIC_DISCOUNT`. Both are booked in `State.books`.
pub const PUBLIC_YEARS: f64 = 1.0 / 12.0;
pub const PUBLIC_KEEP: f64 = 0.9;
pub const PUBLIC_DISCOUNT: f64 = 0.1;
// work: farm mine craft trade clergy service arcane
const VALUE: [f64; 7] = [1.0, 2.0, 2.2, 2.6, 0.6, 0.9, 3.2];
const IDLE_VALUE: f64 = 0.25;
const UNIT: f64 = 0.0075;
const WORKING: f64 = 0.55;
const PEOPLE_SKILL: [[f64; 7]; 4] = [
    [0.45, 0.35, 0.40, 0.50, 0.45, 0.45, 0.40],
    [0.40, 0.25, 0.55, 0.40, 0.55, 0.40, 0.70],
    [0.30, 0.60, 0.60, 0.45, 0.40, 0.35, 0.45],
    [0.35, 0.40, 0.30, 0.25, 0.30, 0.30, 0.30],
];
const MINERAL: [&str; 11] = ["stone", "copper", "iron", "gold", "silver", "gems", "brightsilver", "adamantine ore", "salt",
                             "dragonbone fossils", "mana crystals"];
const MATERIAL: [&str; 10] = ["iron", "copper", "timber", "brightsilver", "adamantine ore", "ancient wood", "furs", "silk",
                              "ivory", "amber"];
const SUBSIST: f64 = 0.0030;
// farm mine craft trade clergy service arcane
const INNOV_SKILL: [(&str, [f64; 7]); 17] = [
    ("Hunting Grounds", [0.03, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]), ("Ironworking", [0.0, 0.05, 0.05, 0.0, 0.0, 0.0, 0.0]),
    ("Two-Field Rotation", [0.06, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]), ("Coinage", [0.0, 0.0, 0.0, 0.06, 0.0, 0.05, 0.0]),
    ("Monastery Schools", [0.03; 7]), ("Steel Forging", [0.0, 0.0, 0.07, 0.0, 0.0, 0.0, 0.0]),
    ("Sea Charts", [0.0, 0.0, 0.0, 0.04, 0.0, 0.0, 0.0]), ("Three-Field Rotation", [0.07, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Guild Charters", [0.0, 0.0, 0.10, 0.06, 0.0, 0.0, 0.0]), ("Universities", [0.05; 7]),
    ("Silversteel Craft", [0.0, 0.05, 0.05, 0.0, 0.0, 0.0, 0.0]), ("Heavy Plough", [0.08, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Banking Houses", [0.0, 0.0, 0.0, 0.10, 0.0, 0.0, 0.0]), ("Printed Sagas", [0.0, 0.0, 0.0, 0.03, 0.04, 0.0, 0.0]),
    ("Adamant Forging", [0.0, 0.0, 0.05, 0.0, 0.0, 0.0, 0.0]), ("Royal Chancery", [0.0, 0.0, 0.0, 0.0, 0.0, 0.05, 0.0]),
    ("Bureaucracy", [0.0, 0.0, 0.0, 0.0, 0.0, 0.05, 0.0]),
];
const SAVE: [f64; 3] = [0.02, 0.12, 0.2];
const SIGMA: [f64; 3] = [0.5, 0.6, 0.8];
const TAX_SHARE: [f64; 3] = [0.8, 1.0, 0.4];

fn rent(gov: &str) -> f64 {
    match gov { "tribal" => 0.15, "clan" => 0.2, "feudal" => 0.4, "republic" => 0.3, "theocracy" => 0.35, _ => 0.3 }
}

/// The error function (Numerical Recipes' erfc approximation, accurate to about 1e-7).
fn erf(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.5 * x.abs());
    let y = 1.0 - t * (-x * x - 1.26551223 + t * (1.00002368 + t * (0.37409196 + t * (0.09678418 + t * (-0.18628806
        + t * (0.27886807 + t * (-1.13520398 + t * (1.48851587 + t * (-0.82215223 + t * 0.17087277))))))))).exp();
    if x >= 0.0 { y } else { -y }
}

pub fn poor_share(line: f64, mean: f64, sigma: f64) -> f64 {
    if mean.is_nan() || mean <= 0.0 { return 1.0; }
    let z = ((line / mean).ln() + sigma * sigma / 2.0) / sigma;
    if z.is_nan() { return 1.0; }
    0.5 * (1.0 + erf(z / std::f64::consts::SQRT_2))
}

impl State {
    /// The year for every town's land: harvest, grain, people, then work and its fruits (world.economy).
    pub fn land_year(&mut self) {
        let n = self.towns.len();
        let (mut food, mut wealth, mut mana, mut cells) = (vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0usize; n]);
        let mut res_count: Vec<Vec<(usize, u32)>> = vec![vec![]; n];
        for i in 0..self.map.h * self.map.w {
            let o = self.owner.v[i];
            if o < 0 { continue; }
            let o = o as usize;
            let cu = self.towns[o].culture;
            let t = self.map.terrain.v[i] as usize;
            food[o] += FOOD[cu][t];
            wealth[o] += WEALTH[cu][t];
            mana[o] += self.map.mana.v[i];
            cells[o] += 1;
            let r = self.res_grid.v[i];
            if r >= 0 {
                match res_count[o].iter_mut().find(|x| x.0 == r as usize) { Some(x) => x.1 += 1, None => res_count[o].push((r as usize, 1)) }
            }
        }
        self.town_year(&food, &mana, &cells, &res_count);
        self.labour_year(&wealth, &res_count);
    }

    fn town_year(&mut self, food: &[f64], mana: &[f64], cells: &[usize], res: &[Vec<(usize, u32)>]) {
        let live: Vec<usize> = (0..self.towns.len()).filter(|&i| self.towns[i].alive).collect();
        // 1. the harvest
        let food_tech: Vec<f64> = self.cultures.iter().map(|c| c.total("food")).collect();
        let rest_bonus: Vec<f64> = self.cultures.iter().map(|c| 0.006 * c.innovations.contains("Two-Field Rotation") as u8 as f64
            + 0.01 * c.innovations.contains("Three-Field Rotation") as u8 as f64 + 0.004 * c.innovations.contains("Hunting Grounds") as u8 as f64).collect();
        let y = self.year;
        let food_mod: Vec<f64> = self.realms.iter().map(|k| k.modv("food", y)).collect();
        let mut seed = vec![1.0; self.realms.len()];
        for c in self.living.iter().map(|&i| &self.chars[i]).filter(|c| c.alive && c.hero) { if c.items.iter().any(|&i| self.items[i].special == Some("food")) && c.realm < seed.len() { seed[c.realm] = 1.2; } }
        let god: Vec<Option<f64>> = (0..self.realms.len()).map(|k| self.god_harvest.iter().find(|g| g.0 == k && g.2 >= y).map(|g| g.1)).collect();
        let tiers: Vec<f64> = self.realms.iter().map(|k| k.realm_tier as f64).collect();
        let learning = self.learning_in();
        // grains reaped for each grain sown: about three in tribal fields, four to five once fields are rotated
        let yield_ratio: Vec<f64> = self.cultures.iter().map(|c| 3.0 + 0.6 * c.innovations.contains("Two-Field Rotation") as u8 as f64
            + 1.0 * c.innovations.contains("Three-Field Rotation") as u8 as f64).collect();
        for &i in &live {
            let realm_tier = tiers[self.towns[i].realm];
            let s = &mut self.towns[i];
            s.cells = cells[i];
            s.magic = MAGIC[s.culture] * (mana[i] / 5.0).min(1.0) * (1.0 + 0.1 * realm_tier);
            let rf = (0.05 * res[i].iter().filter(|x| RESOURCES[x.0].effect == "food").map(|x| x.1 as f64).sum::<f64>()).min(0.4);
            s.res_food = rf;
            s.bullion = res[i].iter().map(|x| x.1 as f64 * match RESOURCES[x.0].name { "gold" => 0.6, "silver" => 0.25, _ => 0.0 }).sum();
            let tech = 1.0 + food_tech[s.culture];
            let magic = 1.0 + 0.15 * s.magic + 0.01 * realm_tier;
            let base = food[i] * YIELD;
            // soil: worn by too many mouths, rested by fallow (climate.soil_year)
            let press = s.pop / (base * tech).max(1.0);
            let wear = 0.008 * (press - 0.6).max(0.0);
            let rest = 0.01 + rest_bonus[s.culture];
            s.soil = (s.soil - wear + rest * (1.05 - s.soil)).clamp(0.5, 1.1);
            let harvest = self.climate.at(&self.climate.harvest, s.pos);
            let occupied = if s.occupied_by != NONE { 0.6 } else { 1.0 };
            let mut prod = base * s.soil * harvest * tech * magic * food_mod[s.realm] * seed[s.realm] * s.curse_mult * (1.0 + s.game) * (1.0 + rf) * occupied;
            if let Some(g) = god[s.realm] { prod *= g; }
            prod *= 0.55 + 0.45 * s.farm_fill.min(1.0);
            // not all of a harvest is eaten: next year's seed goes back into the ground, the plough-oxen and the
            // herds eat their share, and rats, mould and weather take more in the field and the barn
            // agronomy raises the yield; astronomy's calendar times the sowing (works.rs)
            let lr = learning[i];
            prod *= (1.0 - 1.0 / (yield_ratio[s.culture] + 0.3 * lr[1])) * 0.85 * (1.0 + 0.02 * lr[2]);
            // a harvest needs hands: a town reaps what its people can work, eat, store and owe, and the land beyond
            // that lies fallow
            s.land_food = prod;
            prod = prod.min(PLENTY * s.pop.max(1.0));
            s.food_prod = prod;
            s.food = prod;
        }
        // 2. the seat's grain: a realm's towns on the seat's own landmass send it grain, as much as the seat lacks and
        // never more than `SEAT_SHARE` of a harvest. It is what lets a seat grow past the land it farms.
        for &i in &live { self.towns[i].seat_grain = 0.0; }
        for k in 0..self.realms.len() {
            let cap = self.capital_of(k);
            if cap == NONE || !self.towns[cap].alive { continue; }
            let want = SEAT_STORE * self.towns[cap].pop - self.towns[cap].food;
            if want <= 0.0 { continue; }
            let land = self.towns[cap].landmass;
            let givers: Vec<usize> = self.alive_towns_of(k).into_iter().filter(|&t| t != cap && self.towns[t].landmass == land).collect();
            let due: f64 = givers.iter().map(|&t| SEAT_SHARE * self.towns[t].food).sum();
            if due <= 0.0 { continue; }
            let take = want.min(due);
            for &t in &givers { self.towns[t].food -= take * SEAT_SHARE * self.towns[t].food / due; }
            self.towns[cap].food += take;
            self.towns[cap].seat_grain = take;
        }
        // the grain market: what towns have to spare goes to the greatest town of their landmass, whoever rules it. It
        // is what makes one town of a country a city: a seat lives on its realm, a market on everyone's surplus. What
        // it took from each town is kept for the markets' books (below)
        // (the gods' hand: a town whose roads they have shut neither sends grain to the market nor takes it in, and no
        // grain passes between two realms they forbid to trade)
        let mut grain_market: Vec<(usize, usize, f64)> = vec![];
        let (banned, y) = (self.embargoes(), self.year);
        let shut = |t: usize| self.trade.closed.iter().any(|c| c.0 == t && c.1 >= y);
        for m in self.great_markets(&live) {
            let want = SEAT_STORE * self.towns[m].pop - self.towns[m].food;
            if want <= 0.0 || shut(m) { continue; }
            let (land, km) = (self.towns[m].landmass, self.towns[m].realm);
            let open = |t: usize| !shut(t) && { let k = self.towns[t].realm; banned.is_empty() || banned.binary_search(&(k.min(km), k.max(km))).is_err() };
            let sellers: Vec<(usize, f64)> = live.iter().copied().filter(|&t| t != m && self.towns[t].landmass == land && self.towns[t].food > self.towns[t].pop && open(t))
                .map(|t| (t, MARKET_SHARE * (self.towns[t].food - self.towns[t].pop))).collect();
            let on_offer: f64 = sellers.iter().map(|x| x.1).sum();
            if on_offer <= 0.0 { continue; }
            let take = want.min(on_offer);
            for &(t, v) in &sellers { self.towns[t].food -= take * v / on_offer; grain_market.push((t, m, take * v / on_offer)); }
            self.towns[m].food += take;
            self.towns[m].seat_grain += take;
        }
        // the stores sell in a dear year: merchants into their own town, the crown into its seat, what each lacks after
        // its own granary (rules 24)
        self.stores_sell(&live);
        // 3. grain moves from plenty to want, inside a realm and over land, as far as its carts and clerks reach
        let mut groups: Vec<((usize, i32), Vec<usize>)> = Vec::new();
        for &i in &live {
            let key = (self.towns[i].realm, self.towns[i].landmass);
            match groups.iter_mut().find(|g| g.0 == key) { Some(g) => g.1.push(i), None => groups.push((key, vec![i])) }
        }
        for (key, towns) in &groups {
            if towns.len() < 2 { continue; }
            let inn = &self.cultures[self.realms[key.0].people].innovations;
            let reach = (0.15 + 0.2 * inn.contains("Coinage") as u8 as f64 + 0.15 * inn.contains("Royal Chancery") as u8 as f64
                         + 0.1 * inn.contains("Bureaucracy") as u8 as f64).min(0.6);
            let spare: Vec<(usize, f64)> = towns.iter().filter(|&&t| self.towns[t].food > self.towns[t].pop)
                .map(|&t| (t, self.towns[t].food - self.towns[t].pop)).collect();
            let want: Vec<(usize, f64)> = towns.iter().map(|&t| {
                let s = &self.towns[t];
                (t, s.pop - s.food - s.granary.unwrap_or(0.0))
            }).filter(|x| x.1 > 0.0).collect();
            if spare.is_empty() || want.is_empty() { continue; }
            let have = spare.iter().map(|x| x.1).sum::<f64>() * reach;
            let need: f64 = want.iter().map(|x| x.1).sum();
            let moved = have.min(need);
            if moved <= 0.0 { continue; }
            for &(t, v) in &spare { self.towns[t].food -= moved * v / (have / reach); }
            for &(t, w) in &want { self.towns[t].food += moved * w / need; }
            self.grain_moved += moved;
        }
        // the markets' year (`trade`): it reads what the towns hold now, after the carts and before they eat. What it
        // bought of the foods is eaten now (4); what it sold is paid out later in the year (`trade_year`,
        // `specialists_year`, the fleets)
        { let t = std::time::Instant::now(); self.goods_year(res); self.sub_tick("land: markets", t); }
        // 4. bought food: what a town's market bought of grain, fish and meat this year is on its table, up to
        // `BOUGHT_MOST` of its need, and what a town's market sold of them has left its own. A load of food is a mouth
        // fed for a year, as `food` is counted, so a load is one of `food`. A market asleep bought nothing this year.
        // Of the grain it sold, its merchants' share is what they offered over all the grain it offered (rules 24): that
        // leaves their store, and the rest its table
        for &i in &live { self.towns[i].fed = 0.0; }
        if !self.trade.asleep {
            for m in &self.trade.markets {
                let s = &mut self.towns[m.town];
                let (own, merchants) = grain_on_offer(s);
                let theirs = if merchants > 0.0 { (m.sold.0[GRAIN] * merchants / (own + merchants)).min(s.merchant_grain) } else { 0.0 };
                s.merchant_grain -= theirs;
                self.store_books[0][1] += theirs;
                let (bought, sold) = (m.bought.0[GRAIN] + m.bought.0[FISH] + m.bought.0[MEAT], m.sold.0[GRAIN] + m.sold.0[FISH] + m.sold.0[MEAT] - theirs);
                s.fed = bought.min(BOUGHT_MOST * s.pop.max(0.0));
                s.food = (s.food + s.fed - sold).max(0.0);
            }
        }
        // what the town's deposits sold for to other towns this year, at its own price: its mines', quarries', vineyards'
        // and hunters' wealth, which the crown takes its royalties of (`money_year`). A market asleep sold nothing.
        for &i in &live { self.towns[i].res_wealth = 0.0; }
        if !self.trade.asleep {
            for m in &self.trade.markets {
                let dug = res[m.town].iter().filter_map(|x| good_of(RESOURCES[x.0].name)).map(|g| m.sold.0[g] * m.price.0[g]).sum::<f64>();
                self.towns[m.town].res_wealth = dug;
            }
        }
        // the great markets' grain is written into the books after it, so none of it is eaten twice
        self.grain_market_books(&grain_market);
        // 5. eat, store, and count the cost. Salt keeps the granary: a town supplied with more of it than the mean
        // town (by people) loses less of its store in the year, and one with less loses more. What a fed town ate past
        // its need that its granary had no room for is its glut, for the crown and the merchants (`stores_year`)
        let salted = self.above_mean(&live, Reads::Salt, true);
        let mut famine_towns = Vec::new();
        let (mut glut, mut needs) = (vec![0.0; self.towns.len()], vec![0.0; self.towns.len()]);
        for (&i, salted) in live.iter().zip(salted) {
            let rain = self.climate.at(&self.climate.p, self.towns[i].pos);
            let growth = self.realms[self.towns[i].realm].growth_mult;
            let noise = self.rng.normal(0.0, 0.005);
            let s = &mut self.towns[i];
            let (eat, need) = (s.food, s.pop);
            let mut g = s.granary.unwrap_or(need * GRANARY_YEARS);
            g *= (GRANARY_KEEP + SALT_KEEP * salted) * (1.0 - 0.08 * (rain - 1.1).max(0.0));
            needs[i] = need;
            // what the year would have been without the food bought in, for the count of famines it eased or kept away
            let unfed = if s.fed > 0.0 { (need - (eat - s.fed) - g.min(need - eat + s.fed)) / need.max(1.0) - BELT } else { 0.0 };
            let mut short;
            // what is eaten: the harvest, and in a lean year the granary's grain with it
            let mut ate = eat;
            if eat >= need {
                // the granary closes the share of its gap to the cap that the year's surplus is of the cap, all of it
                // in a year that spares the cap or more: a household with little in store puts by most of a good
                // year's spare, one nearly full little, since every measure held costs the same to keep
                let (most, spare) = (need * GRANARY_YEARS, eat - need);
                let put = (most - g).max(0.0) * (spare / most.max(1e-9)).min(1.0);
                glut[i] = spare - put;
                g = g.min(most) + put;
                short = 0.0;
            } else {
                let draw = g.min(need - eat);
                g -= draw;
                ate = eat + draw;
                // a lean year is borne: belts are drawn in, and the weak die of it (below); past that it is famine
                short = ((need - eat - draw) / need.max(1.0) - BELT).max(0.0);
            }
            if unfed > 0.0 { self.fed_famines[if short > 0.0 { 0 } else { 1 }] += 1; }
            short *= 1.0 - (15.0 * s.arcane).min(0.25);
            s.granary = Some(g);
            s.famine = short;
            let (mut b, mut d) = VITAL[s.culture];
            let ratio = ate / need.max(1.0);
            // fertility follows what is eaten (after seed and losses): a fed household has its children, a lean one fewer
            b *= ((ratio - LEAN) / LEAN_SPAN).clamp(0.3, FERTILE);
            // the crowded marry late, sicken and die young: fever, filth and bad water in packed streets
            let crowd = s.crowded.min(1.0);
            b /= 1.0 + 0.6 * crowd;
            d *= 1.0 + 1.0 * crowd;
            // a lean diet kills slowly, long before outright famine: the weak, the old and the infants first
            d *= 1.0 + HUNGER * (WANT - ratio).clamp(0.0, HUNGER_MOST);
            // the urban graveyard: a great town buries more than it christens, and lives on those who come to it
            d *= 1.0 + GRAVEYARD * (s.pop / GRAVEYARD_FROM).ln().max(0.0);
            // physicians who have read the canon of healing save some (works.rs)
            d *= 1.0 - 0.04 * learning[i][0];
            s.pop += s.pop * (b - d) * growth * s.lord_mod;
            s.hunger_dead = 0.0;
            if short > 0.0 {
                let dead = s.pop * short * FAMINE;
                s.pop -= dead;
                s.hunger_dead = dead;
                famine_towns.push(i);
            }
            s.pop *= 1.0 + noise;
            s.pop = s.pop.max(1.0);
        }
        self.stores_year(&live, &glut, &needs);
        self.famine_news(&famine_towns);
        self.migrate(&famine_towns);
        self.crowd_flight(&live);
        self.land_flight(&live);
    }

    /// The stores sell in a dear year (rules 24), before the realm's carts and the markets: each town's merchants sell
    /// it what it lacks after its harvest, its dues and its granary, and each crown's granary then sells its seat what
    /// the seat still lacks, at the seat's usual grain price less `PUBLIC_DISCOUNT`, paid out of the seat's coin as far
    /// as it holds any (a seat without coin is given it).
    fn stores_sell(&mut self, live: &[usize]) {
        let lack = |s: &Town| (s.pop - s.food - s.granary.unwrap_or(0.0)).max(0.0);
        for &i in live {
            let s = &mut self.towns[i];
            let x = s.merchant_grain.min(lack(s));
            if x <= 0.0 { continue; }
            s.food += x;
            s.merchant_grain -= x;
            self.store_books[0][1] += x;
        }
        for k in 0..self.realms.len() {
            if self.realms[k].extinct || self.realms[k].public_grain <= 0.0 { continue; }
            let cap = self.capital_of(k);
            if cap == NONE || !self.towns[cap].alive { continue; }
            let x = self.realms[k].public_grain.min(lack(&self.towns[cap]));
            if x <= 0.0 { continue; }
            let price = self.market_of(cap).map(|m| m.norm.0[GRAIN]).filter(|&p| p > 0.0).unwrap_or(GOODS[GRAIN].base) * (1.0 - PUBLIC_DISCOUNT);
            self.towns[cap].food += x;
            self.realms[k].public_grain -= x;
            self.store_books[1][1] += x;
            if let Some(c) = self.towns[cap].coin {
                let pay = (x * price).min(c.max(0.0));
                if pay > 0.0 {
                    self.towns[cap].coin = Some(c - pay);
                    self.realms[k].gold += pay;
                    self.books.push((k, "granary sold", pay, String::new(), NONE));
                }
            }
        }
    }

    /// The stores at the year's end (rules 24): a fallen town's merchant grain and an ended realm's granary are dropped;
    /// every store loses what rots in it; each crown buys at its seat from the seat's glut, as its gold allows, up to
    /// `PUBLIC_YEARS` of the seat's need; then each town's merchants buy from what glut is left, up to `MERCHANT_CAP` of
    /// its need. `glut` and `need` are by town, from the year's eating. Every move is in `State::store_books`.
    fn stores_year(&mut self, live: &[usize], glut: &[f64], need: &[f64]) {
        let books = &mut self.store_books;
        for s in self.towns.iter_mut().filter(|s| !s.alive && s.merchant_grain != 0.0) { books[0][3] += s.merchant_grain; s.merchant_grain = 0.0; }
        for k in self.realms.iter_mut().filter(|k| k.extinct && k.public_grain != 0.0) { books[1][3] += k.public_grain; k.public_grain = 0.0; }
        for &i in live {
            let m = &mut self.towns[i].merchant_grain;
            let gone = *m * (1.0 - MERCHANT_KEEP);
            *m -= gone;
            books[0][2] += gone;
        }
        for k in self.realms.iter_mut().filter(|k| !k.extinct) {
            let gone = k.public_grain * (1.0 - PUBLIC_KEEP);
            k.public_grain -= gone;
            books[1][2] += gone;
        }
        let mut glut = glut.to_vec();
        for k in 0..self.realms.len() {
            if !self.active(k) { continue; }
            let cap = self.capital_of(k);
            if cap == NONE || !self.towns[cap].alive || glut[cap] <= 0.0 { continue; }
            let price = self.market_of(cap).map(|m| m.price.0[GRAIN]).filter(|&p| p > 0.0).unwrap_or(GOODS[GRAIN].base);
            let x = (PUBLIC_YEARS * need[cap] - self.realms[k].public_grain).min(glut[cap]).min(self.realms[k].gold / price);
            if x <= 0.0 { continue; }
            let pay = x * price;
            self.realms[k].gold -= pay;
            self.realms[k].public_grain += x;
            self.store_books[1][0] += x;
            glut[cap] -= x;
            self.books.push((k, "granary bought", -pay, String::new(), NONE));
            if let Some(c) = self.towns[cap].coin { self.towns[cap].coin = Some(c + pay); }
        }
        for &i in live {
            let s = &mut self.towns[i];
            let x = (MERCHANT_CAP * need[i] - s.merchant_grain).min(glut[i]);
            if x <= 0.0 { continue; }
            s.merchant_grain += x;
            self.store_books[0][0] += x;
        }
    }

    fn famine_news(&mut self, towns: &[usize]) {
        let dead: f64 = towns.iter().map(|&t| self.towns[t].hunger_dead).sum();
        if towns.is_empty() || dead < 1000.0 { return; }
        let worst = *towns.iter().max_by(|&&a, &&b| self.towns[a].famine.total_cmp(&self.towns[b].famine)).unwrap();
        let mut lands: Vec<i32> = towns.iter().map(|&t| self.towns[t].landmass).collect();
        lands.sort();
        lands.dedup();
        let names: Vec<String> = lands.iter().map(|&l| if l >= 0 { self.map.lands[l as usize].name.clone() } else { "the open sea".into() }).collect();
        let lead = if dead > 3000.0 { "**Famine.** " } else { "" };
        let grain = self.famine_grain(towns, worst);
        // "go hungry and some" is the phrase tools/reference_check.py counts famines by, so it stands for one town as for many
        let text = format!("{lead}The harvest fails across {}; the people of {} go hungry and some {} starve, worst in {}{grain}.",
                           names.join(", "), crate::prose::count(towns.len() as i64, "town"), thousands(dead), self.towns[worst].name);
        self.say("economy", text, dead < 3000.0);
        self.famines.push((self.year, towns.len(), dead));
    }

    /// The clauses a famine's line ends with: what came to the worst town or why none did, and where the food the
    /// other hungry towns bought came from.
    ///
    /// The worst town bought what it could from a seller, or none came to it because a road to a town with food to
    /// spare was shut by war, a siege shut it in or a blockade shut its harbour. Then the hungry town that ate the most
    /// bought food names its seller. Where none of them ate any and the worst sent for some, no town in reach had
    /// any to spare; where it sent for none, nothing is said.
    fn famine_grain(&self, towns: &[usize], worst: usize) -> String {
        let fed = towns.iter().copied().filter(|&t| self.towns[t].fed > 0.0)
            .max_by(|&a, &b| self.towns[a].fed.total_cmp(&self.towns[b].fed).then(b.cmp(&a)));
        if fed == Some(worst) { return self.bought_from(worst).map(|(g, from)| format!(", which bought what {g} it could from {from}")).unwrap_or_default(); }
        let mut out = self.none_came(worst).unwrap_or_default();
        match fed.and_then(|t| self.bought_from(t).map(|x| (t, x))) {
            Some((t, (g, from))) => out.push_str(&format!("; {} bought what {g} it could from {from}", self.towns[t].name)),
            None if out.is_empty() && self.market_of(worst).is_some_and(|m| [GRAIN, FISH, MEAT].iter().any(|&g| m.supply.0[g] < 1.0)) => out.push_str("; no town in reach had grain to spare"),
            None => {}
        }
        out
    }

    /// The food a town bought most of this year, and the seller it came from (with "over the sea" where the seller is on
    /// another landmass).
    fn bought_from(&self, t: usize) -> Option<(&'static str, String)> {
        let m = self.market_of(t)?;
        let g = [GRAIN, FISH, MEAT].into_iter().max_by(|&a, &b| m.bought.0[a].total_cmp(&m.bought.0[b]).then(b.cmp(&a)))?;
        let from = m.from.get(g).copied().filter(|&f| f < self.towns.len())?;
        let sea = if self.towns[from].landmass != self.towns[t].landmass { " over the sea" } else { "" };
        Some((crate::goods::GOODS[g].name, format!("{}{sea}", self.towns[from].name)))
    }

    /// Why no food came to a hungry town that sent for some: a road to a town with food to spare shut by war (the
    /// town beyond with the most over its own need is named), a siege about it, or a blockade of its realm's harbours.
    fn none_came(&self, t: usize) -> Option<String> {
        use crate::trade::Way;
        let m = self.market_of(t)?;
        if [GRAIN, FISH, MEAT].iter().all(|&g| m.supply.0[g] >= 1.0) { return None; }
        let rt = self.trade_routes();
        let i = rt.towns.binary_search(&t).ok()?;
        let (k, pos) = (self.towns[t].realm, self.towns[t].pos);
        let mut shut: Option<(f64, usize)> = None;
        for l in rt.links.iter().filter(|l| l.way == Way::Road && !l.open && (l.a as usize == i || l.b as usize == i)) {
            let o = rt.towns[if l.a as usize == i { l.b } else { l.a } as usize];
            let (ko, spare) = (self.towns[o].realm, self.towns[o].food - self.towns[o].pop);
            // a town of no realm is at war with no one
            if k != NONE && ko != NONE && ko != k && self.war[k][ko] && spare > 0.0 && shut.is_none_or(|x| spare > x.0) { shut = Some((spare, o)); }
        }
        if let Some((_, o)) = shut {
            return Some(format!(", whose road from {} was shut by the war with {}", self.towns[o].name, self.realms[self.towns[o].realm].name));
        }
        if self.armies.iter().any(|a| a.siege > 0.0 && a.realm != k && (a.pos.0 as f64 - pos.0 as f64).hypot(a.pos.1 as f64 - pos.1 as f64) <= 2.5) {
            return Some(", where the siege let no grain through".to_string());
        }
        if k != NONE && self.realms[k].blockaded > self.year && rt.links.iter().any(|l| l.way == Way::Quay && l.a as usize == i) {
            return Some(", whose harbour the blockade had shut".to_string());
        }
        None
    }

    /// The hungry leave for the nearest towns that can feed them.
    fn migrate(&mut self, hungry: &[usize]) {
        if hungry.is_empty() { return; }
        let fed: Vec<usize> = (0..self.towns.len()).filter(|&t| self.towns[t].alive && self.towns[t].famine == 0.0).collect();
        if fed.is_empty() { return; }
        // the fed towns about a hungry one, from the squares about it: the three nearest within 25 cells on its own
        // landmass, and of two as near the one with the lower id, as when every fed town was asked
        let about = Near::new(&self.towns, &fed, 25.0);
        let mut close: Vec<usize> = vec![];
        for &s in hungry {
            let (pos, land) = (self.towns[s].pos, self.towns[s].landmass);
            let n = self.towns[s].pop * (0.04 + 0.3 * self.towns[s].famine);
            about.of(pos, &fed, &mut close);
            let mut by: Vec<(f64, usize)> = close.iter().map(|&t| {
                let p = self.towns[t].pos;
                ((p.0 as f64 - pos.0 as f64).hypot(p.1 as f64 - pos.1 as f64), t)
            }).filter(|x| x.0 < 25.0 && self.towns[x.1].landmass == land).collect();
            by.sort_by(|a, b| a.0.total_cmp(&b.0));
            let near: Vec<usize> = by.iter().take(3).map(|x| x.1).collect();
            if near.is_empty() { continue; }
            self.towns[s].pop -= n;
            for &t in &near { self.towns[t].pop += n / near.len() as f64; }
            self.migrants += n;
        }
    }

    /// The overcrowded leave for nearby towns with room to spare, or for the land.
    fn crowd_flight(&mut self, live: &[usize]) {
        let room: Vec<usize> = live.iter().copied().filter(|&t| self.towns[t].alive && self.towns[t].housing.unwrap_or(0.0) > self.towns[t].pop * 1.05).collect();
        let about = Near::new(&self.towns, &room, 25.0);
        let mut reach: Vec<usize> = vec![];
        for &s in live {
            let c = self.towns[s].crowded;
            if c < 0.2 || !self.towns[s].alive { continue; }
            let (pos, land) = (self.towns[s].pos, self.towns[s].landmass);
            let n = self.towns[s].pop * 0.03 * c.min(1.0);
            about.of(pos, &room, &mut reach);
            let near: Vec<usize> = reach.iter().copied().filter(|&t| t != s && self.towns[t].landmass == land
                && (self.towns[t].pos.0 as f64 - pos.0 as f64).hypot(self.towns[t].pos.1 as f64 - pos.1 as f64) < 25.0).take(3).collect();
            self.towns[s].pop -= n;
            if near.is_empty() { continue; } // no room anywhere near: they go to the land, and are lost to the towns
            for &t in &near { self.towns[t].pop += n / near.len() as f64; }
            self.migrants += n;
        }
    }

    /// The greatest town of each landmass, where it is a town of `MARKET_MIN` or more: its grain market.
    fn great_markets(&self, live: &[usize]) -> Vec<usize> {
        let mut best: Vec<(i32, usize)> = Vec::new();
        for &t in live {
            let (land, pop) = (self.towns[t].landmass, self.towns[t].pop);
            if pop < MARKET_MIN { continue; }
            match best.iter_mut().find(|b| b.0 == land) { Some(b) => if pop > self.towns[b.1].pop { b.1 = t }, None => best.push((land, t)) }
        }
        best.into_iter().map(|b| b.1).collect()
    }

    /// The young go where the bread is: each year some of a town's people leave for towns in reach that eat better and
    /// can still feed more mouths, and for their realm's seat while it has bread to give. More go the leaner home is.
    fn land_flight(&mut self, live: &[usize]) {
        // what a town's land could give per head, and its room: the mouths it could feed beyond those it has. A seat counts all the grain
        // it may call on.
        let n = self.towns.len();
        let (mut fed, mut room) = (vec![0.0f64; n], vec![0.0f64; n]);
        for &t in live {
            let s = &self.towns[t];
            fed[t] = s.land_food / s.pop.max(1.0);
            if s.alive && s.famine == 0.0 { room[t] = (s.land_food - s.pop).max(0.0); }
        }
        let mut seat = vec![NONE; self.realms.len()];
        for r in 0..self.realms.len() {
            let cap = self.capital_of(r);
            if cap == NONE || !self.towns[cap].alive { continue; }
            seat[r] = cap;
            if self.towns[cap].famine > 0.0 { continue; }
            let land = self.towns[cap].landmass;
            let due: f64 = self.alive_towns_of(r).into_iter().filter(|&t| t != cap && self.towns[t].landmass == land).map(|t| SEAT_SHARE * self.towns[t].food_prod).sum();
            let could = (self.towns[cap].land_food + due) / SEAT_STORE;
            if could - self.towns[cap].pop > room[cap] { room[cap] = could - self.towns[cap].pop; fed[cap] = fed[cap].max(SEAT_STORE * could / self.towns[cap].pop.max(1.0)); }
        }
        // a market has room for those the grain on offer could feed, and draws the young of the country about it
        for m in self.great_markets(live) {
            if self.towns[m].famine > 0.0 { continue; }
            let land = self.towns[m].landmass;
            let on_offer: f64 = live.iter().filter(|&&t| t != m && self.towns[t].landmass == land).map(|&t| MARKET_SHARE * (self.towns[t].food_prod - self.towns[t].pop).max(0.0)).sum();
            let more = on_offer / SEAT_STORE;
            if more > 0.0 { room[m] = room[m].max(0.0) + more; fed[m] = fed[m].max(SEAT_STORE + FLIGHT_GAP + 0.1); }
        }
        let about = Near::new(&self.towns, live, FLIGHT_REACH);
        let mut reach: Vec<usize> = vec![];
        for &s in live {
            if !self.towns[s].alive { continue; }
            let (pos, land, realm) = (self.towns[s].pos, self.towns[s].landmass, self.towns[s].realm);
            let home = if realm < seat.len() { seat[realm] } else { NONE };
            // the road to the seat: while it has bread to give, one in a hundred of a realm's people take it each year
            if home != NONE && home != s && room[home] > 0.0 && self.towns[home].landmass == land {
                let go = (self.towns[s].pop * SEAT_ROAD).min(room[home]);
                self.towns[s].pop -= go;
                self.towns[home].pop += go;
                room[home] -= go;
                self.migrants += go;
            }
            about.of(pos, live, &mut reach);
            let to: Vec<usize> = reach.iter().copied().filter(|&t| t != s && room[t] > 0.0 && fed[t] > fed[s] + FLIGHT_GAP && self.towns[t].landmass == land
                && (self.towns[t].pos.0 as f64 - pos.0 as f64).hypot(self.towns[t].pos.1 as f64 - pos.1 as f64) < FLIGHT_REACH).collect();
            let open: f64 = to.iter().map(|&t| room[t]).sum();
            if open <= 0.0 { continue; }
            let go = (self.towns[s].pop * FLIGHT * ((FLIGHT_AT - fed[s]) / 0.3).clamp(0.2, 1.0)).min(open);
            self.towns[s].pop -= go;
            for &t in &to {
                let part = go * room[t] / open;
                self.towns[t].pop += part;
                room[t] -= part;
            }
            self.migrants += go;
        }
    }

    /// Jobs, workers, skill and output for every town; income, wealth, walls, the classes; the idle move to work.
    fn labour_year(&mut self, terr_wealth: &[f64], res: &[Vec<(usize, u32)>]) {
        let walls_caps: Vec<u32> = (0..self.realms.len()).map(|k| self.walls_cap(k)).collect();
        let bound_share: Vec<f64> = self.realms.iter().map(|k| k.bound_share).collect();
        // masters teach their trade in their town; the gifted lift it (markets.masters_by_town)
        let n = self.towns.len();
        let mut teaching = vec![[0.0f64; 7]; n];
        // books teach too: a treatise kept in a town lifts the trade it is about (works.rs)
        let treatises = self.treatises_in();
        // what houses are built of: a realm with timber or stone builds fast, one without builds slow and dear
        let learning = self.learning_in();
        let materials: Vec<f64> = self.realms.iter().map(|k| if k.held.iter().any(|&r| matches!(RESOURCES[r].name, "timber" | "stone" | "ancient wood")) { 1.0 } else { 0.6 }).collect();
        // and a town builds faster for the timber and stone its market met above the mean town's, slower below it
        let live: Vec<usize> = (0..self.towns.len()).filter(|&i| self.towns[i].alive).collect();
        let mut supplied = vec![0.0; self.towns.len()];
        for (&t, x) in live.iter().zip(self.above_mean(&live, Reads::Building, true)) { supplied[t] = BUILD_SUPPLY * x; }
        let mut town_gifts: Vec<Vec<&'static str>> = vec![vec![]; n];
        let sector = |p: &str| match p { "smith" | "enchanter" | "alchemist" | "shipwright" => 2, "merchant" | "captain" => 3, "priest" => 4, "thief" | "assassin" | "bandit" => 5, _ => 6 };
        let pskill = |p: &str| match p { "smith" => Some("Smithing"), "enchanter" => Some("Enchanting"), "alchemist" => Some("Alchemy"), "shipwright" => Some("Seamanship"),
                                          "merchant" => Some("Mercantile"), "captain" => Some("Navigation"), "priest" => Some("Speech"), _ => None };
        for c in self.living.iter().map(|&i| &self.chars[i]).filter(|c| c.alive && c.home != NONE && c.home < n) {
            if let Some(g) = c.gift { town_gifts[c.home].push(GIFTS[g]); }
            let master = match c.profession { Some(p) => pskill(p).map(|s| (sector(p), c.skills[crate::power::skill_ix(s)])),
                                              None => { let t = self.tier(c); if t >= 3 { Some((6, t as f64 * 10.0)) } else { None } } };
            if let Some((sct, sk)) = master {
                teaching[c.home][sct] += sk / 100.0 * 0.12 * if c.gift.is_some_and(|g| GIFTS[g] == "Forgeheart") { 2.0 } else { 1.0 };
            }
        }
        // what each people's learning makes of each trade (markets.culture_targets)
        let targets: Vec<[f64; 7]> = (0..4).map(|p| {
            let mut t = PEOPLE_SKILL[p];
            for &(n, fx) in INNOV_SKILL.iter() {
                if self.cultures[p].innovations.contains(n) { for j in 0..7 { t[j] += fx[j]; } }
            }
            t
        }).collect();
        for i in 0..self.towns.len() {
            if !self.towns[i].alive { continue; }
            let k = self.towns[i].realm;
            let inn = &self.cultures[self.towns[i].culture].innovations;
            let st = if inn.contains("Banking Houses") { 2.0 } else if inn.contains("Coinage") { 1.0 } else { 0.0 };
            let sea = if inn.contains("Galleon Yards") { 3.0 } else if inn.contains("Carrack Hulls") || inn.contains("Sea Charts") { 2.0 }
                      else if inn.contains("Longships") { 1.0 } else { 0.0 };
            let saving = 0.04 * inn.contains("Two-Field Rotation") as u8 as f64 + 0.05 * inn.contains("Three-Field Rotation") as u8 as f64
                         + 0.06 * inn.contains("Heavy Plough") as u8 as f64;
            let guild = inn.contains("Guild Charters") as u8 as f64;
            let mats: f64 = res[i].iter().filter(|x| MATERIAL.contains(&RESOURCES[x.0].name)).map(|x| x.1 as f64).sum();
            let mins: f64 = res[i].iter().filter(|x| MINERAL.contains(&RESOURCES[x.0].name)).map(|x| x.1 as f64).sum();
            let gov = self.realms[k].gov;
            let tax = self.realms[k].tax_now;
            let boost = self.realms[k].sector_boost;
            let year = self.year;
            let s = &mut self.towns[i];
            let working = WORKING * s.pop;
            let soldiers = (working * 0.08).min(0.25 * s.garrison);
            let safe = 1.0 - (0.25 * s.threat).min(0.4);
            let b = s.bld;
            let bl = |i: usize| b[i] as f64;
            let free = working - soldiers;
            let culture = s.culture;
            use crate::stewardship::*;
            // those the seat's grain feeds do not farm: they work at the benches, in the market and about the court
            let brought = s.seat_grain.min(0.9 * s.pop);
            let on_land = s.pop - brought;
            let jobs = [
                0.74 * WORKING * on_land * (s.food_prod / on_land.max(1.0)).clamp(0.9, 1.05) * (1.0 - saving) * (1.0 - 0.02 * bl(B_MILL)),
                25.0 * mins + if mins > 0.0 { 30.0 * bl(B_MINE) } else { 0.0 },
                s.pop * (0.03 + 0.04 * guild + 0.02 * (st >= 1.0) as u8 as f64 + 0.015 * bl(B_WORKSHOPS)) + 25.0 * mats + 0.35 * WORKING * brought,
                40.0 * s.port as u8 as f64 * sea + 0.02 * s.pop * st + 0.01 * s.pop * bl(B_MARKET) + 40.0 * bl(B_HARBOUR) + 0.2 * WORKING * brought,
                0.022 * s.pop,
                s.pop * 0.05 * st + 0.2 * WORKING * brought,
                s.pop * 0.004 * MAGIC[culture] * (1.0 + s.magic.min(2.0)) * (1.0 + 0.5 * bl(B_COLLEGE)),
            ];
            let mut jobs = jobs;
            let bound = bound_share[k] * working;
            let b_farm = bound.min(0.6 * jobs[0]);
            let b_mine = (bound - b_farm).min(0.6 * jobs[1]);
            jobs[0] -= b_farm;
            jobs[1] -= b_mine;
            let demand: f64 = jobs.iter().sum();
            let (filled, idle, short) = if demand <= free {
                (jobs, free - demand, 0.0)
            } else {
                let mut f = [0.0; 7];
                f[0] = jobs[0].min(free);
                let rest = free - f[0];
                let other = demand - jobs[0];
                for j in 1..7 { f[j] = jobs[j] * if other > 0.0 { rest / other } else { 0.0 }; }
                (f, 0.0, demand / free.max(1.0) - 1.0)
            };
            s.jobs = filled;
            s.jobless = idle / working.max(1.0);
            s.farm_fill = filled[0] / jobs[0].max(1.0);
            s.labour_short = short;
            let mut sk = s.skill.unwrap_or(PEOPLE_SKILL[culture]);
            let teach = &teaching[i];
            let bld_of = [B_MILL, B_MINE, B_WORKSHOPS, B_MARKET, usize::MAX, usize::MAX, B_COLLEGE];
            for j in 0..7 {
                let own = if bld_of[j] == usize::MAX { 0.0 } else { bl(bld_of[j]) };
                let target = (targets[culture][j] + 0.03 * bl(B_SCHOOL) + 0.04 * own + boost[j] + teach[j].min(0.3) + 0.03 * treatises[i][j].min(3.0)).min(1.0);
                sk[j] += 0.06 * (target - sk[j]);
            }
            s.skill = Some(sk);
            let harvest = s.food_prod / on_land.max(1.0);
            let arc = filled[6] / s.pop.max(1.0) * (0.6 + 0.8 * sk[6]);
            s.arcane = arc;
            let gifted = &town_gifts[i];
            let mult = [(0.5 + 0.5 * harvest).min(1.6) * (1.0 + 0.08 * bl(B_MILL)) * safe * if gifted.contains(&"Greenhand") { 1.15 } else { 1.0 },
                        (1.0 + 0.12 * bl(B_MINE)) * safe, 1.0 + (25.0 * arc).min(0.2),
                        (1.0 + 0.1 * s.trade.min(10.0)) * (1.0 + 0.08 * bl(B_MARKET)) * safe * if gifted.contains(&"Appraiser") { 1.1 } else { 1.0 }, 1.0, 1.0, 1.0];
            let mut val = [0.0; 7];
            for j in 0..7 { val[j] = filled[j] * VALUE[j] * mult[j] * (0.6 + 0.8 * sk[j]) * UNIT; }
            let bound_val = (b_farm * VALUE[0] + b_mine * VALUE[1]) * 0.84 * UNIT * safe;
            let value = (val.iter().sum::<f64>() + bound_val) / UNIT + idle * IDLE_VALUE;
            s.labour_value = value * UNIT;
            // an occupier takes two fifths of everything the town makes, from every class alike
            let occ = if s.occupied_by != NONE { 0.6 } else { 1.0 };
            let gross = value * UNIT + 0.3 * terr_wealth[i] + s.trade_gain;
            let real = gross * occ;
            s.real_income = real;
            s.income = real;
            s.wealth = s.wealth * 0.96 + real;
            let walls_cap = walls_caps[k];
            if s.wealth > 80.0 + 50.0 * s.walls as f64 && s.walls < walls_cap && self.rng.random() < 0.1 {
                s.wealth -= 60.0 + 40.0 * s.walls as f64;
                s.walls += 1;
            }
            // the classes: who earns what, who owns what, how many fall below the line (markets.classes)
            let rest = gross - s.labour_value;
            let r_ = rent(gov) * val[0];
            s.land_value = r_ / 0.06;
            let vf = val[0] - r_;
            let inc = [
                vf * 0.8 + val[1] * 0.55 + val[2] * 0.3 + val[3] * 0.1 + val[5] * 0.6 + idle * IDLE_VALUE * UNIT + soldiers * 0.6 * UNIT,
                vf * 0.2 + r_ * 0.1 + val[2] * 0.6 + val[3] * 0.6 + val[4] + val[5] * 0.4 + rest * 0.4 + val[6] * 0.6,
                r_ * 0.9 + val[1] * 0.45 + val[2] * 0.1 + val[3] * 0.3 + rest * 0.6 + val[6] * 0.4 + bound_val,
            ].map(|x| x * occ);
            let heads = [
                filled[0] * 0.9 + filled[1] + filled[2] * 0.4 + filled[3] * 0.1 + filled[5] * 0.6 + idle + soldiers,
                filled[0] * 0.08 + filled[2] * 0.55 + filled[3] * 0.7 + filled[4] + filled[5] * 0.4 + filled[6] * 0.8,
                filled[0] * 0.02 + filled[2] * 0.05 + filled[3] * 0.2 + s.pop * 0.01 + filled[6] * 0.2,
            ];
            let th = { let t: f64 = heads.iter().sum(); if t == 0.0 { 1.0 } else { t } };
            let tshare = if gov == "republic" || gov == "administrative" { [0.8, 1.0, 0.8] } else { TAX_SHARE };
            // houses age, burn and fall in; new ones are built only as fast as the town's builders, its wealth and its
            // timber and stone allow, and they cost the town what they cost
            let mut housing = s.housing.unwrap_or(s.pop * 1.1) * 0.988;
            let gap = s.pop * 1.15 - housing;
            if gap > 0.0 {
                let means = (s.wealth / (0.5 * s.pop).max(1.0)).clamp(0.0, 1.5);
                let builders = filled[2] / s.pop.max(1.0);
                let rate = (0.004 + 0.02 * means + 0.15 * builders.min(0.15)) * (materials[s.realm.min(materials.len() - 1)] + supplied[i]) * (1.0 + 0.15 * learning[i][3]);
                let built = gap.min(housing * rate).max(0.0);
                housing += built;
                s.wealth -= built * 0.04;
            }
            s.housing = Some(housing);
            let crowd = (s.pop / housing.max(1.0) - 1.0).max(0.0);
            s.crowded = crowd;
            let food = (s.food.max(s.food_prod) / s.pop.max(1.0)).clamp(0.5, 1.3);
            let mut line = SUBSIST * food.powf(-0.7) * (1.0 + 0.6 * crowd);
            if s.relief > year { line *= 0.9; }
            let mut poverty = 0.0;
            for c in 0..3 {
                let people = heads[c] / th * s.pop;
                let net = inc[c] * (1.0 - tax * tshare[c]);
                let per = net / people.max(1.0);
                s.stock[c] = s.stock[c] * 0.95 + SAVE[c] * net;
                let ps = poor_share(line, per, SIGMA[c]);
                s.cls[c] = (people, per, ps);
                poverty += people * ps;
            }
            s.poverty = poverty / s.pop.max(1.0);
            s.econ_mood = -70.0 * s.jobless + 25.0 * short.min(0.4) - 40.0 * (s.cls[0].2 - 0.45);
        }
        // the idle drift to towns that need hands
        for f in 0..self.realms.len() {
            let towns: Vec<usize> = self.alive_towns_of(f);
            if towns.len() < 2 { continue; }
            let fed: Vec<usize> = towns.iter().copied().filter(|&t| self.towns[t].food_prod > 1.1 * self.towns[t].pop).collect();
            let Some(&need) = fed.iter().max_by(|&&a, &&b| self.towns[a].labour_short.total_cmp(&self.towns[b].labour_short)) else { continue };
            if self.towns[need].labour_short <= 0.05 { continue; }
            let mut room = 0.5 * (self.towns[need].food_prod - 1.05 * self.towns[need].pop);
            for &t in &towns {
                if room <= 0.0 { break; }
                if t != need && self.towns[t].jobless > 0.08 && self.towns[t].landmass == self.towns[need].landmass {
                    let n = room.min(self.towns[t].pop * self.towns[t].jobless * 0.15);
                    self.towns[t].pop -= n;
                    self.towns[need].pop += n;
                    room -= n;
                }
            }
        }
    }

    /// The best open site for a new town in reach of town `s`: land of its own landmass that no town holds or stands
    /// near, good enough to feed a town. `fresh` are the sites taken since the map of distances was drawn.
    fn open_site(&mut self, s: usize, fresh: &[(usize, usize)]) -> Option<(usize, usize)> {
        let (h, w) = (self.map.h as i64, self.map.w as i64);
        let (cu, pos, land) = (self.towns[s].culture, self.towns[s].pos, self.towns[s].landmass);
        let angs: Vec<f64> = (0..60).map(|_| self.rng.uniform(0.0, 2.0 * std::f64::consts::PI)).collect();
        let rads: Vec<f64> = (0..60).map(|_| self.rng.uniform(4.0, SETTLE_REACH)).collect();
        let mut cand = Vec::new();
        for j in 0..60 {
            let r = (pos.0 as f64 + rads[j] * angs[j].sin()).round() as i64;
            let c = (pos.1 as f64 + rads[j] * angs[j].cos()).round() as i64;
            if r < 1 || r >= h - 1 || c < 1 || c >= w - 1 { continue; }
            let (r, c) = (r as usize, c as usize);
            let t = self.map.terrain.at(r, c);
            if t == OCEAN || (t == MOUNTAIN && cu != 2) || self.owner.at(r, c) >= 0 || self.blocked.at(r, c) || self.town_dist.at(r, c) < SPACING
                || fresh.iter().any(|p| (p.0 as f64 - r as f64).hypot(p.1 as f64 - c as f64) < SPACING)
                || self.map.landmass.at(r, c) != land { continue; }
            cand.push((r, c));
        }
        let mut best = (f64::MIN, 0usize);
        for (j, &(r, c)) in cand.iter().enumerate() {
            let mut score = 3.0 * self.map.mana.at(r, c);
            for rr in r.saturating_sub(2)..(r + 3).min(self.map.h) {
                for cc in c.saturating_sub(2)..(c + 3).min(self.map.w) {
                    score += FOOD[cu][self.map.terrain.at(rr, cc) as usize];
                    if self.res_grid.at(rr, cc) >= 0 { score += 6.0; }
                }
            }
            score += self.rng.random();
            if score > best.0 { best = (score, j); }
        }
        if cand.is_empty() || best.0 < 18.0 { None } else { Some(cand[best.1]) }
    }

    /// The homelands, before the first year: each seat sends its people out to villages on the open land about it,
    /// three in ten at a time, until no town of it is large. The peoples begin settled, not as one camp each.
    pub fn settle_homelands(&mut self) {
        for _ in 0..HOME_ROUNDS {
            self.town_distance();
            self.compute_territory();
            let mut fresh: Vec<(usize, usize)> = Vec::new();
            for s in 0..self.towns.len() {
                if self.towns[s].pop < HOME_MIN { continue; }
                let Some(site) = self.open_site(s, &fresh) else { continue };
                let settlers = SETTLERS * self.towns[s].pop;
                self.towns[s].pop -= settlers;
                self.add_town(self.towns[s].realm, site, settlers, false);
                fresh.push(site);
            }
        }
    }

    /// Settlers go out from towns whose land is nearly full, to good open land in reach (world.expand).
    pub fn expand(&mut self) {
        let ids: Vec<usize> = (0..self.towns.len()).filter(|&t| self.towns[t].alive).collect();
        // the sites taken this year: the map of distances to a town is a year old
        let mut fresh: Vec<(usize, usize)> = Vec::new();
        for s in ids {
            let (f, cu) = (self.towns[s].realm, self.towns[s].culture);
            // a town sends settlers out when its own land is nearly full, whatever its size: the people the seat's grain feeds
            // are not counted against the land, and do not go
            let on_land = (self.towns[s].pop - self.towns[s].seat_grain).max(1.0);
            if on_land < HIVE_MIN * SETTLE_AT[cu] || self.towns[s].land_food > HIVE_AT * on_land || self.towns[s].wealth < 30.0 || self.rng.random() > 0.25 { continue; }
            let Some(site) = self.open_site(s, &fresh) else { continue };
            let settlers = SETTLERS * on_land;
            self.towns[s].pop -= settlers;
            self.towns[s].wealth -= 30.0;
            let t = self.add_town(f, site, settlers, false);
            fresh.push(site);
            // the chronicle tells a people's first towns and every twenty-fifth (world.found_settlement)
            if self.founded_by.len() <= f { self.founded_by.resize(f + 1, 0); }
            self.founded_by[f] += 1;
            let n = self.alive_towns_of(f).len();
            let text = if self.founded_by[f] <= 3 { Some((format!("The {} found {}.", self.pname(f), self.towns[t].name), true)) }
                else if n.is_multiple_of(25) { Some((format!("With the founding of {}, the {} now hold {n} towns.", self.towns[t].name, self.pname(f)), false)) } else { None };
            if let Some((text, minor)) = text { self.say("people", text, minor); }
        }
    }
}

/// Towns by square of the map, so that a town looking for the towns within `reach` of it asks the nine squares
/// about it and not every town in the world. `of` gives them in the order of the list they were entered from, so
/// what is done with them is done as it was when every town was asked.
struct Near { side: f64, across: usize, squares: Vec<Vec<u32>> }

impl Near {
    fn new(towns: &[Town], list: &[usize], reach: f64) -> Near {
        let far = list.iter().map(|&t| towns[t].pos.0.max(towns[t].pos.1)).max().unwrap_or(0);
        let across = (far as f64 / reach) as usize + 1;
        let mut squares = vec![vec![]; across * across];
        for (i, &t) in list.iter().enumerate() {
            let (r, c) = ((towns[t].pos.0 as f64 / reach) as usize, (towns[t].pos.1 as f64 / reach) as usize);
            squares[r * across + c].push(i as u32);
        }
        Near { side: reach, across, squares }
    }

    /// The towns of `list` in the nine squares about `pos`, into `out`: every town within reach is among them.
    fn of(&self, pos: (usize, usize), list: &[usize], out: &mut Vec<usize>) {
        out.clear();
        let (r, c) = ((pos.0 as f64 / self.side) as usize, (pos.1 as f64 / self.side) as usize);
        for rr in r.saturating_sub(1)..(r + 2).min(self.across) {
            for cc in c.saturating_sub(1)..(c + 2).min(self.across) { out.extend(self.squares[rr * self.across + cc].iter().map(|&i| i as usize)); }
        }
        out.sort_unstable();
        for i in out.iter_mut() { *i = list[*i]; }
    }
}

/// Whole units with a comma every three digits; a minus sign is not a digit ("-1,234", never "-,123").
pub fn thousands(x: f64) -> String {
    let s = format!("{:.0}", x);
    let (mut out, digits) = match s.strip_prefix('-') { Some(d) => (String::from("-"), d), None => (String::new(), s.as_str()) };
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) { out.push(','); }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::thousands;

    #[test]
    fn a_minus_sign_is_not_a_digit() {
        assert_eq!(thousands(-123.0), "-123");
        assert_eq!(thousands(-1234.0), "-1,234");
        assert_eq!(thousands(-123456.0), "-123,456");
        assert_eq!(thousands(1234567.0), "1,234,567");
        assert_eq!(thousands(999.4), "999");
        assert_eq!(thousands(0.0), "0");
    }
}
