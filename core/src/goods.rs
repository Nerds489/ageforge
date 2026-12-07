//! The goods that trade: a small fixed list, one row each, and no behaviour. `trade` runs the markets over it.
//!
//! A load of a food is one person's food for a year, the unit `Town.food` already uses. A load of anything else is
//! defined by its want: the table gives the loads a thousand people of each class want in a year. Prices are in
//! gold a load. The list is this module's own (not in `tables.rs`, which holds the tables ported from Python): a good names the deposit it
//! comes from by the resource's name, and `tests/trade.rs` fails if that name is no longer in `RESOURCES`.

use crate::snapshot::{Bad, Reader, Snap};

/// How many goods there are. The markets are arrays this wide.
pub const G: usize = 27;

/// One number for each good, in the order of `GOODS`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goods(pub [f64; G]);

impl Default for Goods {
    fn default() -> Self { Goods([0.0; G]) }
}

impl Goods {
    pub fn sum(&self) -> f64 { self.0.iter().sum() }
}

/// Written as a count and then the values, and read padded with noughts: a snapshot written when there were fewer
/// goods still opens, so a new good is a change of the rules and not of the snapshot's format.
impl Snap for Goods {
    fn put(&self, w: &mut Vec<u8>) { (G as u32).put(w); for x in &self.0 { x.put(w); } }
    fn get(r: &mut Reader) -> Result<Self, Bad> {
        let n = u32::get(r)? as usize;
        if n > 4096 { return Err(Bad); }
        let mut g = Goods::default();
        for i in 0..n { let x = f64::get(r)?; if i < G { g.0[i] = x; } }
        Ok(g)
    }
}

/// What kind of thing a good is: the Trade tab groups by it and the map colours by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class { Food, Staple, Material, Strategic, Luxury, Arcane, Made }

impl Class {
    pub fn name(self) -> &'static str {
        match self { Class::Food => "food", Class::Staple => "staple", Class::Material => "material", Class::Strategic => "strategic",
                     Class::Luxury => "luxury", Class::Arcane => "arcane", Class::Made => "made" }
    }
}

pub struct GoodDef {
    pub name: &'static str,
    pub class: Class,
    /// A necessity's price answers a shortage sharply, a comfort's gently (`trade::curve`).
    pub need: bool,
    /// Gold a load, where a market holds just its cover.
    pub base: f64,
    /// How much carrying a load takes. Under `FINE` a good never fills a cart or a hold.
    pub bulk: f64,
    /// Loads a thousand people want in a year: of the lower, the middle and the upper class.
    pub want: [f64; 3],
    /// Loads a realm's seat wants on top, for its court, its stables and its master smiths.
    pub seat: f64,
    /// The share of a stock still there a year on.
    pub keep: f64,
    /// The years of want a market likes to hold.
    pub cover: f64,
    /// The resource whose cells yield it (`tables::RESOURCES`), or nothing for a good that hands make.
    pub deposit: &'static str,
    /// Loads a cell of that resource yields in a year, at full work and the base price.
    pub per_cell: f64,
    /// Dug (the miners' skill) and not grown or gathered (the farmers').
    pub mined: bool,
}

/// A good lighter than this for its worth rides on any mule: it takes no room on a road or in a hold.
pub const FINE: f64 = 0.1;

pub const GRAIN: usize = 0;
pub const FISH: usize = 1;
pub const MEAT: usize = 2;
pub const SALT: usize = 3;
pub const WINE: usize = 4;
pub const SPICES: usize = 5;
pub const TIMBER: usize = 6;
pub const STONE: usize = 7;
pub const COPPER: usize = 8;
pub const IRON: usize = 9;
pub const HORSES: usize = 10;
pub const WAR_BEASTS: usize = 11;
pub const FURS: usize = 12;
pub const SILK: usize = 13;
pub const MANA_CRYSTALS: usize = 19;
pub const DRAGONBONE: usize = 20;
pub const HERBS: usize = 22;
pub const WARES: usize = 23;
pub const ARMS: usize = 24;
pub const POTIONS: usize = 25;
pub const SCROLLS: usize = 26;

const fn good(name: &'static str, class: Class, need: bool, base: f64, bulk: f64, want: [f64; 3], seat: f64, keep: f64, cover: f64,
              deposit: &'static str, per_cell: f64, mined: bool) -> GoodDef {
    GoodDef { name, class, need, base, bulk, want, seat, keep, cover, deposit, per_cell, mined }
}

/// The goods. The three foods are a year's flow (what a town has to spare this year, and what a hungry one lacks),
/// so nothing of them is kept over in a market: unsold grain is the seller's own granary's business.
pub const GOODS: [GoodDef; G] = [
    good("grain", Class::Food, true, 0.003, 1.0, [0.0; 3], 0.0, 0.0, 0.25, "", 0.0, false),
    good("fish", Class::Food, true, 0.003, 1.0, [0.0; 3], 0.0, 0.0, 0.25, "", 0.0, false),
    good("meat", Class::Food, true, 0.0045, 1.0, [0.0; 3], 0.0, 0.0, 0.25, "", 0.0, false),
    good("salt", Class::Staple, true, 0.012, 1.0, [20.0, 20.0, 20.0], 0.0, 1.0, 0.5, "salt", 250.0, true),
    good("wine", Class::Luxury, false, 0.015, 1.0, [4.0, 20.0, 60.0], 0.0, 0.9, 0.5, "wine", 60.0, false),
    good("spices", Class::Luxury, false, 0.3, 0.02, [0.1, 1.5, 8.0], 0.0, 0.9, 0.5, "spices", 6.0, false),
    good("timber", Class::Material, false, 0.002, 2.0, [30.0, 30.0, 30.0], 0.0, 0.95, 0.5, "timber", 150.0, false),
    good("stone", Class::Material, false, 0.0015, 3.0, [10.0, 10.0, 10.0], 0.0, 1.0, 0.5, "stone", 120.0, true),
    good("copper", Class::Material, false, 0.02, 0.5, [3.0, 3.0, 3.0], 0.0, 1.0, 0.5, "copper", 60.0, true),
    good("iron", Class::Strategic, false, 0.03, 0.5, [4.0, 4.0, 4.0], 0.0, 1.0, 0.5, "iron", 50.0, true),
    good("horses", Class::Strategic, false, 0.15, 0.3, [0.3, 2.0, 15.0], 5.0, 0.9, 0.5, "horses", 8.0, false),
    good("war beasts", Class::Strategic, false, 0.4, 0.3, [0.0; 3], 3.0, 0.9, 0.5, "war beasts", 3.0, false),
    good("furs", Class::Luxury, false, 0.06, 0.1, [0.8, 6.0, 20.0], 0.0, 0.9, 0.5, "furs", 30.0, false),
    good("silk", Class::Luxury, false, 0.25, 0.02, [0.05, 1.5, 9.0], 0.0, 0.95, 0.5, "silk", 8.0, false),
    good("amber", Class::Luxury, false, 0.2, 0.02, [0.05, 1.0, 5.0], 0.0, 1.0, 0.5, "amber", 5.0, true),
    good("ivory", Class::Luxury, false, 0.22, 0.05, [0.05, 1.0, 5.0], 0.0, 1.0, 0.5, "ivory", 6.0, false),
    good("gems", Class::Luxury, false, 0.6, 0.01, [0.0, 0.3, 2.0], 0.0, 1.0, 0.5, "gems", 4.0, true),
    good("brightsilver", Class::Strategic, false, 0.8, 0.2, [0.0; 3], 2.0, 1.0, 0.5, "brightsilver", 1.0, true),
    good("adamantine ore", Class::Strategic, false, 2.0, 0.2, [0.0; 3], 2.0, 1.0, 0.5, "adamantine ore", 1.0, true),
    good("mana crystals", Class::Arcane, false, 0.5, 0.05, [0.2, 0.2, 0.2], 5.0, 1.0, 0.5, "mana crystals", 5.0, true),
    good("dragonbone", Class::Arcane, false, 10.0, 0.2, [0.0; 3], 1.0, 1.0, 0.5, "dragonbone fossils", 0.5, true),
    good("ancient wood", Class::Material, false, 0.08, 1.5, [0.5, 0.5, 0.5], 5.0, 0.95, 0.5, "ancient wood", 4.0, false),
    good("herbs", Class::Arcane, false, 0.04, 0.1, [2.0, 2.0, 2.0], 0.0, 0.7, 0.5, "sacred grove", 60.0, false),
    good("wares", Class::Made, false, 0.01, 0.3, [60.0, 60.0, 60.0], 0.0, 0.9, 0.5, "", 0.0, false),
    good("arms", Class::Made, false, 0.06, 0.5, [2.0, 2.0, 2.0], 0.0, 0.97, 0.5, "", 0.0, false),
    good("potions", Class::Made, false, 0.1, 0.1, [0.0; 3], 2.0, 0.8, 0.5, "", 0.0, false),
    good("scrolls", Class::Made, false, 0.15, 0.02, [0.0; 3], 1.0, 0.85, 0.5, "", 0.0, false),
];

/// The good a resource's cells yield, by the resource's name.
pub fn good_of(resource: &str) -> Option<usize> {
    if resource.is_empty() { return None; }
    GOODS.iter().position(|g| g.deposit == resource)
}

/// The goods in the order a full road loads them: the dearest for its bulk first, so grain and stone wait.
pub fn loading_order() -> [usize; G] {
    let mut o: [usize; G] = std::array::from_fn(|i| i);
    o.sort_by(|&x, &y| (GOODS[y].base / GOODS[y].bulk).total_cmp(&(GOODS[x].base / GOODS[x].bulk)).then(x.cmp(&y)));
    o
}

/// The goods a realm cannot arm, mount or enchant without: those a supply stands in for a deposit of
/// (`supplied_with`).
pub fn strategic(g: usize) -> bool { matches!(GOODS[g].class, Class::Strategic) || g == MANA_CRYSTALS || g == TIMBER || g == DRAGONBONE }

/// Whether a supply mask (`Realm.supplied`, a bit for each good) stands in for a deposit of the named resource. Only a
/// strategic good does: gold and silver are no good, a sacred grove yields herbs and ancient wood is a material, so
/// those are held or not, as before rules 12.
pub fn supplied_with(supplied: u32, resource: &str) -> bool {
    good_of(resource).is_some_and(|g| strategic(g) && supplied & (1 << g) != 0)
}
