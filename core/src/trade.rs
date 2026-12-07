//! The markets: every living town holds a stock and a price for each good (`goods`), goods are made, sent for along
//! roads and sea lanes, used and spoiled, and what moved is kept for the books.
//!
//! **The market pays what it moved.** It reads the world and writes `State.trade` and the towns' coin (and, outside
//! the world, the year's `Ways` a sickness travels by), and it draws nothing from either generator. Coin moves with
//! every sale (rules 19): the buyer pays the seller its asking price for each load sent, and pays the tolls on the
//! way, which its crowns take in (`stewardship.rs` `trade_year`), so no coin is made or lost by a trade. Such a town
//! spends no more than its coin and `CREDIT` of last year's income, and more for coin it holds beyond its needs
//! (`spending`). A town of a realm without Coinage barters: it pays in kind, as every town did before rules 19, so no
//! coin moves for what it buys and it pays no toll. What it sold is then paid out by others: the towns' trade gain,
//! how busy each town is and the realms' books and customs (`trade_year`), the ports' wealth from what they shipped
//! (`sea.rs` `fleets_year`), and the merchants' and towns' share of the dealers' tenth (`crafts.rs`
//! `specialists_year`). The food a town bought is eaten and the food it sold leaves its table (`economy.rs`
//! `town_year`), or its merchants' store for their share of the grain it offered (rules 24). A price is read outside this module only by the criers, for the chronicle's words (`criers.rs`):
//! each further effect is a later change of the rules, judged on its own.
//!
//! **The rule: the short town sends for the good.** Once a year word travels the links of what each good would
//! cost landed (the seller's asking price, the carriage, the tolls, the risk of the way, and a tenth at each link
//! for those who carry and deal). Each town short of a good then buys from the cheapest seller it has heard of,
//! along the links the word came by, as much as it lacks at that price, as the seller can spare and as the roads
//! and harbours on the way have room for. A seller's price answers all that is asked of it, its own people's want
//! and the want of every town that sent to it, so a salt town of three hundred that half a kingdom buys from is
//! priced on the half kingdom, and digs harder for it. A price also reads the want that went without (rules 20): a
//! town that used all it got holds nothing at the year's end, fed or starved, so the share of what was meant to be
//! used of a market that was not, its own people's for any reason and its buyers' where it had none to spare, reads
//! as cover it does not hold (`SHORT_READ`). A cut-off town grows dear, and so does a seller that runs dry.
//!
//! Nothing here iterates a map or a set, goods, towns and links are walked in a fixed order, and a tie keeps the
//! link found first: the same world gives the same year.

use crate::goods::*;
use crate::people::NONE;
use crate::state::State;
use crate::tables::{OCEAN, RESOURCES};

/// No link, no seller.
const NO: u32 = u32::MAX;
/// The year is two seasons: goods are made, sent for and used in each.
pub const SEASONS: usize = 2;
/// How many times a year the word of prices is told along every link.
const TELLINGS: usize = 4;
/// The farthest a town buys from, in links.
pub const HOPS: usize = 8;
/// A price, and what is asked of a market, move this share of the way to the year's each year. Without it prices in
/// a world where nothing else changed swung by half a year: every buyer deserts a seller the year after it runs dry.
const SMOOTH: f64 = 1.0 / 3.0;
/// What is left of a load's worth after those who carry and deal in it have taken their tenth, at each link.
const DEALT: f64 = 0.9;
/// A town is joined by road to its nearest towns on its own landmass, this many at most and no farther than this.
const NEAREST: usize = 4;
const REACH: f64 = 25.0;
/// Gold to carry a load of bulk 1 one cell by road: grain doubles in price over 25 cells.
const ROAD_COST: f64 = 0.00012;
/// Loads of bulk 1 a road carries in a season, for each person of the (geometric) mean of the towns at its ends.
const ROAD_ROOM: f64 = 1.0;
/// The same from a quay to its sea, and across a sea to the next: a fifteenth of the road.
const QUAY_COST: f64 = 0.0002;
const SEA_COST: f64 = 0.000008;
/// Loads a harbour handles in a season for each merchant ship its realm keeps there (four at most are counted).
const QUAY_ROOM: f64 = 150.0;
/// The busiest lanes of the year that are kept, and the length of each ring of the price history.
pub const LANES: usize = 128;
pub const RING: usize = 64;
/// The share of its need a town may buy as food in a year, and eat (`economy.rs` `town_year`).
pub const BOUGHT_MOST: f64 = 0.10;
/// Loads of iron a realm's seat wants for each piece its smiths forged last year (`Realm.made`), on top of its people's
/// want: the smiths send for iron whatever metal they could forge, since plain Iron needs it (rules 25).
pub const IRON_A_PIECE: f64 = 1.0;
/// What the market moved is paid out at these rates (`stewardship.rs` `trade_year`, `sea.rs` `fleets_year`,
/// `crafts.rs` `specialists_year`). Each replaced a rule that paid from nothing, and each is set so the world as a
/// whole is paid what it was under that rule, at year 300 over twelve worlds: the switch to real sales moved who is
/// paid, not how much.
///
/// A town's trade gain, as income, for each gold of goods it sold to other towns or bought from them.
pub const GAIN: f64 = 0.58;
/// How busy a town's market is (`Town.trade`, nought to ten) for each gold that changed hands in it or passed through
/// it, against the town's income. The world's mean, weighted by people, is the old count of peaceful neighbours'.
pub const BUSY: f64 = 18.5;
/// The share of the dealers' tenth passing through a town that its merchants take, where any live.
pub const MERCHANTS_SHARE: f64 = 0.3;
/// Wealth a town gains for each gold of the dealers' tenth it keeps: the inns, the stores and the porters a passing
/// load keeps busy. It replaced the old gift to towns on a peaceful border and the half of a merchant's takings that
/// went to the town.
pub const TENTH_PAY: f64 = 47.0;
/// Gold in a merchant's purse for each gold of the dealers' tenth that is the merchants'. A person's purse is reckoned
/// on a larger scale than a town's books: a merchant used to take in a year what five thousand townsfolk earn.
pub const PURSE: f64 = 2700.0;
/// Wealth a port gains for each gold of sea carriage its ships earned. The market prices only the hire of a hold; a
/// port also lives on the crews, the yards and the chandlers that a cargo keeps at work. It replaced the old rule of
/// so much a ship for each realm at peace with a port.
pub const PORT_PAY: f64 = 4600.0;
/// The share of last year's income a town of a realm that strikes coin may owe for what it bought: its coin may fall
/// to minus this share of its income, and no lower; what it owes eases by `stewardship::EASE` a year, written off
/// (`State::coin_round`). A town that barters pays in kind and needs none.
pub const CREDIT: f64 = 0.25;
/// What a town does with coin it holds beyond `HOARD` of its income: it spends `SPEND` of that coin in the year, more
/// of every good it uses that is not a necessity, in proportion to what it wants of each at its own prices, and at most
/// `SPEND_MOST` times its ordinary want again. So the towns that sell buy back, and coin goes round instead of piling up
/// in them (rules 19).
pub const SPEND: f64 = 0.1;
pub const HOARD: f64 = 0.25;
pub const SPEND_MOST: f64 = 4.0;
/// What the markets' year leaves for the criers (`criers.rs`): what the market knew only while it ran.
#[derive(Clone, Debug, Default)]
pub struct Heard {
    /// Each purchase of the year: the buyer (an index into the markets), the good, the seller town, the first town
    /// on the way from the buyer's side (`NONE` where it leaves by the buyer's quay), and whether it crossed a sea.
    pub ways: Vec<(u32, u8, usize, usize, bool)>,
    /// For each market, the realm whose host besieges its town, if one does.
    pub siege: Vec<Option<usize>>,
    /// Each realm that held a town last year, and the goods its seat was supplied with (`RealmTrade.supplied`).
    pub supplied: Vec<(usize, u32)>,
    /// Sales over more than `criers::FAR` links: the seller and the buyer (indices into the markets), the good, the
    /// links, the first sea crossed (`Map.sea_of`, or -1), and the loads.
    pub far: Vec<(u32, u8, u32, u8, i32, f64)>,
    /// For each market, a bit for each good it made this year.
    pub makes: Vec<u32>,
}

/// The kinds of lot (`Lot.kind`): singular things that change hands between trading partners, at most one of each
/// kind between two realms in a year.
pub const LOT_ITEM: u8 = 0;
pub const LOT_STONE: u8 = 1;
pub const LOT_PART: u8 = 2;
pub const LOT_BOOK: u8 = 3;
pub const LOT_KINDS: [&str; 4] = ["item", "soulstone", "monster parts", "book"];
/// A realm's lots come from this many of its trading partners, the largest by what crossed between them this year.
pub const LOT_PARTNERS: usize = 3;
/// Of the items sold abroad, those of this rarity and above (Legendary) are told in the chronicle, this many a year
/// at most in the world.
pub const LOT_TOLD_RARITY: usize = 4;
pub const LOT_LINES_A_YEAR: usize = 1;

/// A singular thing that changed hands between two realms this year (`Trade.lots`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lot {
    /// `LOT_ITEM`, `LOT_STONE`, `LOT_PART` or `LOT_BOOK`.
    pub kind: u8,
    /// The realm it came from and the realm it went to.
    pub from: usize,
    pub to: usize,
    /// The item, the soulstone's tier, the part (hide, ash, horn, scale) or the work.
    pub what: usize,
    /// Gold paid for it (nought for a book, which is copied).
    pub gold: f64,
    /// Told in the chronicle.
    pub told: bool,
}

/// A blight of the gods (`godmode.rs` `blight`): the making of a good halved on a landmass or by a sea until a year.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Blight { pub good: u8, pub land: i32, pub sea: i32, pub until: i64 }

/// How much the gods' blight leaves of a good's making.
pub const BLIGHTED: f64 = 0.5;

/// A port's sea freight is smoothed over about this many years (`Market.busy`).
const BUSY_YEARS: f64 = 10.0;
/// A league rises from its sea's busiest ports, this many of them, that have been among them this many years; it has
/// this many members at most, and ends under this many.
pub const LEAGUE_TOP: usize = 5;
pub const LEAGUE_YEARS: i64 = 30;
pub const LEAGUE_MOST: usize = 12;
pub const LEAGUE_LEAST: usize = 3;
/// A member whose freight falls under this share of its sea's busiest port's has seen the trade move away.
const AWAY: f64 = 0.1;
/// The years a league's embargo lasts; the leagues that ended kept in the list (the living are kept besides).
pub const GRUDGE_YEARS: i64 = 5;
pub const LEAGUES_KEPT: usize = 64;

/// Why a town left a league: its town fell or left the sea's ports, a war between two members' realms (the realm that
/// left, the realm it fought), the sea's trade moved away from it, or its realm was put out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Parting { Fell(usize), War(usize, usize), Away, Out(usize) }

/// What the leagues did this year, for the criers: a league rose; one shut a realm's harbours (and whether for a forced
/// loan, and the member towns it put out); one ended, and why.
#[derive(Clone, Debug, PartialEq)]
pub enum LeagueNews { Rose(usize), Shut(usize, bool, Vec<usize>), Ended(usize, Parting) }

/// A town offers as food what it holds above this many years of its need.
const FED: f64 = 1.06;

/// The grain a town offers the market this year: its own (the grain share of what it holds above `FED` of its need)
/// and its merchants' store (rules 24). The market reads both as what the town makes; the land's year takes what was
/// sold of it from each in proportion (`economy.rs` `town_year`).
pub fn grain_on_offer(s: &crate::people::Town) -> (f64, f64) {
    let fish = if s.port { 0.3 } else { 0.0 };
    ((s.food - FED * s.pop.max(0.0)).max(0.0) * (0.85 - fish), s.merchant_grain.max(0.0))
}

/// A town's market: what it holds, what it asks, and how it fared this year.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Market {
    pub town: usize,
    pub stock: Goods,
    /// Gold a load here; nought for a good neither wanted, made nor asked for here.
    pub price: Goods,
    /// What is asked of this market in a year: its own want and the want of every town that sent to it.
    pub demand: Goods,
    /// The price it is used to: its mean over about twenty years.
    pub norm: Goods,
    /// The share of its want of each good that was met this year (1 where it wants none).
    pub supply: Goods,
    /// Loads it sold to other towns this year and loads that reached it from them, and for each good the town it
    /// sent to this year (`NONE` where it sent to none): what the town's page and the chronicle name.
    pub sold: Goods,
    pub bought: Goods,
    pub from: Vec<usize>,
    /// The dealers' tenth of everything that entered this town this year, in gold: how much passes through it.
    pub through: f64,
    /// Gold: what it sold to other towns this year and what it bought from them, at the sellers' prices.
    pub sales: f64,
    pub purchases: f64,
    /// Gold: the carriage of what its quay sent out or took in this year, and of the sea crossing of what it landed.
    pub shipped: f64,
    /// Gold: the tolls it paid on what it bought this year (a town that barters pays none), what it would have bought
    /// in the year's last season at the sellers' prices and tolls but could not pay for, and the coin it took in less
    /// the coin it paid out (for what towns with coin bought of it, less what it bought with coin and its tolls, and
    /// the great market's grain).
    pub tolls: f64,
    pub short: f64,
    pub coin: f64,
    /// The year a price of this town was last told in the chronicle (`criers.rs`): a town's prices are told once in
    /// twenty years at most.
    pub told: i64,
    /// For each good, the way the town last bought it: the seller, the first town on the way from the buyer's side
    /// (`NONE` where the way leaves by its own quay), and the year. Kept until it buys by another way, so a price that
    /// rises can be told with its cause (`criers.rs`); empty in a world saved before rules 14.
    pub way: Vec<(usize, usize, i64)>,
    /// A bit for each good whose last way crossed a sea.
    pub by_sea: u32,
    /// A bit for each good the chronicle has told this town to sell far away: a new source is told once, ever.
    pub far: u32,
    /// Gold of sea carriage through its quay (`shipped`), smoothed over about ten years: how busy a port it is, for
    /// the leagues (`leagues_year`).
    pub busy: f64,
    /// The year it entered its sea's five busiest ports, unbroken since, or 0 while it is not among them.
    pub top: i64,
}

/// What a rule of comfort reads of a town's supply (rules 15): each a share of the town's want met this year, nought
/// to one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reads {
    /// The burghers' comforts: wine, spices, furs and silk, alike.
    Comforts,
    Wares,
    /// The seven luxuries, which a court shows off.
    Luxuries,
    Salt,
    Herbs,
    /// Timber and stone, as the people want them: three loads of timber to one of stone.
    Building,
}

impl Reads {
    pub fn of(self, m: &Market) -> f64 {
        let s = &m.supply.0;
        match self {
            Reads::Comforts => (s[WINE] + s[SPICES] + s[FURS] + s[SILK]) / 4.0,
            Reads::Wares => s[WARES],
            Reads::Luxuries => {
                let lux = (0..G).filter(|&g| GOODS[g].class == Class::Luxury);
                lux.clone().map(|g| s[g]).sum::<f64>() / lux.count() as f64
            }
            Reads::Salt => s[SALT],
            Reads::Herbs => s[HERBS],
            Reads::Building => (3.0 * s[TIMBER] + s[STONE]) / 4.0,
        }
    }
}

/// A sea is a place the word of prices passes through, with a price and no stock.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeaMarket { pub sea: i32, pub price: Goods }

/// One town's buying of one good from one seller this year.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lane {
    pub from: usize,
    pub to: usize,
    pub good: u8,
    pub links: u8,
    /// The first sea it crosses (`Map.sea_of`), or -1 for a road all the way.
    pub sea: i32,
    pub loads: f64,
    /// At the seller's asking price, in gold.
    pub value: f64,
    /// Tolls paid on the way, in gold.
    pub toll: f64,
    /// The share lost on the way to pirates and the wild.
    pub lost: f64,
    /// The towns along the way, from the seller to the buyer, with `NONE` where it crosses the sea: what a war or a
    /// blockade that shuts it is told to cut (`criers.rs`).
    pub way: Vec<usize>,
}

/// What a realm's towns sold and bought this year.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RealmTrade {
    pub realm: usize,
    /// Loads of each good its towns sold to towns of other realms, and bought from them.
    pub sold: Goods,
    pub bought: Goods,
    /// Gold: the same at the sellers' prices.
    pub exports: f64,
    pub imports: f64,
    /// Gold the tolls on loads entering its towns came to, and the carriage on them.
    pub customs: f64,
    pub freight: f64,
    /// A bit for each good its seat was supplied with: half its want met, or a year of it in store.
    pub supplied: u32,
    /// The realms its towns sold to or bought from this year.
    pub partners: u32,
    /// Its largest trading partners this year, by the worth of what crossed between them, largest first (`NONE` where
    /// it has fewer): the realms its lots may come from.
    pub top: [usize; LOT_PARTNERS],
}

/// Everything the markets keep. It is bounded by the living towns: a fallen town's market is dropped, the history is
/// four rings, the lanes are the busiest of one year. Nothing in it grows with the years.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trade {
    /// One for each living town, in the order of their ids.
    pub markets: Vec<Market>,
    pub seas: Vec<SeaMarket>,
    pub lanes: Vec<Lane>,
    /// One for each realm that holds a town.
    pub realms: Vec<RealmTrade>,
    /// This year's price of each good across the world, weighted by people, and the world's want of it.
    pub world: Goods,
    pub want: Goods,
    /// The year's books, in loads: made, used, sold from one town to another, spoiled, lost on the way, and what
    /// was held by markets whose towns fell. Made = used + spoiled + lost + dropped + the change in what is held.
    pub made: Goods,
    pub used: Goods,
    pub moved: Goods,
    pub spoiled: Goods,
    pub lost: Goods,
    pub dropped: Goods,
    /// Gold: everything sold from one town to another this year, at the sellers' prices.
    pub value: f64,
    /// The world price by year, by decade, by century and by millennium: four rings of `RING` at most.
    pub hist: Vec<Vec<Goods>>,
    /// Roads, harbours, sea lanes, and how many of them all are shut by war, siege, blockade or the gods (a quay no
    /// ship calls at is not counted shut).
    pub links: [u32; 4],
    /// Towns whose roads and quays are shut until a year (`godmode.rs` `close_road`).
    pub closed: Vec<(usize, i64)>,
    /// The gods' blights in force (`godmode.rs` `blight`).
    pub blights: Vec<Blight>,
    /// The year's lots: what singular things changed hands between realms (`Lot`), at most one of a kind between two
    /// realms. Cleared when the markets' year begins; the lots themselves move later in the year.
    pub lots: Vec<Lot>,
    /// Loads the gods put into markets since the markets' last year (`godmode.rs` `glut`), and those booked in this
    /// year's books: made + gift = used + spoiled + lost + dropped + the change in what is held.
    pub given: Goods,
    pub gift: Goods,
    /// The merchant families holding a busy market (`crafts.rs` `merchant_houses`, which alone writes it): the house,
    /// or NONE for a merchant who has none; the merchant who holds it for them; the market's town; and the year they
    /// began to hold one, unbroken since (or the year the crown last robbed them). A family that holds none is dropped,
    /// so it is bounded by the busy markets.
    pub houses: Vec<(usize, usize, usize, i64)>,
    /// The trade leagues (`leagues_year`): the living, one a sea at most, and the last `LEAGUES_KEPT` that ended.
    pub leagues: Vec<League>,
    /// The dearths at the realms' seats: (realm, good, the year it began, the year it was told or nought). One begins
    /// when a seat meets under a quarter of its want of a strategic good the year after its realm was supplied with it;
    /// it is dropped if the seat is supplied again before it is told, and kept thirty years once told (`criers.rs`).
    pub dearths: Vec<(usize, u8, i64, i64)>,
    /// Set, the market sleeps: `goods_year` does nothing. Not part of the world (tests and timings use it).
    pub asleep: bool,
    /// Set, the criers say nothing and remember nothing (`criers.rs`). Not part of the world: the tests use it to show
    /// that what the markets tell changes nothing else.
    pub quiet: bool,
    /// The seas and which of them touch. The map never changes, so it is found once and never written.
    pub chart: Option<Chart>,
    /// The lie of the living towns, kept until one is founded or falls. Never written.
    pub lie: Lie,
    /// Working arrays kept between years to spare their allocation. Never read before they are written.
    pub work: Work,
}

/// A trade league: ports of one sea, of two realms or more, that take no toll of each other's loads and sail in convoy
/// (`leagues_year`). It rises when three of the sea's five busiest ports have been among them thirty years and their
/// realms are at peace with each other, and it ends when it falls under three members.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct League {
    pub name: String,
    pub founded: i64,
    /// The year it broke up; 0 while it lives.
    pub ended: i64,
    /// The member with the most passing through it: where its merchants meet.
    pub seat: usize,
    /// Its towns, in id order, `LEAGUE_MOST` at most.
    pub members: Vec<usize>,
    /// Its sea (`Map.sea_of`).
    pub sea: i32,
    /// The good its members sold most of, by worth, the year it rose.
    pub good: u8,
    /// The realm whose harbours on its sea it has shut (NONE for none), and the last year they stay shut.
    pub grudge: usize,
    pub grudge_until: i64,
    /// The realms with a port on its sea that protected their own trade when it last looked, and those it saw before
    /// that still do (their ports shut or idle): one that begins to is the league's enemy.
    pub walled: Vec<usize>,
}

/// The named seas and the pairs of them that share a boundary, with the distance between their centres in cells.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart { pub seas: Vec<i32>, pub links: Vec<(u32, u32, f64)> }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way { Road, Quay, Sea }

/// A link between two places. Places are numbered: the living towns in id order, then the seas.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub a: u32,
    pub b: u32,
    pub way: Way,
    pub open: bool,
    /// Not open for want of ships (a quay no ship calls at, a sea no one can cross yet), and not shut by anyone.
    pub idle: bool,
    /// Gold to carry a load of bulk 1 along it.
    pub carriage: f64,
    /// The toll on a load entering `a`, and on one entering `b`, as a share of its worth.
    pub toll: [f64; 2],
    /// The share of a load lost on it.
    pub risk: f64,
    /// Loads of bulk 1 it carries in a season.
    pub room: f64,
}

/// The year's network: who is joined to whom, and on what terms.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Routes {
    /// The living towns, in id order: place `i` is town `towns[i]`.
    pub towns: Vec<usize>,
    /// The seas: place `towns.len() + i` is sea `seas[i]`.
    pub seas: Vec<i32>,
    /// Sorted: roads by their two places, then quays, then sea lanes.
    pub links: Vec<Link>,
    /// For each town under siege, the realm whose host besieges it (`NONE` for a rising's host).
    pub siege: Vec<Option<usize>>,
    /// The leagues' waters: the last `leagues.len()` places of `seas` are each a living league's (an index into
    /// `Trade.leagues`), a place on its sea joined only to its members' quays, where they take no toll of each other.
    pub leagues: Vec<usize>,
}

/// Within this many cells, two towns joined by a road meet without trade: market days, pilgrims, kin. It is as far as
/// a sickness went by road before rules 18, when every town this near caught it from its neighbour.
pub const NEAR: f64 = 12.0;

/// One way a town met another this year (`Ways`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Contact {
    /// The other town's place in `Ways.towns`.
    pub to: u32,
    /// A sea leg: ships sailed between the two this year, by however many seas. Otherwise a road.
    pub by_sea: bool,
    /// The meeting of neighbours on a road under `NEAR` cells: 1 on an open road, a half on one shut by a war or a
    /// siege (soldiers and those who flee still pass), none at a town the gods have shut.
    pub near: f64,
    /// Loads (of bulk 1) carried along it this year, both ways together.
    pub loads: f64,
}

/// The ways people and goods went between the living towns in a year: the roads and the sea legs the markets used,
/// with the loads they carried, and the roads between near neighbours. It is what a sickness travels by
/// (`populace.rs` `plague_year`). `goods_year` draws it once a year from its own routes and sales and keeps it in
/// `State.scratch`; it is never written to a snapshot, and a year that reads it first checks it was drawn that year.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ways {
    /// The year it was drawn for.
    pub year: i64,
    /// The living towns, in id order, when it was drawn: place `i` is town `towns[i]`.
    pub towns: Vec<usize>,
    /// Place `i`'s contacts are `contacts[start[i]..start[i + 1]]`, by the other place, a road before a sea leg.
    pub start: Vec<u32>,
    pub contacts: Vec<Contact>,
}

impl Ways {
    /// The contacts of a town: none for a town founded since it was drawn.
    pub fn of(&self, town: usize) -> &[Contact] {
        match self.towns.binary_search(&town) {
            Ok(i) => &self.contacts[self.start[i] as usize..self.start[i + 1] as usize],
            Err(_) => &[],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Work {
    stock: Vec<f64>, want: Vec<f64>, make: Vec<f64>, asked: Vec<f64>, target: Vec<f64>, rate: Vec<f64>, bought: Vec<f64>, used: Vec<f64>,
    cost: Vec<f64>, next: Vec<u32>, seller: Vec<u32>, len: Vec<u8>, kept: Vec<f64>, path: Vec<u32>, room: Vec<f64>,
    /// The tolls on each town's way to its seller of each good, as a share of the worth (nought for a town that barters).
    toll: Vec<f64>,
    /// The coin each town has taken in less what it has paid out in the year.
    coin: Vec<f64>,
    /// What each town may still spend this year, what it keeps back for the necessities still to buy this season (the
    /// sum, and each necessity's part), and the gold of purchases it could not pay for.
    purse: Vec<f64>, reserve: Vec<f64>, kept_back: Vec<f64>, short: Vec<f64>,
    /// How many times its ordinary want of each good that is not a necessity a town buys and uses this year, for the
    /// coin it holds (`spending`).
    scale: Vec<f64>,
    /// For each town and good: whether its seller had less to spare than it sent for in a season of the year; and, at
    /// the year's end, what was meant to be used of the market and what of it went without (`SHORT_READ`).
    dry: Vec<bool>,
    meant: Vec<f64>,
    unmet: Vec<f64>,
}

/// How a price stands to its base for a market holding `c` times its cover: a necessity's price answers a shortage
/// sharply (a tenth short is a third dearer, a half short more than five times), a comfort's gently.
pub fn curve(c: f64, need: bool) -> f64 {
    if need { let c = c.clamp(0.4, 2.5); 1.0 / (c * c * c.sqrt()) } else { (1.25 / (c + 0.25)).clamp(0.2, 5.0) }
}

/// The cover at which a market's own price would be `rel` times the base: what a buyer fills to at that landed cost.
fn cover_at(rel: f64, need: bool) -> f64 {
    if need { if rel >= 9.8 { 0.0 } else { rel.max(0.1).powf(-0.4).min(2.5) } } else { (1.25 / rel.max(0.2) - 0.25).clamp(0.0, 2.0) }
}

/// The share of its want a town uses of a good at `rel` times the base: people go without a dear comfort sooner
/// than a dear necessity.
fn thrift(rel: f64, need: bool) -> f64 {
    if need { (1.05 - 0.05 * rel).clamp(0.7, 1.0) } else { (1.25 - 0.25 * rel).clamp(0.4, 1.0) }
}

/// How much of a market's want that went without its price reads as cover it does not hold (rules 20, a half since
/// rules 21). A market is
/// short by the share of what was meant to be used of it this year that was not: its own people's want, filled or
/// not for any reason (no seller heard of, none to spare, no room on the road, no coin, lost on the way), and the want
/// of every town that sent to it, of which only what went without because it had none to spare counts as its own
/// shortage. Its cover reads half of that share less, so a town cut off from a necessity it buys is five and a half
/// times as dear as one that holds nothing and lacks nothing, and a comfort two thirds dearer. Rules 20 read a quarter,
/// which kept the trade of every year inside rules 19's spread; a half leaves it a little above, and lowers the unmet
/// want of salt below it (`PORT.md`, rules 20 and 21).
const SHORT_READ: f64 = 0.5;

/// What a town of a realm that strikes coin may spend in the year's market before it sells anything: its coin and
/// its credit (`CREDIT` of last year's income), less what it owes.
pub fn coin_purse(coin: Option<f64>, income: f64) -> f64 { coin.unwrap_or(0.0) + CREDIT * income.max(0.0) }

/// How many times its ordinary want of each good that is not a necessity a town buys and uses this year: one, and more
/// for coin it holds beyond `HOARD` of its income, of which it spends `SPEND` in the year, spread over those goods as
/// it wants them at its own prices (`value`, the gold its ordinary want of them would cost), and at most `SPEND_MOST`
/// times again. A town that holds no more than its reserve, or owes, buys as it always did.
pub fn spending(coin: Option<f64>, income: f64, value: f64) -> f64 {
    let spare = coin.unwrap_or(0.0) - HOARD * income.max(0.0);
    if spare <= 0.0 || value <= 0.0 { return 1.0; }
    1.0 + (SPEND * spare / value).min(SPEND_MOST)
}

/// The lowest a price falls: where a market holds far more than is asked of it.
fn floor(g: usize) -> f64 { GOODS[g].base * if GOODS[g].need { curve(2.5, true) } else { 0.2 } }

/// The seas of the map and which touch (a walk of every cell: done once for a world).
pub fn sea_chart(st: &State) -> Chart {
    let (h, w) = (st.map.h, st.map.w);
    let sea = |i: usize| if st.map.terrain.v[i] == OCEAN { st.map.sea_of.v[i] } else { -1 };
    let most = (0..h * w).map(sea).max().unwrap_or(-1);
    if most < 0 { return Chart::default(); }
    let mut seen = vec![false; most as usize + 1];
    for i in 0..h * w { let s = sea(i); if s >= 0 { seen[s as usize] = true; } }
    let seas: Vec<i32> = (0..=most).filter(|&s| seen[s as usize]).collect();
    let mut ix = vec![NO; most as usize + 1];
    for (i, &s) in seas.iter().enumerate() { ix[s as usize] = i as u32; }
    let n = seas.len();
    let mut centre = vec![(0.0f64, 0.0f64, 0.0f64); n];
    let mut touch = vec![false; n * n];
    for r in 0..h { for c in 0..w {
        let x = sea(r * w + c);
        if x < 0 { continue; }
        let a = ix[x as usize] as usize;
        centre[a].0 += r as f64; centre[a].1 += c as f64; centre[a].2 += 1.0;
        if c + 1 < w { let y = sea(r * w + c + 1); if y >= 0 && y != x { let b = ix[y as usize] as usize; touch[a.min(b) * n + a.max(b)] = true; } }
        if r + 1 < h { let y = sea((r + 1) * w + c); if y >= 0 && y != x { let b = ix[y as usize] as usize; touch[a.min(b) * n + a.max(b)] = true; } }
    } }
    let mut links = vec![];
    for a in 0..n { for b in a + 1..n { if touch[a * n + b] {
        let (ca, cb) = (centre[a], centre[b]);
        links.push((a as u32, b as u32, (ca.0 / ca.2 - cb.0 / cb.2).hypot(ca.1 / ca.2 - cb.1 / cb.2)));
    } } }
    Chart { seas, links }
}

/// Where the living towns stand to each other: which are joined by road and how far apart, and the sea each stands
/// by. It follows from the towns' places alone, which never change, so it is kept until a town is founded or falls.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lie {
    /// The living towns it was drawn for, in id order.
    pub towns: Vec<usize>,
    /// Roads: two places and the cells between them, sorted.
    pub roads: Vec<(u32, u32, f64)>,
    /// For each town, the sea within three cells of it (an index into the chart's seas), if there is one.
    pub sea: Vec<u32>,
}

/// The lie of the living towns (`Lie`). Each town is joined to its nearest towns on the same landmass, found through
/// a grid of buckets as wide as the reach, so it costs the towns and not the towns squared.
pub fn lie(st: &State, chart: &Chart) -> Lie {
    let (h, w) = (st.map.h, st.map.w);
    let towns: Vec<usize> = (0..st.towns.len()).filter(|&t| st.towns[t].alive).collect();
    let b = REACH as usize;
    let (bh, bw) = (h / b + 1, w / b + 1);
    let mut bucket: Vec<Vec<u32>> = vec![vec![]; bh * bw];
    let at: Vec<(f64, f64, i32)> = towns.iter().map(|&t| (st.towns[t].pos.0 as f64, st.towns[t].pos.1 as f64, st.towns[t].landmass)).collect();
    for (i, p) in at.iter().enumerate() { bucket[(p.0 as usize / b).min(bh - 1) * bw + (p.1 as usize / b).min(bw - 1)].push(i as u32); }
    let mut pairs: Vec<(u32, u32)> = vec![];
    for (i, p) in at.iter().enumerate() {
        let (br, bc) = ((p.0 as usize / b).min(bh - 1), (p.1 as usize / b).min(bw - 1));
        let mut near = [(f64::MAX, NO); NEAREST];
        for rr in br.saturating_sub(1)..(br + 2).min(bh) { for cc in bc.saturating_sub(1)..(bc + 2).min(bw) { for &o in &bucket[rr * bw + cc] {
            let q = at[o as usize];
            if o as usize == i || q.2 != p.2 { continue; }
            let d2 = (q.0 - p.0) * (q.0 - p.0) + (q.1 - p.1) * (q.1 - p.1);
            if d2 > REACH * REACH { continue; }
            let mut x = (d2, o);
            for slot in near.iter_mut() { if x.0 < slot.0 || (x.0 == slot.0 && x.1 < slot.1) { std::mem::swap(&mut x, slot); } }
        } } }
        for x in near { if x.1 != NO { pairs.push(((i as u32).min(x.1), (i as u32).max(x.1))); } }
    }
    pairs.sort_unstable();
    pairs.dedup();
    let roads = pairs.iter().map(|&(x, z)| { let (p, q) = (at[x as usize], at[z as usize]); (x, z, ((p.0 - q.0) * (p.0 - q.0) + (p.1 - q.1) * (p.1 - q.1)).sqrt()) }).collect();
    let sea = towns.iter().map(|&t| {
        let pos = st.towns[t].pos;
        let (r0, c0) = (pos.0.saturating_sub(3), pos.1.saturating_sub(3));
        for r in r0..(pos.0 + 4).min(h) { for c in c0..(pos.1 + 4).min(w) {
            if st.map.terrain.at(r, c) == OCEAN { return chart.seas.binary_search(&st.map.sea_of.at(r, c)).map(|i| i as u32).unwrap_or(NO); }
        } }
        NO
    }).collect();
    Lie { towns, roads, sea }
}

/// The year's roads, quays and sea lanes, from the living towns: the lie of the towns found afresh, then the terms
/// of each link. It reads the world and changes nothing. (It does not read the map of owners, which by the time the
/// land's year runs may still name a town that has fallen: every town here is checked alive.)
pub fn routes(st: &State, chart: &Chart) -> Routes { routes_on(st, chart, &lie(st, chart)) }

/// The year's terms on a lie of the towns that is still true (`lie.towns` are exactly the living towns).
fn routes_on(st: &State, chart: &Chart, lie: &Lie) -> Routes {
    let y = st.year;
    let towns = &lie.towns;
    let nt = towns.len();
    let nk = st.realms.len();
    let np = st.cultures.len();
    let has = |what: &[&str]| -> Vec<bool> { (0..np).map(|p| what.iter().any(|x| st.cultures[p].innovations.contains(x))).collect() };
    let (coined, sailing, faring) = (has(&["Coinage"]), has(&["Longships", "Carrack Hulls", "Sea Charts", "Galleon Yards"]), has(&["Carrack Hulls", "Sea Charts", "Galleon Yards"]));
    let of = |v: &[bool]| -> Vec<bool> { st.realms.iter().map(|k| v.get(k.people).copied().unwrap_or(false)).collect() };
    let (coin, sails, far) = (of(&coined), of(&sailing), of(&faring));
    // towns under siege, and towns the gods have shut
    let mut shut = vec![false; nt];
    let mut siege: Vec<Option<usize>> = vec![None; nt];
    // (a late world keeps hundreds of hosts before walls, so a host asks the cells about it which town stands
    // there, and not every town how far it is: the nearest within two and a half cells, as it was)
    let mut by_cell: Vec<(usize, usize)> = vec![];
    for a in st.armies.iter().filter(|a| a.siege > 0.0) {
        if by_cell.is_empty() {
            by_cell = (0..nt).map(|i| { let p = st.towns[towns[i]].pos; (p.0 * st.map.w + p.1, i) }).collect();
            by_cell.sort_unstable();
        }
        let mut near: Option<(f64, usize)> = None;
        for r in a.pos.0.saturating_sub(2)..(a.pos.0 + 3).min(st.map.h) {
            for c in a.pos.1.saturating_sub(2)..(a.pos.1 + 3).min(st.map.w) {
                let d = (r as f64 - a.pos.0 as f64).hypot(c as f64 - a.pos.1 as f64);
                if d > 2.5 { continue; }
                let cell = r * st.map.w + c;
                for &(_, i) in by_cell[by_cell.partition_point(|x| x.0 < cell)..].iter().take_while(|x| x.0 == cell) {
                    if st.towns[towns[i]].realm != a.realm && near.is_none_or(|n| d.total_cmp(&n.0).then(i.cmp(&n.1)).is_lt()) { near = Some((d, i)); }
                }
            }
        }
        if let Some((_, i)) = near { shut[i] = true; siege[i].get_or_insert(a.realm); }
    }
    for &(t, until) in &st.trade.closed { if until >= y { if let Ok(i) = towns.binary_search(&t) { shut[i] = true; } } }
    // the leagues: the league of each member town, and the realms each has shut out of its sea
    let mut fellow = vec![NO; nt];
    let mut shut_out: Vec<(usize, i32)> = vec![];
    for (li, l) in st.trade.leagues.iter().enumerate().filter(|x| x.1.ended == 0) {
        for &t in &l.members { if let Ok(i) = towns.binary_search(&t) { fellow[i] = li as u32; } }
        if l.grudge != NONE && l.grudge_until >= y { shut_out.push((l.grudge, l.sea)); }
    }
    // the realms the gods forbid to trade with each other: the roads between them are shut
    let banned = st.embargoes();
    let shock: Vec<bool> = st.realms.iter().map(|k| k.trade_shock > y).collect();
    let tariff: Vec<f64> = st.realms.iter().map(|k| if k.trade_protectionist { 0.10 } else { 0.03 }).collect();
    let safe: Vec<f64> = towns.iter().map(|&t| 1.0 - (0.25 * st.towns[t].threat).min(0.4)).collect();
    let mut links: Vec<Link> = Vec::with_capacity(lie.roads.len() + nt / 4 + chart.links.len());

    for &(x, z, d) in &lie.roads {
        let (i, j) = (x as usize, z as usize);
        let (ta, tb) = (&st.towns[towns[i]], &st.towns[towns[j]]);
        let (ra, rb) = (ta.realm, tb.realm);
        let abroad = ra != rb;
        let war = abroad && (st.war[ra][rb] || (!banned.is_empty() && banned.binary_search(&(ra.min(rb), ra.max(rb))).is_ok()));
        let cold = abroad && !war && st.relation[ra][rb] < -60.0;
        let bound = abroad && (st.realms[ra].overlord == rb || st.realms[rb].overlord == ra);
        // members of one league take no toll of each other
        let fellows = fellow[i] != NO && fellow[i] == fellow[j];
        let into = |k: usize| if !abroad || bound || fellows || !coin[k] { 0.0 } else if cold { 0.10 } else { tariff[k] };
        let mut room = ROAD_ROOM * (ta.pop.max(0.0) * tb.pop.max(0.0)).sqrt() * safe[i] * safe[j];
        if cold { room *= 0.5; }
        if shock[ra] || shock[rb] { room *= 0.5; }
        if !coin[ra] || !coin[rb] { room *= 0.5; }
        links.push(Link { a: x, b: z, way: Way::Road, open: !war && !shut[i] && !shut[j], idle: false, carriage: ROAD_COST * d, toll: [into(ra), into(rb)],
                          risk: (0.05 * (ta.threat + tb.threat)).min(0.3), room });
    }

    // quays: each port to the sea it stands on. A realm that cannot sail is served by the best-shipped realm of its
    // sea, at a third of that realm's room and half as much again in carriage.
    let ns = chart.seas.len();
    let harbour = crate::stewardship::BUILDINGS.iter().position(|x| x.0 == "Harbour");
    let mut ports = vec![0.0f64; nk];
    for &t in towns { if st.towns[t].port { ports[st.towns[t].realm] += 1.0; } }
    let mut quays: Vec<(usize, usize, f64)> = vec![];        // (place of the port, sea, its own room)
    let mut best = vec![0.0f64; ns];
    let mut deep = vec![false; ns];
    for (i, &t) in towns.iter().enumerate() {
        let s = &st.towns[t];
        if !s.port || lie.sea[i] == NO { continue; }
        let si = lie.sea[i] as usize;
        let k = s.realm;
        let level = harbour.map(|b| s.bld[b] as f64).unwrap_or(0.0);
        let own = if sails[k] { QUAY_ROOM * (st.realms[k].merchants.max(0.0) / ports[k].max(1.0)).min(4.0) * (1.0 + st.realms[k].ship_tier as f64) * (1.0 + 0.5 * level) } else { 0.0 };
        best[si] = best[si].max(own);
        deep[si] |= far[k];
        quays.push((i, si, own));
    }
    let first_quay = links.len();
    for &(i, si, own) in &quays {
        let s = &st.towns[towns[i]];
        let k = s.realm;
        let level = harbour.map(|b| s.bld[b] as f64).unwrap_or(0.0);
        let (mut room, carriage) = if sails[k] { (own, QUAY_COST) } else { (best[si] / 3.0, 1.5 * QUAY_COST) };
        if shock[k] { room *= 0.5; }
        // a league's ships sail in convoy: half what pirates and sea beasts take
        let lost = (st.piracy.get(k).copied().unwrap_or(0.0) + st.sea_terror.get(k).copied().unwrap_or(0.0)) * if fellow[i] != NO { 0.5 } else { 1.0 };
        let dues = if level > 0.0 { 0.01 } else { 0.0 } + if coin[k] { tariff[k] } else { 0.0 };
        let barred = st.realms[k].blockaded > y || shut[i] || shut_out.contains(&(k, chart.seas[si]));
        links.push(Link { a: i as u32, b: (nt + si) as u32, way: Way::Quay, open: !barred && room > 0.0, idle: !barred && room <= 0.0, carriage,
                          toll: [dues, 0.0], risk: lost.clamp(0.0, 0.5), room });
    }
    // the leagues' waters: a place of each living league with two open quays among its members on its sea, joined to
    // each of them by a quay on the terms of its own, but with no toll and no dues
    let mut seas = chart.seas.clone();
    let mut leagues = vec![];
    for (li, l) in st.trade.leagues.iter().enumerate().filter(|x| x.1.ended == 0) {
        let on: Vec<Link> = links[first_quay..].iter().filter(|q| q.open && fellow[q.a as usize] == li as u32 && chart.seas[q.b as usize - nt] == l.sea).cloned().collect();
        if on.len() < 2 { continue; }
        let place = (nt + seas.len()) as u32;
        for q in on { links.push(Link { b: place, toll: [0.0, 0.0], ..q }); }
        seas.push(l.sea);
        leagues.push(li);
    }
    // sea lanes: between seas that touch, once a realm on either can sail out of sight of land
    for &(a, b, d) in &chart.links {
        let sailed = deep[a as usize] || deep[b as usize];
        links.push(Link { a: nt as u32 + a, b: nt as u32 + b, way: Way::Sea, open: sailed, idle: !sailed, carriage: SEA_COST * d, toll: [0.0, 0.0], risk: 0.0, room: f64::MAX });
    }
    Routes { towns: towns.clone(), seas, links, siege, leagues }
}

/// The year's `Ways` from its routes (`rt`, drawn on `lie`, so its first links are the lie's roads in order), the loads
/// carried along each of its links (`flow`, by link; empty when the markets sleep) and the sea legs sailed, as (place,
/// place, loads) in any order. A road joins two towns if they are near neighbours or if it carried anything; a town
/// the gods have shut (`Trade.closed`) meets no one by road, and its quays are shut, so no ship reaches it either.
pub fn ways_of(st: &State, rt: &Routes, lie: &Lie, flow: &[f64], legs: &mut [(u32, u32, f64)]) -> Ways {
    let y = st.year;
    let nt = rt.towns.len();
    let mut closed = vec![false; nt];
    for &(t, until) in &st.trade.closed { if until >= y { if let Ok(i) = rt.towns.binary_search(&t) { closed[i] = true; } } }
    let mut all: Vec<(u32, Contact)> = Vec::with_capacity(2 * lie.roads.len() + 2 * legs.len());
    for (k, &(a, b, d)) in lie.roads.iter().enumerate() {
        let l = &rt.links[k];
        debug_assert!(l.way == Way::Road && l.a == a && l.b == b);
        if closed[a as usize] || closed[b as usize] { continue; }
        let near = if d >= NEAR { 0.0 } else if l.open { 1.0 } else { 0.5 };
        let loads = flow.get(k).copied().unwrap_or(0.0);
        if near <= 0.0 && loads <= 0.0 { continue; }
        all.push((a, Contact { to: b, by_sea: false, near, loads }));
        all.push((b, Contact { to: a, by_sea: false, near, loads }));
    }
    // stable, so the loads of one pair are summed in the order the sales were walked
    legs.sort_by_key(|x| (x.0, x.1));
    let mut k = 0;
    while k < legs.len() {
        let (a, b) = (legs[k].0, legs[k].1);
        let mut loads = 0.0;
        while k < legs.len() && (legs[k].0, legs[k].1) == (a, b) { loads += legs[k].2; k += 1; }
        if a == b || loads <= 0.0 { continue; }
        all.push((a, Contact { to: b, by_sea: true, near: 0.0, loads }));
        all.push((b, Contact { to: a, by_sea: true, near: 0.0, loads }));
    }
    all.sort_unstable_by_key(|x| (x.0, x.1.to, x.1.by_sea));
    let mut start = Vec::with_capacity(nt + 1);
    let mut at = 0;
    for i in 0..nt as u32 {
        start.push(at as u32);
        while at < all.len() && all[at].0 == i { at += 1; }
    }
    start.push(all.len() as u32);
    Ways { year: y, towns: rt.towns.clone(), start, contacts: all.into_iter().map(|x| x.1).collect() }
}

impl State {
    /// For each realm, whether its people strike coin (Coinage): its towns pay in coin and on credit, and levy tolls.
    pub fn coined(&self) -> Vec<bool> {
        self.realms.iter().map(|k| self.cultures.get(k.people).is_some_and(|c| c.innovations.contains("Coinage"))).collect()
    }

    /// The year's routes (`routes`), with the seas found if they have not been.
    pub fn trade_routes(&self) -> Routes {
        match &self.trade.chart { Some(c) => routes(self, c), None => routes(self, &sea_chart(self)) }
    }

    /// This year's `Ways` when the markets have not drawn them (they sleep): the roads between near neighbours, and
    /// no trade.
    pub fn ways_now(&self) -> Ways {
        let chart = match &self.trade.chart { Some(c) => c.clone(), None => sea_chart(self) };
        let lie = lie(self, &chart);
        let rt = routes_on(self, &chart, &lie);
        ways_of(self, &rt, &lie, &[], &mut [])
    }

    /// The cells of each resource in each town's land, as `land_year` counts them for the land's year.
    pub fn deposit_counts(&self) -> Vec<Vec<(usize, u32)>> {
        let mut res: Vec<Vec<(usize, u32)>> = vec![vec![]; self.towns.len()];
        for i in 0..self.map.h * self.map.w {
            let (o, r) = (self.owner.v[i], self.res_grid.v[i]);
            if o < 0 || r < 0 { continue; }
            let v = &mut res[o as usize];
            match v.iter_mut().find(|x| x.0 == r as usize) { Some(x) => x.1 += 1, None => v.push((r as usize, 1)) }
        }
        res
    }

    /// The market of a town, if it stands.
    pub fn market_of(&self, town: usize) -> Option<&Market> {
        self.trade.markets.binary_search_by(|m| m.town.cmp(&town)).ok().map(|i| &self.trade.markets[i])
    }

    /// Each listed town's share of what `r` reads, less the mean of it over the listed towns that have a market
    /// (weighted by their people where `by_people`): how far the town stands above or below the world. A rule of
    /// comfort adds a weight times this, so the mean town feels nothing, and only who feels it changes. Nought for a
    /// town without a market, and for every town while the markets sleep. Read after the markets' year.
    pub fn above_mean(&self, towns: &[usize], r: Reads, by_people: bool) -> Vec<f64> {
        if self.trade.asleep { return vec![0.0; towns.len()]; }
        let shares: Vec<Option<(f64, f64)>> = towns.iter().map(|&t| self.market_of(t).map(|m| (r.of(m), if by_people { self.towns[t].pop.max(0.0) } else { 1.0 }))).collect();
        let (mut sum, mut weight) = (0.0, 0.0);
        for &(x, w) in shares.iter().flatten() { sum += x * w; weight += w; }
        if weight <= 0.0 { return vec![0.0; towns.len()]; }
        let mean = sum / weight;
        shares.iter().map(|x| x.map_or(0.0, |(x, _)| x - mean)).collect()
    }

    /// What every town wants of every good this year and what it makes, into the working arrays (`[good * towns + town]`).
    fn wants_and_makes(&self, towns: &[usize], markets: &[Market], res: &[Vec<(usize, u32)>], want: &mut [f64], make: &mut [f64]) {
        let nt = towns.len();
        let of: Vec<Option<usize>> = RESOURCES.iter().map(|r| good_of(r.name)).collect();
        let at_war: Vec<bool> = self.war.iter().map(|row| row.iter().any(|&x| x)).collect();
        for (i, &t) in towns.iter().enumerate() {
            let s = &self.towns[t];
            let k = &self.realms[s.realm];
            let pop = s.pop.max(0.0);
            let known = s.cls[0].0 + s.cls[1].0 + s.cls[2].0;
            let cls = if known > 0.0 { [s.cls[0].0, s.cls[1].0, s.cls[2].0] } else { [pop, 0.0, 0.0] };
            let seat = if s.capital { (pop / 2000.0).clamp(0.5, 4.0) } else { 0.0 };
            let sk = s.skill.unwrap_or([0.4; 7]);
            let hands = 1.0 - s.labour_short.clamp(0.0, 0.5);
            for g in 0..G {
                let d = &GOODS[g];
                want[g * nt + i] = (cls[0] * d.want[0] + cls[1] * d.want[1] + cls[2] * d.want[2]) / 1000.0 + seat * d.seat;
                make[g * nt + i] = 0.0;
            }
            for &(r, cells) in res.get(t).map(|v| v.as_slice()).unwrap_or(&[]) {
                if let Some(g) = of.get(r).copied().flatten() {
                    make[g * nt + i] += cells as f64 * GOODS[g].per_cell * (0.6 + 0.8 * sk[if GOODS[g].mined { 1 } else { 0 }]) * hands;
                }
            }
            // the foods: a year's flow. What a town holds above its need is on offer; what it lacks, it wants, to a
            // tenth of its need at most. Which of it is grain, fish or meat is a fixed split.
            let spare = (s.food - FED * pop).max(0.0);
            let short = (pop - s.food - s.granary.unwrap_or(0.0)).max(0.0).min(BOUGHT_MOST * pop);
            let fish = if s.port { 0.3 } else { 0.0 };
            for (g, share, lack) in [(GRAIN, 0.85 - fish, 0.6), (FISH, fish, 0.2), (MEAT, 0.15, 0.2)] {
                make[g * nt + i] = spare * share;
                want[g * nt + i] = short * lack;
            }
            // and its merchants' store of grain (rules 24), on offer with it
            let (own, merchants) = grain_on_offer(s);
            if merchants > 0.0 { make[GRAIN * nt + i] = own + merchants; }
            // what institutions want on top of what people do
            let crowd = s.crowded.clamp(0.0, 1.0);
            let sick = s.sick_now.clamp(0.0, 1.0);
            want[TIMBER * nt + i] += 20.0 * crowd * pop / 1000.0;
            want[STONE * nt + i] += 10.0 * crowd * pop / 1000.0;
            want[MANA_CRYSTALS * nt + i] += 0.01 * s.jobs[6].max(0.0);
            want[HERBS * nt + i] *= 1.0 + 3.0 * sick;
            want[POTIONS * nt + i] += 2.0 * sick * pop / 1000.0;
            want[SCROLLS * nt + i] += 0.5 * s.threat.clamp(0.0, 2.0) * pop / 1000.0;
            // the crown's smiths send to its seat for iron, a load for each piece they forged last year
            if s.capital { want[IRON * nt + i] += IRON_A_PIECE * k.made.len() as f64; }
            if at_war.get(s.realm).copied().unwrap_or(false) { want[IRON * nt + i] *= 1.5; want[ARMS * nt + i] *= 2.0; }
            // what hands make
            let bench = s.jobs[2].max(0.0) * (0.6 + 0.8 * sk[2]);
            make[WARES * nt + i] = 1.2 * bench;
            let metal = make[IRON * nt + i] > 0.0 || make[COPPER * nt + i] > 0.0
                || markets.get(i).is_some_and(|m| m.town == t && (m.supply.0[IRON] >= 0.5 || m.supply.0[COPPER] >= 0.5) && m.price.0[IRON] + m.price.0[COPPER] > 0.0);
            if metal { make[ARMS * nt + i] = 0.04 * bench; }
            // what the crown holds above its own use is offered at its seat
            if s.capital {
                make[POTIONS * nt + i] += 0.1 * (k.potions - 30.0).max(0.0);
                make[SCROLLS * nt + i] += 0.05 * k.scrolls.iter().sum::<f64>().max(0.0);
                make[DRAGONBONE * nt + i] += 0.05 * k.dragonbone as f64;
            }
        }
    }

    /// The markets' year. Called from the land's year after grain has moved by the realm's carts and before the
    /// towns eat, with the land's own count of each town's deposits. It writes `self.trade` and the towns' coin, and
    /// nothing else.
    pub fn goods_year(&mut self, res: &[Vec<(usize, u32)>]) {
        if self.trade.asleep { return; }
        if self.trade.chart.is_none() { self.trade.chart = Some(sea_chart(self)); }
        let y = self.year;
        self.trade.closed.retain(|c| c.1 >= y);
        self.trade.blights.retain(|b| b.until >= y);
        if !self.trade.lie.towns.iter().copied().eq((0..self.towns.len()).filter(|&t| self.towns[t].alive)) {
            self.trade.lie = lie(self, self.trade.chart.as_ref().unwrap());
        }
        let rt = routes_on(self, self.trade.chart.as_ref().unwrap(), &self.trade.lie);
        let (nt, ns) = (rt.towns.len(), rt.seas.len());
        let n = nt + ns;
        let season = 1.0 / SEASONS as f64;

        // 1. open: the markets are the living towns, in id order
        let mut tr = std::mem::take(&mut self.trade);
        tr.dropped = Goods::default();
        {
            let towns = &self.towns;
            let dropped = &mut tr.dropped;
            tr.markets.retain(|m| { let keep = towns.get(m.town).is_some_and(|t| t.alive); if !keep { for g in 0..G { dropped.0[g] += m.stock.0[g]; } } keep });
            for (at, &t) in rt.towns.iter().enumerate() {
                if tr.markets.get(at).is_none_or(|m| m.town != t) { tr.markets.insert(at, Market { town: t, supply: Goods([1.0; G]), ..Default::default() }); }
            }
        }
        debug_assert!(tr.markets.len() == nt);
        // the gods' gifts since last year are already in the markets' stocks: they are this year's to book
        tr.gift = std::mem::take(&mut tr.given);
        tr.lots.clear();
        let mut w = std::mem::take(&mut tr.work);
        for v in [&mut w.stock, &mut w.want, &mut w.make, &mut w.asked, &mut w.target, &mut w.rate, &mut w.bought, &mut w.used, &mut w.kept, &mut w.meant, &mut w.unmet] { v.clear(); v.resize(G * nt, 0.0); }
        w.dry.clear(); w.dry.resize(G * nt, false);
        w.cost.clear(); w.cost.resize(G * n, f64::INFINITY);
        w.next.clear(); w.next.resize(G * n, NO);
        w.seller.clear(); w.seller.resize(G * nt, NO);
        w.len.clear(); w.len.resize(G * nt, 0);
        w.path.clear(); w.path.resize(G * nt * HOPS, NO);
        w.toll.clear(); w.toll.resize(G * nt, 0.0);
        // the purses: a town of a realm that strikes coin may spend its coin and its credit, and what it sells as the
        // year goes on. One that barters pays in kind and is held to no purse: before Coinage the world's coin sums to
        // nought, so a purse would only say who owes whom, and it starved the market (rules 19 notes in `PORT.md`)
        let coined = self.coined();
        let barter: Vec<bool> = rt.towns.iter().map(|&t| !coined[self.towns[t].realm]).collect();
        w.purse.clear();
        w.purse.extend(rt.towns.iter().map(|&t| { let s = &self.towns[t]; coin_purse(s.coin, s.income) }));
        w.coin.clear(); w.coin.resize(nt, 0.0);
        for v in [&mut w.reserve, &mut w.short] { v.clear(); v.resize(nt, 0.0); }
        let needs: Vec<usize> = (0..G).filter(|&g| GOODS[g].need).collect();
        w.kept_back.clear(); w.kept_back.resize(needs.len() * nt, 0.0);

        // 2. want and make
        self.wants_and_makes(&rt.towns, &tr.markets, res, &mut w.want, &mut w.make);
        // the gods' blights halve what is made of a good on a landmass or by a sea: a share of each season's making, so
        // what a town would hold and the price it asks are as before (halving `make` itself would halve the stock a
        // town keeps too, and a town already holding that much would make nothing at all)
        let mut blighted: Vec<f64> = vec![];
        for b in &tr.blights {
            if blighted.is_empty() { blighted = vec![1.0; G * nt]; }
            let g = b.good as usize;
            if g >= G { continue; }
            let sea = tr.chart.as_ref().and_then(|c| c.seas.binary_search(&b.sea).ok()).map_or(NO, |x| x as u32);
            for i in 0..nt {
                let on_land = b.land >= 0 && self.towns[rt.towns[i]].landmass == b.land;
                let on_sea = sea != NO && tr.lie.sea.get(i) == Some(&sea);
                if on_land || on_sea { blighted[g * nt + i] *= BLIGHTED; }
            }
        }
        // the realms the gods forbid to trade with each other: no load is sold from a town of one to a town of the other
        let banned = self.embargoes();
        let realm_at: Vec<usize> = if banned.is_empty() { vec![] } else { rt.towns.iter().map(|&t| self.towns[t].realm).collect() };
        // what its coin adds to what a town buys and uses: the gold its ordinary want of the goods that are not
        // necessities would cost at its own prices (the base where it has none), against the coin it holds
        w.scale.clear();
        w.scale.extend(rt.towns.iter().enumerate().map(|(i, &t)| {
            let m = &tr.markets[i];
            let value: f64 = (0..G).filter(|&g| !GOODS[g].need).map(|g| w.want[g * nt + i] * if m.price.0[g] > 0.0 { m.price.0[g] } else { GOODS[g].base }).sum();
            if barter[i] { 1.0 } else { spending(self.towns[t].coin, self.towns[t].income, value) }
        }));
        for (i, m) in tr.markets.iter().enumerate() { for g in 0..G { w.stock[g * nt + i] = m.stock.0[g]; } }

        // the open links, as plain columns
        let open: Vec<&Link> = rt.links.iter().filter(|l| l.open).collect();
        let open_ix: Vec<usize> = (0..rt.links.len()).filter(|&k| rt.links[k].open).collect();
        let ne = open.len();
        let la: Vec<u32> = open.iter().map(|l| l.a).collect();
        let lb: Vec<u32> = open.iter().map(|l| l.b).collect();
        let carriage: Vec<f64> = open.iter().map(|l| l.carriage).collect();
        let up_a: Vec<f64> = open.iter().map(|l| (1.0 + l.toll[0] + l.risk) / DEALT).collect();
        let up_b: Vec<f64> = open.iter().map(|l| (1.0 + l.toll[1] + l.risk) / DEALT).collect();
        let kept: Vec<f64> = open.iter().map(|l| 1.0 - l.risk).collect();
        w.room.clear(); w.room.resize(ne, 0.0);
        // a quay into a league's waters shares the room of its port's own quay: a league adds no ships to a harbour
        let real = n - rt.leagues.len();
        let mut quay_of = vec![NO; nt];
        for (e, l) in open.iter().enumerate() { if l.way == Way::Quay && (l.b as usize) < real { quay_of[l.a as usize] = e as u32; } }
        let slot: Vec<usize> = open.iter().enumerate().map(|(e, l)| if l.way == Way::Quay && l.b as usize >= real && quay_of[l.a as usize] != NO { quay_of[l.a as usize] as usize } else { e }).collect();

        let mut sells = [false; G];
        let (mut made, mut used, mut moved, mut spoiled, mut lost) = ([0.0f64; G], [0.0f64; G], [0.0f64; G], [0.0f64; G], [0.0f64; G]);
        for g in 0..G {
            let d = &GOODS[g];
            let (stock, want, make) = (&w.stock[g * nt..(g + 1) * nt], &w.want[g * nt..(g + 1) * nt], &w.make[g * nt..(g + 1) * nt]);
            let cost = &mut w.cost[g * n..(g + 1) * n];
            let next = &mut w.next[g * n..(g + 1) * n];
            // 3. ask: a seller makes the good or holds more than its cover of it, and asks its price
            for i in 0..nt {
                if make[i] > 0.0 || stock[i] > (d.cover + season) * want[i] + 1e-9 {
                    let m = &tr.markets[i];
                    cost[i] = if m.price.0[g] > 0.0 { m.price.0[g] } else { d.base * curve((stock[i] + make[i]) / (d.cover * m.demand.0[g].max(want[i])).max(1e-9), d.need) };
                    sells[g] = true;
                }
            }
            if !sells[g] { continue; }
            // 4. word: the least a load would cost landed, told along every open link, in place
            for telling in 0..TELLINGS {
                let mut changed = false;
                for e in 0..ne {
                    // told down the list of links and then back up it, which carries word farther in a telling
                    let e = if telling % 2 == 0 { e } else { ne - 1 - e };
                    let (a, b) = (la[e] as usize, lb[e] as usize);
                    let carry = carriage[e] * d.bulk;
                    let va = (cost[b] + carry) * up_a[e];
                    if va < cost[a] { cost[a] = va; next[a] = e as u32; changed = true; }
                    let vb = (cost[a] + carry) * up_b[e];
                    if vb < cost[b] { cost[b] = vb; next[b] = e as u32; changed = true; }
                }
                if !changed { break; }
            }
            // each town's way to its seller, walked once for the year
            for i in 0..nt {
                let at = g * nt + i;
                let rel = if cost[i].is_finite() { cost[i] } else if tr.markets[i].price.0[g] > 0.0 { tr.markets[i].price.0[g] } else { d.base } / d.base;
                let th = thrift(rel, d.need);
                // what it uses and buys: its want, more for the coin it holds where the good is not a necessity
                let wanted = if d.need { want[i] } else { want[i] * w.scale[i] };
                w.rate[at] = th * wanted * season;
                if wanted <= 0.0 || next[i] == NO { continue; }
                let (mut cur, mut len, mut keep, mut ok, mut toll) = (i, 0usize, 1.0f64, true, 0.0f64);
                while next[cur] != NO {
                    if len == HOPS { ok = false; break; }
                    let e = next[cur] as usize;
                    let other = if la[e] as usize == cur { lb[e] as usize } else { la[e] as usize };
                    if cost[other] >= cost[cur] { ok = false; break; }
                    w.path[at * HOPS + len] = e as u32;
                    keep *= kept[e];
                    // the load enters `cur` by this link, and pays the toll of the town it enters
                    if cur < nt { toll += open[e].toll[if la[e] as usize == cur { 0 } else { 1 }]; }
                    len += 1;
                    cur = other;
                }
                if !ok || cur >= nt || len == 0 || keep <= 0.0 { continue; }
                if !banned.is_empty() { let (a, b) = (realm_at[i], realm_at[cur]); if banned.binary_search(&(a.min(b), a.max(b))).is_ok() { continue; } }
                w.seller[at] = cur as u32;
                w.len[at] = len as u8;
                w.kept[at] = keep;
                w.toll[at] = if barter[i] { 0.0 } else { toll };
                w.asked[g * nt + cur] += wanted;
                w.target[at] = (cover_at(rel, d.need) * d.cover + th * season) * wanted;
            }
        }

        // 5. the seasons: make, send, use
        let order = loading_order();
        let start = if nt > 0 { y.rem_euclid(nt as i64) as usize } else { 0 };
        for season_at in 0..SEASONS {
            for g in 0..G {
                let lifted = GOODS[g].per_cell > 0.0;
                for i in 0..nt {
                    let at = g * nt + i;
                    if w.make[at] <= 0.0 { continue; }
                    let p = tr.markets[i].price.0[g];
                    let lift = if lifted && p > 0.0 { (p / GOODS[g].base).clamp(0.5, 2.0) } else { 1.0 };
                    let most = (3.0 * w.want[at]).max(2.0 * w.make[at]);
                    let cut = if blighted.is_empty() { 1.0 } else { blighted[at] };
                    let m = (w.make[at] * lift * season * cut).min((most - w.stock[at]).max(0.0));
                    w.stock[at] += m;
                    made[g] += m;
                }
            }
            for e in 0..ne { w.room[e] = open[e].room; }
            // what each town keeps back this season for the necessities it has still to buy: bread before silk, as far
            // as it can tell what its bread will cost. Released good by good as each comes to be bought
            w.reserve.iter_mut().for_each(|v| *v = 0.0);
            for (j, &g) in needs.iter().enumerate() {
                for i in 0..nt {
                    let at = g * nt + i;
                    let s = w.seller[at];
                    let r = if !sells[g] || s == NO { 0.0 } else { (w.target[at] - w.stock[at]).max(0.0) / w.kept[at] * w.cost[g * n + s as usize] * (1.0 + w.toll[at]) };
                    w.kept_back[j * nt + i] = r;
                    w.reserve[i] += r;
                }
            }
            let last = season_at + 1 == SEASONS;
            for &g in &order {
                if !sells[g] { continue; }
                let d = &GOODS[g];
                let bulky = d.bulk >= FINE;
                let need = needs.iter().position(|&x| x == g);
                for j in 0..nt {
                    let i = if start + j < nt { start + j } else { start + j - nt };
                    if let Some(k) = need { w.reserve[i] -= w.kept_back[k * nt + i]; }
                    let at = g * nt + i;
                    let s = w.seller[at];
                    if s == NO { continue; }
                    let lack = w.target[at] - w.stock[at];
                    if lack <= 1e-9 { continue; }
                    let from = g * nt + s as usize;
                    let spare = w.stock[from] - (d.cover + season) * w.want[from];
                    // the seller has less to spare than this town sends for: what it goes without is the seller's too
                    if spare < lack / w.kept[at] - 1e-9 { w.dry[at] = true; }
                    if spare <= 1e-9 { continue; }
                    let mut x = (lack / w.kept[at]).min(spare);
                    let path = &w.path[at * HOPS..at * HOPS + w.len[at] as usize];
                    if bulky {
                        let mut room = f64::MAX;
                        for &e in path { room = room.min(w.room[slot[e as usize]]); }
                        x = x.min(room / d.bulk);
                        if x <= 1e-9 { continue; }
                    }
                    // coin: a town with coin pays the seller's price for each load sent, and the tolls, out of what it
                    // can spend less what it keeps back; what it could not pay for in the last season is its shortfall of
                    // the year. Its seller takes the price in coin, whether or not the seller's realm strikes any. A town
                    // that barters pays in kind, and no coin moves
                    if !barter[i] {
                        let price = w.cost[g * n + s as usize];
                        let unit = price * (1.0 + w.toll[at]);
                        let can = w.purse[i] - w.reserve[i];
                        if x * unit > can {
                            let y = (can / unit).max(0.0);
                            if last { w.short[i] += (x - y) * unit; }
                            x = y;
                            if x <= 1e-9 { continue; }
                        }
                        w.purse[i] -= x * unit;
                        w.purse[s as usize] += x * price;
                    }
                    if bulky { for &e in path { w.room[slot[e as usize]] -= x * d.bulk; } }
                    w.stock[from] -= x;
                    w.stock[at] += x * w.kept[at];
                    w.bought[at] += x;
                    lost[g] += x * (1.0 - w.kept[at]);
                }
            }
            for g in 0..G { for i in 0..nt {
                let at = g * nt + i;
                let u = w.stock[at].min(w.rate[at]);
                if u > 0.0 { w.stock[at] -= u; w.used[at] += u; used[g] += u; }
            } }
        }

        // 6 to 8. the year's end: keep, price, and the books
        let nk = self.realms.len();
        let mut slot = vec![NO; nk];
        // what each realm's seat was supplied with last year, for the criers
        let supplied: Vec<(usize, u32)> = tr.realms.iter().map(|r| (r.realm, r.supplied)).collect();
        tr.realms.clear();
        for &t in &rt.towns {
            let k = self.towns[t].realm;
            if slot[k] == NO { slot[k] = 0; }
        }
        for k in 0..nk { if slot[k] != NO { slot[k] = tr.realms.len() as u32; tr.realms.push(RealmTrade { realm: k, top: [NONE; LOT_PARTNERS], ..Default::default() }); } }
        for m in tr.markets.iter_mut() {
            (m.through, m.sales, m.purchases, m.shipped, m.tolls) = (0.0, 0.0, 0.0, 0.0, 0.0);
            m.sold = Goods::default(); m.bought = Goods::default(); m.from.clear(); m.from.resize(G, NONE);
        }
        let mut sales: Vec<(f64, u32, u8)> = vec![];
        let mut pairs: Vec<(u32, u32, f64)> = vec![];
        let mut heard = Heard { supplied, siege: rt.siege.clone(), ..Default::default() };
        let mut value = 0.0;
        let node_realm = |i: usize| self.towns[rt.towns[i]].realm;
        // what the year's sales carried along each link, and between the towns either side of each sea crossed (`Ways`)
        let mut flow = vec![0.0f64; rt.links.len()];
        let mut legs: Vec<(u32, u32, f64)> = vec![];
        for g in 0..G {
            if !sells[g] { continue; }
            let d = &GOODS[g];
            let cost = &w.cost[g * n..(g + 1) * n];
            for i in 0..nt {
                let at = g * nt + i;
                let x = w.bought[at];
                if x <= 0.0 { continue; }
                let s = w.seller[at] as usize;
                let worth = cost[s] * x;
                moved[g] += x;
                value += worth;
                tr.markets[s].sold.0[g] += x;
                tr.markets[s].sales += worth;
                tr.markets[i].bought.0[g] += x * w.kept[at];
                tr.markets[i].purchases += worth;
                tr.markets[i].tolls += w.toll[at] * worth;
                if !barter[i] { w.coin[s] += worth; w.coin[i] -= worth * (1.0 + w.toll[at]); }
                tr.markets[i].from[g] = rt.towns[s];
                let (ks, kb) = (node_realm(s), node_realm(i));
                if ks != kb {
                    let (sells, buys) = (slot[ks] as usize, slot[kb] as usize);
                    tr.realms[sells].sold.0[g] += x;
                    tr.realms[sells].exports += worth;
                    tr.realms[buys].bought.0[g] += x * w.kept[at];
                    tr.realms[buys].imports += worth;
                    pairs.push((sells.min(buys) as u32, sells.max(buys) as u32, worth));
                }
                // the way back from the buyer: at each link the load entered `cur`, and the buyer paid the toll there
                // (none if it barters) to `cur`'s crown. What a ship earns on a quay goes to that port, and what it
                // earns at sea to the port it lands at (the last town passed on the way back)
                let pays = if barter[i] { 0.0 } else { 1.0 };
                let (mut cur, mut carrier, mut port) = (i, kb, i);
                let (mut via, mut sea) = (None, -1);
                let (carried, mut ashore) = (x * d.bulk, NO);
                for &e in &w.path[at * HOPS..at * HOPS + w.len[at] as usize] {
                    let e = e as usize;
                    let l = open[e];
                    let other = if la[e] as usize == cur { lb[e] as usize } else { la[e] as usize };
                    via.get_or_insert(if other < nt { rt.towns[other] } else { NONE });
                    if other >= nt && sea < 0 { sea = rt.seas[other - nt]; }
                    let fare = l.carriage * d.bulk * x;
                    if cur < nt {
                        carrier = node_realm(cur);
                        port = cur;
                        tr.markets[cur].through += (1.0 - DEALT) * worth;
                        tr.realms[slot[carrier] as usize].customs += pays * l.toll[if la[e] as usize == cur { 0 } else { 1 }] * worth;
                    }
                    match l.way {
                        Way::Road => flow[open_ix[e]] += carried,
                        Way::Quay => tr.markets[if cur < nt { cur } else { other }].shipped += fare,
                        Way::Sea => tr.markets[port].shipped += fare,
                    }
                    tr.realms[slot[carrier] as usize].freight += fare;
                    if cur < nt && other >= nt { ashore = cur as u32; }
                    else if cur >= nt && other < nt && ashore != NO { legs.push((ashore.min(other as u32), ashore.max(other as u32), carried)); ashore = NO; }
                    cur = other;
                }
                sales.push((worth, at as u32, g as u8));
                heard.ways.push((i as u32, g as u8, rt.towns[s], via.unwrap_or(NONE), sea >= 0));
                if w.len[at] as usize > crate::criers::FAR { heard.far.push((s as u32, g as u8, i as u32, w.len[at], sea, x)); }
            }
        }
        heard.makes = (0..nt).map(|i| (0..G).filter(|&g| w.make[g * nt + i] > 0.0).fold(0u32, |b, g| b | 1 << g)).collect();
        // each realm's partners: the other realms its towns sold to or bought from, and the largest of them by worth
        pairs.sort_by_key(|a| (a.0, a.1));
        let mut merged: Vec<(u32, u32, f64)> = vec![];
        for p in pairs { match merged.last_mut() { Some(m) if (m.0, m.1) == (p.0, p.1) => m.2 += p.2, _ => merged.push(p) } }
        let mut by: Vec<Vec<(f64, usize)>> = vec![vec![]; tr.realms.len()];
        for &(a, b, v) in &merged {
            let (a, b) = (a as usize, b as usize);
            tr.realms[a].partners += 1; tr.realms[b].partners += 1;
            by[a].push((v, tr.realms[b].realm)); by[b].push((v, tr.realms[a].realm));
        }
        for (r, list) in tr.realms.iter_mut().zip(by.iter_mut()) {
            list.sort_by(|x, z| z.0.total_cmp(&x.0).then(x.1.cmp(&z.1)));
            for (j, &(_, k)) in list.iter().take(LOT_PARTNERS).enumerate() { r.top[j] = k; }
        }
        // the busiest lanes of the year
        let busiest = |a: &(f64, u32, u8), b: &(f64, u32, u8)| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1));
        if sales.len() > LANES { sales.select_nth_unstable_by(LANES, busiest); sales.truncate(LANES); }
        sales.sort_unstable_by(busiest);
        tr.lanes.clear();
        for &(worth, at, g) in &sales {
            let (at, g) = (at as usize, g as usize);
            let i = at - g * nt;
            let (mut cur, mut sea, mut toll) = (i, -1, 0.0);
            let mut way = vec![rt.towns[i]];
            for &e in &w.path[at * HOPS..at * HOPS + w.len[at] as usize] {
                let e = e as usize;
                let other = if la[e] as usize == cur { lb[e] as usize } else { la[e] as usize };
                if cur < nt && !barter[i] { toll += open[e].toll[if la[e] as usize == cur { 0 } else { 1 }] * worth; }
                if other >= nt && sea < 0 { sea = rt.seas[other - nt]; }
                if other < nt { way.push(rt.towns[other]); } else if way.last() != Some(&NONE) { way.push(NONE); }
                cur = other;
            }
            way.reverse();
            tr.lanes.push(Lane { from: rt.towns[w.seller[at] as usize], to: rt.towns[i], good: g as u8, links: w.len[at], sea, loads: w.bought[at], value: worth, toll, lost: 1.0 - w.kept[at], way });
        }
        // 9. coin: each town's moves by what towns with coin bought of it, less what it bought with coin and the tolls
        // it paid on the way (which its crowns take in, `trade_year`). What one pays another takes, so only the tolls
        // leave the towns
        for (i, m) in tr.markets.iter_mut().enumerate() {
            m.short = w.short[i];
            m.coin = w.coin[i];
            if m.coin != 0.0 { let c = &mut self.towns[m.town].coin; *c = Some(c.unwrap_or(0.0) + m.coin); }
        }
        // what each market was meant to supply this year and what of it went without (`SHORT_READ`): its own people's
        // use, at the price they faced, and the use of every town that sent to it; their want that went without is its
        // shortage only where it had none to spare
        for g in 0..G {
            for i in 0..nt {
                let at = g * nt + i;
                let meant = SEASONS as f64 * w.rate[at];
                let unmet = (meant - w.used[at]).max(0.0);
                w.meant[at] += meant;
                w.unmet[at] += unmet;
                let s = w.seller[at];
                if s != NO {
                    let sa = g * nt + s as usize;
                    w.meant[sa] += meant;
                    if w.dry[at] { w.unmet[sa] += unmet; }
                }
            }
        }
        // each market: what is asked of it, its price, what spoils
        let (mut people, mut world, mut wanted) = ([0.0f64; G], [0.0f64; G], [0.0f64; G]);
        for (i, m) in tr.markets.iter_mut().enumerate() {
            let pop = self.towns[m.town].pop.max(0.0);
            for g in 0..G {
                let d = &GOODS[g];
                let at = g * nt + i;
                let (want, make) = (w.want[at], w.make[at]);
                // what is asked of it: its own want as it bought and used, and what others sent for. Its supply is still
                // read against its ordinary want, so a rich town is not counted short of what it buys for its coin
                let asked = if d.need { want } else { want * w.scale[i] } + w.asked[at];
                m.demand.0[g] = if m.demand.0[g] > 0.0 { m.demand.0[g] + SMOOTH * (asked - m.demand.0[g]) } else { asked };
                // what it holds against what is asked of it, less the share of what was meant to be used of it that
                // went without: a town that used all it got holds nothing at the year's end, short or fed
                let short = if w.meant[at] > 1e-12 { (w.unmet[at] / w.meant[at]).clamp(0.0, 1.0) } else { 0.0 };
                let fresh = if m.demand.0[g] > 1e-12 {
                    d.base * curve((w.stock[at] + want * season) / (d.cover * m.demand.0[g]) * (1.0 - SHORT_READ * short), d.need)
                } else if make > 0.0 { floor(g) } else { 0.0 };
                let p = &mut m.price.0[g];
                *p = if *p > 0.0 && fresh > 0.0 { *p + SMOOTH * (fresh - *p) } else { fresh };
                m.norm.0[g] = if *p <= 0.0 { 0.0 } else if m.norm.0[g] > 0.0 { m.norm.0[g] + (*p - m.norm.0[g]) / 20.0 } else { *p };
                m.supply.0[g] = if want > 0.0 { (w.used[at] / want).min(1.0) } else { 1.0 };
                let gone = w.stock[at] * (1.0 - d.keep);
                spoiled[g] += gone;
                m.stock.0[g] = w.stock[at] - gone;
                wanted[g] += want;
                if *p > 0.0 { people[g] += pop; world[g] += pop * *p; }
            }
        }
        for g in 0..G { tr.world.0[g] = if people[g] > 0.0 { world[g] / people[g] } else { 0.0 }; }
        tr.want = Goods(wanted);
        (tr.made, tr.used, tr.moved, tr.spoiled, tr.lost, tr.value) = (Goods(made), Goods(used), Goods(moved), Goods(spoiled), Goods(lost), value);
        // the seas' prices, for the books (not the leagues' waters)
        tr.seas.clear();
        for (i, &sea) in rt.seas[..ns - rt.leagues.len()].iter().enumerate() {
            let mut p = Goods::default();
            for g in 0..G { let c = w.cost[g * n + nt + i]; if c.is_finite() { p.0[g] = c; } }
            tr.seas.push(SeaMarket { sea, price: p });
        }
        // what each realm's seat is supplied with
        for r in tr.realms.iter_mut() {
            let cap = self.capital_of(r.realm);
            if cap == NONE { continue; }
            if let Ok(i) = tr.markets.binary_search_by(|m| m.town.cmp(&cap)) {
                let m = &tr.markets[i];
                for g in 0..G { if w.want[g * nt + i] > 0.0 && (m.supply.0[g] >= 0.5 || m.stock.0[g] >= w.want[g * nt + i]) { r.supplied |= 1 << g; } }
            }
        }
        // the history: four rings
        if tr.hist.len() != 4 { tr.hist = vec![vec![]; 4]; }
        for (ring, every) in [(0, 1), (1, 10), (2, 100), (3, 1000)] {
            if y % every != 0 { continue; }
            let h = &mut tr.hist[ring];
            h.push(tr.world);
            if h.len() > RING { let over = h.len() - RING; h.drain(..over); }
        }
        let count = |way: Way| rt.links.iter().filter(|l| l.way == way).count() as u32;
        tr.links = [count(Way::Road), count(Way::Quay), count(Way::Sea), rt.links.iter().filter(|l| !l.open && !l.idle).count() as u32];
        tr.work = w;
        self.trade = tr;
        self.scratch.ways = ways_of(self, &rt, &self.trade.lie, &flow, &mut legs);
        // 9. the leagues: they read the year's freight and write only the markets' standing and the leagues
        let news = self.leagues_year();
        // 10. news: what the year's markets give the chronicle to tell. It reads what is above and writes only the
        // chronicle and the markets' memory of what was told
        self.cry(heard);
        for n in news { self.cry_league(n); }
    }

    /// The leagues' year (`League`), after the markets': each port's freight is smoothed and the five busiest of each
    /// sea marked; each living league punishes a realm that robbed its merchants or walled its trade, loses members
    /// that fell, fought each other or lost their trade, takes in ports that have been among the busiest thirty years,
    /// and ends under three; a sea with none raises one from its busiest ports where three or more of two realms or
    /// more have been among them thirty years at peace with each other. It draws from neither generator, and returns
    /// what happened for the chronicle.
    pub fn leagues_year(&mut self) -> Vec<LeagueNews> {
        let y = self.year;
        let mut news = vec![];
        let Some(chart_seas) = self.trade.chart.as_ref().map(|c| c.seas.clone()) else { return news };
        let ns = chart_seas.len();
        // 1. the ports' freight, and each sea's five busiest
        let mut ports: Vec<Vec<usize>> = vec![vec![]; ns];        // markets of the ports on each sea, busiest first
        {
            let tr = &mut self.trade;
            for m in tr.markets.iter_mut() { m.busy += (m.shipped - m.busy) / BUSY_YEARS; }
            for (i, &t) in tr.lie.towns.iter().enumerate() {
                let s = tr.lie.sea.get(i).copied().unwrap_or(NO);
                if s != NO && self.towns[t].port && tr.markets.get(i).is_some_and(|m| m.town == t) { ports[s as usize].push(i); } else if let Some(m) = tr.markets.get_mut(i) { m.top = 0; }
            }
            for p in ports.iter_mut() {
                p.sort_by(|&a, &b| tr.markets[b].busy.total_cmp(&tr.markets[a].busy).then(a.cmp(&b)));
                for (r, &i) in p.iter().enumerate() {
                    let m = &mut tr.markets[i];
                    if r < LEAGUE_TOP && m.busy > 0.0 { if m.top == 0 { m.top = y; } } else { m.top = 0; }
                }
            }
        }
        let realm_of = |s: &State, i: usize| s.towns[s.trade.markets[i].town].realm;
        let at_war = |s: &State, a: usize, b: usize| a != b && s.war[a][b];
        // the crowns that took a forced loan last year (`stewardship.rs` `crisis` runs after the markets)
        let loans: Vec<usize> = self.stats_forced.iter().rev().take_while(|x| x.0 >= y - 1).filter(|x| x.0 == y - 1).map(|x| x.1).collect();
        let old = |s: &State, i: usize| s.trade.markets[i].top > 0 && y - s.trade.markets[i].top >= LEAGUE_YEARS;

        // 2. the living leagues
        for li in 0..self.trade.leagues.len() {
            if self.trade.leagues[li].ended != 0 { continue; }
            let Ok(si) = chart_seas.binary_search(&self.trade.leagues[li].sea) else { continue };
            let mut l = std::mem::take(&mut self.trade.leagues[li]);
            let on_sea: Vec<usize> = ports[si].iter().map(|&i| realm_of(self, i)).collect();
            let mut walled: Vec<usize> = on_sea.iter().copied().filter(|&k| self.realms[k].trade_protectionist && !self.realms[k].extinct).collect();
            walled.sort_unstable();
            walled.dedup();
            let mut members: Vec<usize> = l.members.iter().filter_map(|&t| self.trade.markets.binary_search_by(|m| m.town.cmp(&t)).ok()).collect();
            // it bites: a member's crown that robbed its merchants, or a realm of its sea that walled its trade
            if l.grudge_until < y {
                // (a member's own tariff touches no fellow member, whose loads it waives: it is an outsider's wall that
                // the league answers)
                let robbed = members.iter().map(|&i| realm_of(self, i)).find(|k| loans.contains(k));
                let walls = walled.iter().copied().find(|&k| !l.walled.contains(&k) && !members.iter().any(|&i| realm_of(self, i) == k));
                if let Some((k, loan)) = robbed.map(|k| (k, true)).or(walls.map(|k| (k, false))) {
                    l.grudge = k;
                    l.grudge_until = y + GRUDGE_YEARS;
                    let out: Vec<usize> = members.iter().map(|&i| self.trade.markets[i].town).filter(|&t| self.towns[t].realm == k).collect();
                    news.push(LeagueNews::Shut(li, loan, out));
                }
            }
            // a realm whose walls still stand is remembered while its ports are shut or idle, so the same walls are
            // not answered again when the five years end
            walled.extend(l.walled.iter().copied().filter(|&k| self.realms[k].trade_protectionist && !self.realms[k].extinct));
            walled.sort_unstable();
            walled.dedup();
            l.walled = walled;
            // members leave: a town that fell or left the sea's ports, a realm put out, a port whose trade went elsewhere
            let mut why = Parting::Away;
            let best = ports[si].first().map_or(0.0, |&i| self.trade.markets[i].busy);
            for t in l.members.iter().copied() {
                let i = self.trade.markets.binary_search_by(|m| m.town.cmp(&t)).ok();
                let gone = match i {
                    None => Some(Parting::Fell(t)),
                    Some(i) if !ports[si].contains(&i) => Some(Parting::Fell(t)),
                    Some(i) if l.grudge_until >= y && realm_of(self, i) == l.grudge => Some(Parting::Out(l.grudge)),
                    Some(i) if self.trade.markets[i].busy < AWAY * best => Some(Parting::Away),
                    _ => None,
                };
                if let Some(p) = gone { why = p; if let Some(i) = i { members.retain(|&x| x != i); } }
            }
            members.retain(|&i| ports[si].contains(&i));
            // a war between two members' realms: the realm with fewer members leaves (the later on a tie)
            loop {
                let realms: Vec<usize> = members.iter().map(|&i| realm_of(self, i)).collect();
                let Some((a, b)) = realms.iter().enumerate().find_map(|(x, &a)| realms[x + 1..].iter().find(|&&b| at_war(self, a, b)).map(|&b| (a, b))) else { break };
                let count = |k: usize| realms.iter().filter(|&&r| r == k).count();
                let (go, stay) = if count(a) < count(b) || (count(a) == count(b) && a > b) { (a, b) } else { (b, a) };
                members.retain(|&i| realm_of(self, i) != go);
                why = Parting::War(go, stay);
            }
            // ports that have been among the sea's busiest thirty years join, the busiest first
            for &i in &ports[si] {
                if members.len() >= LEAGUE_MOST { break; }
                let k = realm_of(self, i);
                if members.contains(&i) || !old(self, i) || (l.grudge_until >= y && k == l.grudge) || members.iter().any(|&m| at_war(self, k, realm_of(self, m))) { continue; }
                members.push(i);
            }
            members.sort_unstable();
            l.members = members.iter().map(|&i| self.trade.markets[i].town).collect();
            if members.len() < LEAGUE_LEAST {
                l.ended = y;
                news.push(LeagueNews::Ended(li, why));
            } else {
                l.seat = members.iter().map(|&i| &self.trade.markets[i]).max_by(|a, b| a.through.total_cmp(&b.through).then(b.town.cmp(&a.town))).map_or(l.seat, |m| m.town);
            }
            self.trade.leagues[li] = l;
        }

        // 3. a sea with no league, and none ended there within a generation, raises one from its busiest old ports
        for si in 0..ns {
            let sea = chart_seas[si];
            if self.trade.leagues.iter().any(|l| l.sea == sea && (l.ended == 0 || y - l.ended < LEAGUE_YEARS)) { continue; }
            let mut chosen: Vec<usize> = vec![];
            for &i in &ports[si] {
                if chosen.len() >= LEAGUE_TOP { break; }
                let k = realm_of(self, i);
                if old(self, i) && !chosen.iter().any(|&c| at_war(self, k, realm_of(self, c))) { chosen.push(i); }
            }
            let mut realms: Vec<usize> = chosen.iter().map(|&i| realm_of(self, i)).collect();
            realms.sort_unstable();
            realms.dedup();
            if chosen.len() < LEAGUE_LEAST || realms.len() < 2 { continue; }
            chosen.sort_unstable();
            let ms = &self.trade.markets;
            let seat = chosen.iter().map(|&i| &ms[i]).max_by(|a, b| a.through.total_cmp(&b.through).then(b.town.cmp(&a.town))).unwrap().town;
            let worth = |g: usize| chosen.iter().map(|&i| ms[i].sold.0[g] * ms[i].price.0[g]).sum::<f64>();
            let good = (0..G).max_by(|&a, &b| worth(a).total_cmp(&worth(b)).then(b.cmp(&a))).unwrap_or(0) as u8;
            let mut walled: Vec<usize> = ports[si].iter().map(|&i| realm_of(self, i)).filter(|&k| self.realms[k].trade_protectionist).collect();
            walled.sort_unstable();
            walled.dedup();
            let name = self.league_name(seat, sea);
            let members = chosen.iter().map(|&i| self.trade.markets[i].town).collect();
            self.trade.leagues.push(League { name, founded: y, ended: 0, seat, members, sea, good, grudge: NONE, grudge_until: 0, walled });
            news.push(LeagueNews::Rose(self.trade.leagues.len() - 1));
        }

        // 4. the list keeps the living and the last that ended
        let mut ended = self.trade.leagues.iter().filter(|l| l.ended != 0).count();
        while ended > LEAGUES_KEPT {
            let Some(first) = (0..self.trade.leagues.len()).filter(|&i| self.trade.leagues[i].ended != 0).min_by_key(|&i| (self.trade.leagues[i].ended, i)) else { break };
            self.trade.leagues.remove(first);
            for n in news.iter_mut() {
                match n { LeagueNews::Rose(x) | LeagueNews::Shut(x, _, _) | LeagueNews::Ended(x, _) => if *x > first { *x -= 1; } }
            }
            ended -= 1;
        }
        news
    }

    /// A league's name, from its seat and its sea: not one a living league bears, or one that ended within two
    /// centuries (an older name may be taken up again).
    fn league_name(&self, seat: usize, sea: i32) -> String {
        let town = &self.towns[seat].name;
        let water = self.sea_named(sea);
        let water = water.strip_prefix("the ").unwrap_or(&water).to_string();
        let forms = [format!("the League of {town}"), format!("the {water} League"), format!("the Compact of {town}")];
        let first = crate::prose::pick(self.year, seat, sea.max(0) as usize, forms.len());
        let taken = |n: &str| self.trade.leagues.iter().any(|l| l.name == n && (l.ended == 0 || self.year - l.ended < 200));
        (0..forms.len()).map(|j| forms[(first + j) % forms.len()].clone()).chain([format!("the New League of {town}"), format!("the New {water} League")])
            .find(|n| !taken(n)).unwrap_or_else(|| format!("the League of {town} of the year {}", self.year))
    }

    /// The great markets' grain (`economy.rs` `great_markets`) into the year's books, as `(seller, market town, loads)`:
    /// each load as sold by the town it came from to the market town at the seller's own price of grain (or the
    /// lowest grain is priced at, where it asks none), and across a border as the two realms' exports and imports. It
    /// is made, sold and used in the same year, so the books still balance. The great market buys over its whole
    /// landmass, along no link, so no lane, carriage or toll is counted. Called after the towns' bought food is on
    /// their tables: this grain is already in the market town's `food`.
    ///
    /// A market town of a realm that strikes coin pays for it in coin (rules 19) out of what its purse holds after the
    /// year's market, its coin and its credit; one that barters pays in kind. What it cannot pay for still comes to it,
    /// as all of it did before coin, so the grain a city lives on is not cut; each seller is paid the same share of its
    /// grain's worth, and what the city pays its sellers take, so no coin is made or lost.
    pub fn grain_market_books(&mut self, moves: &[(usize, usize, f64)]) {
        if self.trade.asleep { return; }
        let tr = &mut self.trade;
        let mut worths: Vec<f64> = Vec::with_capacity(moves.len());
        for &(from, to, x) in moves {
            worths.push(0.0);
            let (Ok(s), Ok(b)) = (tr.markets.binary_search_by(|m| m.town.cmp(&from)), tr.markets.binary_search_by(|m| m.town.cmp(&to))) else { continue };
            if x <= 0.0 { continue; }
            let p = tr.markets[s].price.0[GRAIN];
            let worth = x * if p > 0.0 { p } else { floor(GRAIN) };
            *worths.last_mut().unwrap() = worth;
            tr.made.0[GRAIN] += x;
            tr.used.0[GRAIN] += x;
            tr.moved.0[GRAIN] += x;
            tr.value += worth;
            tr.markets[s].sold.0[GRAIN] += x;
            tr.markets[s].sales += worth;
            tr.markets[b].bought.0[GRAIN] += x;
            tr.markets[b].purchases += worth;
            if tr.markets[b].from[GRAIN] == NONE { tr.markets[b].from[GRAIN] = from; }
            let (ks, kb) = (self.towns[from].realm, self.towns[to].realm);
            if ks == kb { continue; }
            let (Ok(rs), Ok(rb)) = (tr.realms.binary_search_by(|r| r.realm.cmp(&ks)), tr.realms.binary_search_by(|r| r.realm.cmp(&kb))) else { continue };
            tr.realms[rs].sold.0[GRAIN] += x;
            tr.realms[rs].exports += worth;
            tr.realms[rb].bought.0[GRAIN] += x;
            tr.realms[rb].imports += worth;
        }
        // the coin: each market town's grain at once, the share of it its purse covers. The moves are taken town by town
        // (a stable sort, so a town's own moves keep their order and every sum adds in the same order as before), not
        // by a scan of every move for every town.
        let mut order: Vec<usize> = (0..moves.len()).collect();
        order.sort_by_key(|&j| moves[j].1);
        for run in order.chunk_by(|&a, &b| moves[a].1 == moves[b].1) {
            let to = moves[run[0]].1;
            let owed: f64 = run.iter().map(|&j| worths[j]).sum();
            if owed <= 0.0 { continue; }
            let s = &self.towns[to];
            let coined = self.cultures.get(self.realms[s.realm].people).is_some_and(|c| c.innovations.contains("Coinage"));
            if !coined { continue; }
            let share = (coin_purse(s.coin, s.income) / owed).clamp(0.0, 1.0);
            if share <= 0.0 { continue; }
            for &j in run {
                let (from, v) = (moves[j].0, worths[j]);
                let paid = share * v;
                if paid <= 0.0 { continue; }
                let c = &mut self.towns[from].coin;
                *c = Some(c.unwrap_or(0.0) + paid);
                let c = &mut self.towns[to].coin;
                *c = Some(c.unwrap_or(0.0) - paid);
                for (t, v) in [(from, paid), (to, -paid)] { if let Ok(i) = tr.markets.binary_search_by(|m| m.town.cmp(&t)) { tr.markets[i].coin += v; } }
            }
        }
    }

    /// A realm's books of the year, if it holds a town.
    pub fn realm_trade(&self, k: usize) -> Option<&RealmTrade> {
        self.trade.realms.binary_search_by(|r| r.realm.cmp(&k)).ok().map(|i| &self.trade.realms[i])
    }

    /// The pairs of realms the gods forbid to trade with each other this year (`godmode.rs` `embargo`, a `Realm.mods`
    /// entry naming the other realm), each as (lesser, greater), sorted.
    pub fn embargoes(&self) -> Vec<(usize, usize)> {
        let y = self.year;
        let mut v: Vec<(usize, usize)> = vec![];
        for (k, r) in self.realms.iter().enumerate() {
            for m in r.mods.iter().filter(|m| m.0 == "embargo" && m.2 >= y) {
                let on = m.1 as usize;
                if on < self.realms.len() && on != k { v.push((k.min(on), k.max(on))); }
            }
        }
        v.sort_unstable();
        v.dedup();
        v
    }

    /// The realms a realm may take a lot of a kind from now: its largest trading partners this year that still stand,
    /// are not under the gods' embargo with it, and have not yet traded a lot of that kind with it this year (either
    /// way). Largest first; none while the markets sleep.
    pub fn lot_sellers(&self, k: usize, kind: u8) -> Vec<usize> {
        if self.trade.asleep { return vec![]; }
        let Some(r) = self.realm_trade(k) else { return vec![] };
        let banned = self.embargoes();
        r.top.iter().copied().filter(|&p| {
            p != NONE && p != k && p < self.realms.len() && !self.realms[p].extinct && banned.binary_search(&(k.min(p), k.max(p))).is_err()
                && !self.trade.lots.iter().any(|l| l.kind == kind && ((l.from == p && l.to == k) || (l.from == k && l.to == p)))
        }).collect()
    }

    /// The tariff a realm's crown takes on what enters it, as the roads toll it (`routes`): a tenth for a crown that
    /// protects its own, three in the hundred otherwise, and nothing for a people that has no coin.
    pub fn tariff_of(&self, k: usize) -> f64 {
        let r = &self.realms[k];
        if !self.cultures.get(r.people).is_some_and(|c| c.innovations.contains("Coinage")) { return 0.0; }
        if r.trade_protectionist { 0.10 } else { 0.03 }
    }
}
