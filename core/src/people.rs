//! People, houses, towns and realms: the world's records, kept in vectors indexed by id.

use crate::rng::Pcg64;
use crate::tables::*;

pub const NONE: usize = usize::MAX;

#[derive(Clone)]
pub struct Character {
    pub id: usize,
    pub name: String,
    pub people: usize,
    pub realm: usize,
    pub female: bool,
    pub born: i64,
    pub house: usize,
    pub father: usize,
    pub mother: usize,
    pub spouse: usize,
    pub children: Vec<usize>,
    pub genetic: Vec<usize>,     // indexes into GENETIC
    pub latent: Vec<usize>,
    pub personality: Vec<usize>, // indexes into PERSONALITY
    pub attrs: [f64; 6],         // dip mar ste intr lrn lore
    pub prowess: f64,
    pub talent: f64,
    pub life: f64,
    pub classes: Vec<(usize, u32)>, // (index into CLASSES, levels)
    pub level: u32,
    pub xp: f64,
    pub hp: f64,
    pub renown: f64,
    pub branch: Vec<((usize, usize), u8)>,
    pub capstones: Vec<usize>,
    pub attributes: [f64; 8],
    pub skills: Vec<f64>,
    pub legacy: Vec<(usize, f64)>,
    pub legitimacy: Option<f64>,
    pub tyranny: f64,
    pub regnal: Option<String>,
    pub ruled: Option<(usize, i64, Option<i64>)>,
    pub gift: Option<usize>,
    pub religion: usize,
    pub hero: bool,
    pub undead: bool,
    pub built: u32,
    pub disgraced_until: i64,
    pub titles: Vec<String>,
    pub memories: Vec<(usize, &'static str, f64, f64, i64)>, // (about whom, why, value, decay, year), for opinion
    pub deeds: Vec<(&'static str, f64)>,
    pub perks: Vec<(usize, usize)>,        // (skill, perk index)
    pub skill_progress: [f64; 8],
    pub battle_arts: u32,
    pub lost_art: bool,
    pub custom: bool,
    pub concord: bool,
    pub health: f64,
    pub epithet: Option<String>,
    pub duchies: Vec<DKey>,
    pub op_bias: Option<f64>,
    pub view_noise: Option<[f64; 5]>,
    pub profession: Option<&'static str>,
    pub lordships: Vec<usize>,
    pub happy: f64,
    pub relations: Vec<(usize, bool)>,     // (whom, friend: true / rival: false)
    pub rival_ruler: usize,
    pub hooks: Vec<(usize, &'static str)>,
    pub rival: usize,
    // the heart
    pub stress: f64,
    pub loves: Vec<(usize, &'static str, f64)>,     // (whom, kind, strength)
    pub loved_by: Vec<usize>,
    pub vendettas: Vec<(usize, i64, String)>,       // (whom, year, whom they lost)
    pub grief: f64,
    pub coping: Vec<&'static str>,
    pub pet: Option<(&'static str, &'static str, i64, i64)>,  // kind, name, since, life
    pub orientation: u8,                            // 0 straight, 1 gay, 2 bi
    pub affair: usize,
    // crafts, the court and youth
    pub items: Vec<usize>,
    pub fame: Vec<(&'static str, f64)>,
    pub bounty: f64,
    pub jailed_until: i64,
    pub education: Option<(usize, usize)>,  // (focus: dip mar ste intr lrn, tier)
    pub ls_xp: f64,
    pub perk_list: Vec<(&'static str, &'static str, &'static str)>,
    pub practice: u32,
    pub tutored: f64,
    pub trained_in: Option<usize>,
    pub marks: Vec<&'static str>,
    pub clan: usize,
    pub element: Option<&'static str>,
    pub last_deed: Option<&'static str>,
    pub rite_ready: i64,
    pub peak_cr: f64,
    pub seal: Option<usize>,
    pub merit: f64,
    pub party: usize,
    pub pending: Option<(Vec<f64>, usize, f64)>,   // (what the guild saw, the deed, renown before)
    pub kills: u32,
    pub beyond_ready: i64,
    pub posted: f64,
    pub beast: Option<(&'static str, String, f64, i64, f64)>,  // kind, name, power, since, life
    pub merged: Option<&'static str>,
    pub tongues: Vec<(usize, f64)>,                               // (element, level)
    pub high_art: Option<&'static str>,
    pub tribe: usize,
    pub last_peace: i64,
    pub ki: f64,
    pub currents: Vec<(usize, u8)>,                             // (current, level)
    pub sarts: Vec<(usize, u8)>,                               // (art, level)
    pub srank: usize,
    pub missions: u32,
    pub pirate: bool,
    pub ship: (String, usize, i64),                            // name, tier, crew
    pub haven: usize,
    pub infamy: f64,
    pub marque: usize,
    pub resume: Vec<String>,
    pub guilds: Vec<usize>,
    pub guild_rank: Option<&'static str>,
    pub extra: [f64; 6],                  // legacy, class effects and perks on the six stats, refreshed yearly
    pub alive: bool,
    pub died: Option<i64>,
    pub cause: Option<String>,
    pub home: usize,
    pub gold: f64,
    // lives.rs: where they come from, what they want, their story
    pub origin: &'static str,
    pub origin_story: String,
    pub birthplace: usize,
    pub ambition: &'static str,
    pub ambition_met: Option<i64>,
    /// Whether this life has already taught its people's ambition mind.
    pub ambition_judged: bool,
    /// What the ambition mind saw when the ambition was chosen (bit i set for input i, bit 31 when vengeance was
    /// open), so the lesson at the end of the life is taught on the same input.
    pub ambition_seen: u32,
    pub orphan: bool,
    pub orphaned_by: usize,
    pub tracked: bool,
    pub journal: Vec<(i64, &'static str, String)>,
    pub in_trust: Vec<usize>,
    /// Earlier spouses, in the order they were wed (`State::wed`), each marriage ended by a death; `spouse` is the last.
    pub former: Vec<usize>,
}

impl Character {
    pub fn deed(&self, kind: &str) -> f64 {
        self.deeds.iter().find(|d| d.0 == kind).map(|d| d.1).unwrap_or(0.0)
    }
    pub fn has_trait(&self, name: &str) -> bool {
        self.personality.iter().any(|&p| PERSONALITY[p] == name)
    }

    pub fn age(&self, year: i64) -> i64 { year - self.born }
    pub fn adult(&self, year: i64) -> bool { self.age(year) >= ADULT[self.people] as i64 }

    /// A base stat as used (Character.attr): trained value, a point per fifteen levels, less the toll of age.
    /// Legacy, education, perks and class effects join here with slices 3 and 4.
    pub fn attr(&self, a: usize, year: i64) -> f64 {
        let mut v = self.attrs[a] + (self.level / 15) as f64 + self.extra[a];
        if a != 4 && a != 5 && !self.undead {
            let frac = self.age(year) as f64 / self.life.max(1.0);
            v -= ((frac - 0.66) * 25.0).max(0.0).floor();
        }
        v
    }

    pub fn has(&self, g: usize) -> bool {
        self.genetic.contains(&g)
    }
    pub fn level_cap(&self) -> u32 {
        if self.has(const { gene("dragonblood") }) { LEVEL_CAP_T[1] as u32 } else { LEVEL_CAP_T[0] as u32 }
    }
}

pub struct House {
    pub id: usize,
    pub name: String,
    pub people: usize,
    pub founder: usize,
    pub founded: i64,
    pub prestige: f64,
    pub rulers: u32,
    pub track: String,
    pub legacy: f64,
    pub origin: String,
    pub cursed: bool,
    pub reign_years: u32,
    /// The house's mind (`minds::HouseMind`), grown the first time it is needed.
    pub mind: Option<Box<crate::minds::HouseMind>>,
    /// The house this one branched from, NONE for a house raised from nothing.
    pub parent: usize,
    /// The year it rose as a merchant house and the market it grew great in (`crafts.rs` `merchant_houses`), or
    /// (0, NONE) for a house that never has.
    pub merchant: (i64, usize),
}

pub struct Town {
    pub id: usize,
    pub name: String,
    pub realm: usize,
    pub culture: usize,
    pub pos: (usize, usize),
    pub pop: f64,
    pub wealth: f64,
    pub walls: u32,
    pub alive: bool,
    pub founded: i64,
    pub capital: bool,
    pub landmass: i32,
    pub port: bool,
    // the land's year (economy and markets)
    pub cells: usize,
    pub magic: f64,
    pub soil: f64,
    pub granary: Option<f64>,
    pub food: f64,
    pub food_prod: f64,
    pub famine: f64,
    pub hunger_dead: f64,
    pub lord_mod: f64,
    pub res_food: f64,
    pub res_wealth: f64,
    pub jobs: [f64; 7],
    pub jobless: f64,
    pub farm_fill: f64,
    pub labour_short: f64,
    pub skill: Option<[f64; 7]>,
    pub arcane: f64,
    pub labour_value: f64,
    pub income: f64,
    pub housing: Option<f64>,
    pub crowded: f64,
    pub stock: [f64; 3],
    pub cls: [(f64, f64, f64); 3],     // (people, income each, poor share) for lower, middle, upper
    pub poverty: f64,
    pub econ_mood: f64,
    pub bld: [u8; 8],                 // levels of BUILDINGS (stewardship)
    pub relief: i64,
    pub coin: Option<f64>,
    pub garrison: f64,
    pub trade_gain: f64,
    pub real_income: f64,
    pub bullion: f64,
    // the common people (populace)
    pub burghers: f64,
    pub mood_p: Option<f64>,
    pub mood_b: f64,
    pub rising: Option<i64>,
    pub rallied: f64,
    pub immune: f64,
    pub sick_now: f64,
    pub crime: f64,
    pub duchy: Option<DKey>,
    pub faith: Vec<(usize, f64)>,
    pub lord: usize,
    pub occupied_by: usize,
    pub trade: f64,
    pub guard: f64,
    pub threat: f64,
    pub raided: Option<&'static str>,
    pub raided_by: usize,
    pub raided_year: i64,
    pub game: f64,
    pub curse_mult: f64,
    pub colony: bool,
    pub metropole: usize,
    pub land_value: f64,
    /// The grain its realm's towns sent it this year as their seat, in mouths fed: nothing, for a town that is no seat.
    pub seat_grain: f64,
    /// What its land would have given this year with hands enough to work all of it; `food_prod` is what was reaped.
    pub land_food: f64,
    /// The year it fell; 0 while it stands.
    pub fell: i64,
    /// The food its market bought from other towns this year and it ate, in mouths fed (`BOUGHT_MOST` of its need at most).
    pub fed: f64,
    /// Grain its merchants hold for resale, in mouths fed for a year (rules 24, `economy.rs` `MERCHANT_CAP`): their own
    /// store, apart from the town's granary and counted once.
    pub merchant_grain: f64,
}

pub struct Epidemic {
    pub name: String,
    pub start: i64,
    pub fatality: f64,
    pub spread: f64,
    pub great: bool,
    pub deaths: f64,
    /// The people living in the towns it reached, each town counted as it was first struck.
    pub at_risk: f64,
    /// 0 for a sickness in its first coming; n for the nth return of a great pestilence.
    pub wave: u32,
    /// The year the sickness first came (its own start, unless it is a return).
    pub first: i64,
    /// The year it is due to come back, or 0 when it will not.
    pub again: i64,
    pub towns: std::collections::HashSet<usize>,
    pub front: Vec<(usize, f64)>,
    pub end: Option<i64>,
}

pub struct Realm {
    pub id: usize,
    pub people: usize,
    pub name: String,
    pub short: String,
    pub rank: &'static str,
    pub gov: &'static str,
    pub law: &'static str,
    pub color: [u8; 3],
    pub ruler: usize,
    pub house: usize,
    pub regnal: Vec<(String, u32)>,
    pub reigns: Vec<Reign>,
    pub place: String,
    pub extinct: bool,
    pub growth_mult: f64,
    pub tax_now: f64,
    pub gold: f64,
    pub crown_law: u32,
    pub tolerant: bool,
    pub expansionist: bool,
    pub agenda: &'static str,
    pub agenda_for: usize,
    pub maa: Vec<(usize, u32)>,             // (index into MAA, regiments)
    pub army_power: f64,
    pub garrison_bonus: f64,
    pub aggr: f64,
    pub reform: f64,
    pub agreement: f64,
    pub great_works: Vec<String>,
    pub held: Vec<usize>,                   // every resource held
    pub supplied: u32,                      // a bit for each good its seat was supplied with last year (`trade::RealmTrade::supplied`)
    /// The crown's granary at its seat, in mouths fed for a year (rules 24, `economy.rs` `PUBLIC_YEARS`): bought from the
    /// seat's glut, sold to it in a dear year.
    pub public_grain: f64,
    pub home_land: i32,
    pub known: Vec<i32>,
    pub overlord: usize,
    pub vassal_limit: f64,
    pub domain_limit: f64,
    pub over_vassals: f64,
    pub domain_penalty: f64,
    pub last_stand: bool,
    pub security: f64,
    pub realm_tier: i64,
    pub fear_until: i64,
    pub corrupt_seats: Vec<usize>,
    pub done: Vec<(&'static str, i32)>,
    pub great: Vec<String>,
    pub tax_relief: i64,
    pub regent: usize,
    pub taken: u32,
    pub lost: u32,
    pub civil_wars: u32,
    pub physician: bool,
    pub parent: usize,
    pub founded_year: i64,
    pub ended: Option<i64>,
    pub battle_mult: f64,
    pub warships: f64,
    pub ship_tier: u32,
    pub allies: Vec<usize>,
    pub factions: Vec<(&'static str, i32, Vec<usize>, usize, f64)>,   // (kind, land, members, leader, power)
    pub faction_since: Vec<((&'static str, i32), i64)>,
    pub ultimatum_cooldown: Vec<(&'static str, i64)>,
    pub council: [usize; 6],          // marshal steward spymaster mage loremaster admiral
    pub council_for: usize,
    pub econ_distress: f64,
    pub corruption: f64,
    pub collect: f64,
    pub tax_mult: f64,
    pub surtax: f64,                  // the levy a crown in crisis lays on top of its taxes (0.0 to SURTAX_MAX)
    pub levy: f64,
    pub income: f64,
    pub real_gdp: f64,
    pub credit: Option<f64>,
    pub defaults: u32,
    pub rate: f64,
    pub money: f64,
    pub trade_val: f64,
    pub trade_net: f64,
    pub partners: u32,
    pub trade_protectionist: bool,
    pub last_forced: i64,
    pub last_default: i64,
    pub mint_skill: f64,
    pub sector_boost: [f64; 7],
    pub econ_prev_gdp: Option<f64>,
    pub goods: Vec<usize>,            // luxury and strategic resources held
    pub market: Vec<usize>,
    pub treasury: Vec<usize>,
    pub soulstones: [u32; 5],
    pub dragonbone: u32,
    pub potions: f64,
    pub arms: f64,
    pub made: Vec<usize>,
    pub court: Option<Court>,
    pub court_mod: f64,
    pub bodyguard: bool,
    pub faith: usize,
    pub persecuting: bool,
    pub mods: Vec<(&'static str, f64, i64)>,      // (key, value, until year)
    pub parts: [f64; 4],                          // hide ash horn scale
    pub scrolls: [f64; 11],
    pub scroll_power: f64,
    pub top_scroll: usize,
    pub bound_share: f64,
    pub trade_shock: i64,
    pub dragons: u32,
    pub merchants: f64,
    pub blockaded: i64,
    pub colonies: u32,
    pub discoveries: Vec<(i64, i32, usize)>,
}

impl Realm {
    /// A realm as every realm begins: a tribe at the founding or a realm raised later (`State::new_realm`), with
    /// no ruler, fifty gold and everything else at rest. The one place a realm is made, so a new field is given
    /// its starting value once.
    pub fn new(id: usize, people: usize, name: String, short: String, rank: &'static str, gov: &'static str, color: [u8; 3], place: String,
               founded_year: i64) -> Realm {
        Realm { id, people, name, short, rank, gov, law: if people == 3 { "strongest" } else { "elective" }, color,
            ruler: NONE, house: NONE, regnal: vec![], reigns: vec![], place, extinct: false, growth_mult: 1.0,
            tax_now: 0.06, gold: 50.0, crown_law: 1, tolerant: true, expansionist: false, agenda: "unity",
            agenda_for: NONE, maa: vec![], army_power: 0.0, garrison_bonus: 0.0, aggr: 1.0, reform: 0.0, agreement:
            1.0, great_works: vec![], held: vec![], supplied: 0, public_grain: 0.0, home_land: -1, known: vec![], overlord: NONE, vassal_limit: 0.0,
            domain_limit: 0.0, over_vassals: 0.0, domain_penalty: 0.0, last_stand: false, security: 0.0, realm_tier:
            0, fear_until: 0, corrupt_seats: vec![], done: vec![], great: vec![], tax_relief: 0, regent: NONE,
            taken: 0, lost: 0, civil_wars: 0, physician: false, parent: NONE, founded_year, ended: None,
            battle_mult: 1.0, warships: 4.0, ship_tier: 0, allies: vec![], factions: vec![], faction_since: vec![],
            ultimatum_cooldown: vec![], council: [NONE; 6], council_for: NONE, econ_distress: 0.0, corruption: 0.0,
            collect: 1.0, tax_mult: 1.0, surtax: 0.0, levy: 0.0, income: 0.0, real_gdp: 0.0, credit: None, defaults:
            0, rate: 0.0, money: 0.0, trade_val: 0.0, trade_net: 0.0, partners: 0, trade_protectionist: false,
            last_forced: -99, last_default: -99, mint_skill: 0.0, sector_boost: [0.0; 7], econ_prev_gdp: None,
            goods: vec![], market: vec![], treasury: vec![], soulstones: [0; 5], dragonbone: 0, potions: 0.0, arms:
            0.0, made: vec![], court: None, court_mod: 0.0, bodyguard: false, faith: people, persecuting: false,
            mods: vec![], parts: [0.0; 4], scrolls: [0.0; 11], scroll_power: 0.0, top_scroll: 0, bound_share: 0.0,
            trade_shock: 0, dragons: 0, merchants: 6.0, blockaded: 0, colonies: 0, discoveries: vec![] }
    }

    /// Whether the realm has the named resource to arm, mount or enchant with: a deposit of it on its land, or, for
    /// a strategic good, its seat supplied with it last year (`goods::supplied_with`). Until rules 12 only the
    /// deposit counted, so a realm with no iron could never make Steel however much iron its markets bought.
    pub fn has_resource(&self, name: &str) -> bool {
        self.held.iter().any(|&r| RESOURCES[r].name == name) || crate::goods::supplied_with(self.supplied, name)
    }

    pub fn modv(&self, key: &str, year: i64) -> f64 {
        self.mods.iter().find(|m| m.0 == key && m.2 >= year).map(|m| m.1).unwrap_or(1.0)
    }

    /// The year until which a kind of demand waits (`ultimatum_cooldown`): a faction's kind, or since rules 26 a
    /// "charter" (the last one granted) or a "new rule" (the last change of government).
    pub fn cooldown(&self, kind: &str) -> i64 {
        self.ultimatum_cooldown.iter().find(|c| c.0 == kind).map(|c| c.1).unwrap_or(0)
    }

    pub fn set_cooldown(&mut self, kind: &'static str, until: i64) {
        match self.ultimatum_cooldown.iter_mut().find(|c| c.0 == kind) { Some(c) => c.1 = until, None => self.ultimatum_cooldown.push((kind, until)) }
    }
}

pub struct Court {
    pub since: i64,
    pub grandeur: f64,
    pub amen: [u32; 4],
    pub pos: Vec<(&'static str, usize)>,
    pub kind: &'static str,
    pub events: Vec<(i64, String)>,
}

pub struct Culture {
    pub people: usize,
    pub era: usize,
    pub innovations: std::collections::HashSet<&'static str>,
    pub learned: Vec<(&'static str, i64)>,
    pub progress: f64,
    pub focus: Option<usize>,              // index into INNOVATIONS
    pub traditions: Vec<usize>,            // indexes into TRADITIONS
    pub culture_points: f64,
    pub trend: [f64; 5],                   // auth succ faith econ trad
    pub golden: i64,
    pub dark: i64,
    pub history: Vec<(i64, String)>,
}

impl Culture {
    pub fn new(people: usize) -> Self {
        Culture { people, era: 0, innovations: Default::default(), learned: vec![], progress: 0.0, focus: None,
                  traditions: vec![], culture_points: 0.0, trend: CULTURE_VIEWS[people], golden: 0, dark: 0, history: vec![] }
    }
    fn innov(&self) -> impl Iterator<Item = &'static crate::tables::Innov> + '_ {
        INNOVATIONS.iter().filter(|i| self.innovations.contains(i.name))
    }
    /// Whether a known innovation carries `flag`. The table is read first and the culture's set only asked about an
    /// innovation that carries it: the same answer, without hashing every name.
    pub fn has(&self, flag: &str) -> bool { INNOVATIONS.iter().any(|i| i.flags.contains(&flag) && self.innovations.contains(i.name)) }
    /// A culture's summed bonus for one effect, innovations and traditions together.
    pub fn total(&self, key: &str) -> f64 {
        let j = INNOV_NUM.iter().position(|k| *k == key);
        let a: f64 = j.map(|j| self.innov().map(|i| i.num[j]).sum()).unwrap_or(0.0);
        a + self.traditions.iter().map(|&t| TRADITIONS[t].1.iter().filter(|x| x.0 == key).map(|x| x.1).sum::<f64>()).sum::<f64>()
    }
    pub fn best(&self, key: &str, default: f64) -> f64 {
        let j = INNOV_NUM.iter().position(|k| *k == key).unwrap();
        // the innovations with a value for the key, in the table's order, and of those the known ones: the same values
        // in the same order as the known ones with a value, asking the set only about those that have one
        INNOVATIONS.iter().filter(|i| i.num[j] != 0.0 && self.innovations.contains(i.name)).map(|i| i.num[j])
            .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v)))).unwrap_or(default)
    }
}

/// A duchy's key: (landmass, row / 24, column / 24); a kingdom title's: the same at 72.
pub type DKey = (i32, i32, i32);

pub struct Duchy {
    pub name: String,
    pub holder: usize,
    pub kt: DKey,
    pub since: i64,
    pub land: i32,
    pub ctrl: usize,
}

pub struct KTitle {
    pub name: String,
    pub ctrl: usize,
}

pub struct War {
    pub attacker: usize,
    pub defender: usize,
    pub cb: String,
    pub goal_duchy: Option<DKey>,
    pub subjugate: bool,
    pub freedom: bool,
    pub claimant: usize,
    pub start: i64,
    pub score: f64,
    pub avenge: usize,
}

pub struct Army {
    pub id: usize,
    pub realm: usize,            // NONE for a rising
    pub pos: (usize, usize),
    pub men: f64,
    pub quality: f64,
    pub commander: usize,
    pub morale: f64,
    pub siege: f64,
    pub rebel: bool,
    pub rebel_of: usize,
    pub home: usize,
    pub name: String,
    pub why: &'static str,
    pub done: bool,
}

pub struct Item {
    pub name: String,
    pub rarity: usize,
    pub year: i64,
    pub origin: String,
    pub special: Option<&'static str>,
    pub note: String,
    pub bonus: f64,
    pub desc: Option<String>,
    pub enchants: Vec<(&'static str, &'static str)>,
    pub kind: &'static str,          // weapon, armor, relic
    pub maker: usize,
    pub enchanter: usize,
    pub value: f64,
    pub mat_index: usize,
    pub bearers: Vec<usize>,
    pub held_for: usize, // a child heir it is kept for (lives.rs)
    pub keeper: usize,
}

impl Item {
    pub fn new(name: String, rarity: usize, year: i64, origin: String) -> Self {
        Item { name, rarity, year, origin, special: None, note: String::new(), bonus: RARITY_BONUS[rarity.min(6)], desc: None,
               enchants: vec![], kind: "relic", maker: usize::MAX, enchanter: usize::MAX, value: 0.0, mat_index: 0, bearers: vec![], held_for: usize::MAX, keeper: usize::MAX }
    }
    pub fn label(&self) -> String {
        let mut extra = match &self.desc { Some(d) => format!(", {d}"), None => String::new() };
        if !self.enchants.is_empty() {
            extra += ", ";
            extra += &self.enchants.iter().map(|(e, t)| format!("{t} {e}")).collect::<Vec<_>>().join(" and ");
        }
        format!("{} ({}{extra})", self.name, RARITY[self.rarity.min(6)])
    }
}

pub struct Monster {
    pub kind: &'static str,
    pub name: String,
    pub pos: (usize, usize),
    pub alive: bool,
    pub base: f64,
    pub power: f64,
    pub hoard: f64,
    pub born: i64,
    pub sleep_until: i64,
    pub last_said: i64,
    pub items: Vec<usize>,
    pub landmass: i32,
    pub world: bool,
    pub slain_by: usize,
    // lineage (monsters.new_lineage_fields)
    pub lifespan: f64,
    pub adult_base: f64,
    pub parents: Vec<usize>,
    pub generation: u32,
    pub children: Vec<usize>,
    pub title: Option<&'static str>,
    pub kills: u32,
    pub traits: Vec<&'static str>,
    // dragons
    pub size: Option<f64>,
    pub temper: &'static str,
    pub settled: i64,
    pub game0: Option<f64>,
    pub hungry: u32,
    pub tributaries: Vec<(usize, i64, usize)>,   // (realm, since, payer)
    pub wrath: Vec<(usize, i64)>,
    pub fled: Option<i64>,
    pub fled_told: Option<i64>,
    pub wild_ready: i64,
    // the rest of the world's dealings with it
    pub gate: bool,
    pub crashed: bool,
    pub sea: bool,
    pub spilled: bool,
    pub bounties: Vec<(usize, f64)>,
    pub species: Option<String>,
    pub eco_cell: usize,
    pub cycle: usize,
    pub sealed: bool,
    /// The year the world first found it dead (`memory.rs`); 0 while it lives.
    pub gone: i64,
}

pub struct SocGuild {
    pub id: usize,
    pub name: String,
    pub kind: &'static str,
    pub people: usize,            // NONE for the Quiet Hand, which crosses every border
    pub members: Vec<usize>,
    pub master: usize,
    pub gold: f64,
    pub masters: Vec<(i64, usize)>,
}

pub struct Religion {
    pub id: usize,
    pub name: String,
    pub deity: String,
    pub tenets: Vec<&'static str>,
    pub founder: usize,
    pub founded: i64,
    pub people: usize,
    pub parent: usize,
    pub holy_site: usize,
    pub peak: f64,
    pub followers: f64,
    pub dead: bool,
}

impl Religion {
    pub fn has(&self, t: &str) -> bool { self.tenets.contains(&t) }
}

pub struct Reign {
    pub id: usize,
    pub start: i64,
    pub end: Option<i64>,
    pub how: Option<String>,
    pub epithet: Option<String>,
    pub legit: Option<f64>,
    pub tyranny: f64,
}

pub struct Ruin {
    pub name: String,
    pub pos: (usize, usize),
    pub riches: i64,
    pub depth: f64,
    pub loot: Vec<usize>,
    // the dungeon (dungeons.ensure)
    pub kind: &'static str,
    pub floors: usize,
    pub grand: bool,
    pub floor: usize,
    pub conquered: Option<i64>,
    pub conquests: Vec<(i64, usize, String)>,
    pub minis: Vec<(usize, String, f64)>,
    pub boss: (String, f64, bool),
    pub reinfest: i64,
    pub stocked: bool,
    /// The year the world first counted it (`memory.rs`).
    pub made: i64,
}

impl Ruin {
    pub fn new(name: String, pos: (usize, usize), riches: i64, depth: f64) -> Self {
        Ruin { name, pos, riches, depth, loot: vec![], kind: "", floors: 0, grand: false, floor: 0, conquered: None, conquests: vec![],
               minis: vec![], boss: (String::new(), 0.0, true), reinfest: i64::MAX, stocked: false, made: 0 }
    }
}

/// A gene's place in `GENETIC`. A `const fn`, so a name written in the code can be looked up once, when it is built
/// (`const { gene("...") }`), and not by a search of the names at every call.
pub const fn gene(name: &str) -> usize {
    let mut i = 0;
    while i < GENETIC.len() {
        let g = GENETIC[i].as_bytes();
        let n = name.as_bytes();
        if g.len() == n.len() {
            let mut j = 0;
            while j < n.len() && g[j] == n[j] { j += 1; }
            if j == n.len() { return i; }
        }
        i += 1;
    }
    panic!("unknown gene")
}


pub fn roman(mut n: u32) -> String {
    let vals = [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"),
                (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")];
    let mut out = String::new();
    for (v, s) in vals {
        while n >= v {
            out.push_str(s);
            n -= v;
        }
    }
    out
}

/// FNV-1a, 64 bits, of a name's UTF-8 bytes: the blocklist of borrowed names is kept as these hashes.
pub fn name_hash(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

pub fn first_name(rng: &mut Pcg64, people: usize, female: bool) -> String {
    let [pre_m, pre_f, suf_m, suf_f] = FIRST[people];
    let mut name = String::new();
    for _ in 0..20 {
        name = format!("{}{}", rng.choose(if female { pre_f } else { pre_m }), rng.choose(if female { suf_f } else { suf_m }));
        if BORROWED.binary_search(&name_hash(&name.to_lowercase())).is_err() {
            return name;
        }
    }
    name + "a"
}

pub fn pick_class(rng: &mut Pcg64, people: usize, talent: f64, exclude: &[usize]) -> usize {
    let opts: Vec<(usize, f64)> = CLASS_WEIGHTS[people].iter()
        .filter(|(c, _)| !exclude.contains(c))
        .map(|&(c, v)| (c, v * if CLASSES[c].magic >= 1.0 { (talent / 3.0).max(0.3) } else { 1.0 }))
        .collect();
    let w: Vec<f64> = opts.iter().map(|x| x.1).collect();
    opts[rng.weighted(&w)].0
}

pub fn xp_needed(level: u32) -> f64 {
    let l = level as f64;
    10.0 * l.powf(1.2) * (1.0 + (l - 25.0).max(0.0) / 5.0).powi(2)
}

/// What someone forgotten reads as: no one, long dead, of no house.
impl crate::roll::Shade for Character {
    const SINCE: u32 = 4;
    fn shade() -> Self {
        Character {
            id: NONE, name: "one long forgotten".into(), people: 0, realm: 0, female: false, born: 0, house: NONE, father: NONE, mother: NONE, spouse: NONE, children: vec![],
            genetic: vec![], latent: vec![], personality: vec![], attrs: [0.0; 6], prowess: 0.0, talent: 0.0, life: 60.0, classes: vec![], level: 1, xp: 0.0,
            hp: 0.0, renown: 0.0, branch: vec![], capstones: vec![], attributes: [0.0; 8], skills: vec![0.0; crate::tables::SKILLS.len()], legacy: vec![], legitimacy: None,
            tyranny: 0.0, regnal: None, ruled: None, gift: None, religion: NONE, hero: false, undead: false, built: 0,
            disgraced_until: 0, titles: vec![], memories: vec![], deeds: vec![], perks: vec![], skill_progress: [0.0; 8],
            battle_arts: 0, lost_art: false, custom: false, concord: false, health: 5.0, epithet: None, duchies: vec![], op_bias: None, view_noise: None, profession: None, lordships: vec![], happy: 0.0, relations: vec![], rival_ruler: NONE, hooks: vec![], rival: NONE, stress: 0.0, loves: vec![], loved_by: vec![],
            vendettas: vec![], grief: 0.0, coping: vec![], pet: None, orientation: 0, affair: NONE, items: vec![], fame: vec![],
            bounty: 0.0, jailed_until: 0, education: None, ls_xp: 0.0, perk_list: vec![], practice: 0, tutored: 0.0, trained_in: None,
            marks: vec![], clan: NONE, element: None, last_deed: None, rite_ready: 0, peak_cr: 0.0, seal: None, merit: 0.0,
            party: NONE, pending: None, kills: 0, beyond_ready: 0, posted: 0.0, beast: None, merged: None, tongues: vec![], high_art: None, tribe: NONE,
            last_peace: -99, ki: 0.0, currents: vec![], sarts: vec![], srank: 0, missions: 0, pirate: false, ship: (String::new(), 0, 0), haven: 0,
            infamy: 0.0, marque: NONE, resume: vec![], guilds: vec![], guild_rank: None, extra: [0.0; 6], alive: false, died: Some(0), cause: None, home: NONE,
            gold: 0.0, origin: "", origin_story: String::new(), birthplace: NONE, ambition: "", ambition_met: None, ambition_judged: false, ambition_seen: 0, orphan: false,
            orphaned_by: NONE, tracked: false, journal: vec![], in_trust: vec![], former: vec![],
        }
    }
}

/// What a forgotten thing reads as.
impl crate::roll::Shade for Item {
    const SINCE: u32 = 4;
    fn shade() -> Self { Item::new("a thing long forgotten".into(), 0, 0, String::new()) }
}

/// What a forgotten monster reads as: dead, and nothing more.
impl crate::roll::Shade for Monster {
    const SINCE: u32 = 5;
    fn shade() -> Self {
        Monster { kind: "troll", name: "a beast long forgotten".into(), pos: (0, 0), alive: false, base: 0.0, power: 0.0, hoard: 0.0, born: 0, sleep_until: 0, last_said: -999,
            items: vec![], landmass: -1, world: false, slain_by: NONE, lifespan: 0.0, adult_base: 0.0, parents: vec![],
            generation: 0, children: vec![], title: None, kills: 0, traits: vec![], size: None, temper: "", settled: 0, game0: None, hungry: 0,
            tributaries: vec![], wrath: vec![], fled: None, fled_told: None, wild_ready: 0, gate: false, crashed: false, sea: false, spilled: false,
            bounties: vec![], species: None, eco_cell: 0, cycle: NONE, sealed: true, gone: 1 }
    }
}

/// What a forgotten ruin reads as: bare ground, long since searched.
impl crate::roll::Shade for Ruin {
    const SINCE: u32 = 5;
    fn shade() -> Self {
        let mut r = Ruin::new("a ruin long forgotten".into(), (0, 0), 0, 0.0);
        r.conquered = Some(0);
        r.made = 1;
        r
    }
}

/// What a forgotten house reads as.
impl crate::roll::Shade for House {
    const SINCE: u32 = 5;
    fn shade() -> Self {
        House { id: NONE, name: "a house long forgotten".into(), people: 0, founder: NONE, founded: 0, prestige: 0.0, rulers: 0, track: Default::default(), legacy: Default::default(),
                origin: Default::default(), cursed: false, reign_years: 0, mind: None, parent: NONE, merchant: (0, NONE) }
    }
}
