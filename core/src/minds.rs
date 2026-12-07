//! The world's minds: the great houses' doctrines and the peoples' learnt ambitions (built on `mind`).
//!
//! | Mind | Whose | It is shown | It answers | It changes |
//! |---|---|---|---|---|
//! | `HouseMind` | every house that has ruled or branched | fourteen facts of a realm and its ruler (`POLICY_INPUTS`) | a leaning on six questions of rule (`POLICY`), and what it weighs at court | by inheritance only: a little at each reign and each branching |
//! | `AmbitionMind` | each people | twenty-nine yes-or-no facts of a youth (`AMBITION_FEATURES`) | a weight for each of the eight ambitions | by learning: one lesson from every life whose ambition is met or missed |
//! | `heroes::HeroGuild` | each people's guild | fourteen facts of a hero's year | the worth of each of nine deeds | by learning: one lesson from every hero's year |
//!
//! **House minds.** A ruling house carries a small network that leans its rulers' choices: relief for the poor,
//! relief from taxes, thrift, forced loans, going to war and suing for peace. It also carries two short lists of
//! weights for its court: whom it seats on the council and whom its children marry. Every new reign hands the
//! house's mind on a little changed; a cadet branch carries a changed copy away; a house raised from nothing
//! takes after its founder's parents' houses, or starts with a mild doctrine of its own. Nothing picks the good
//! doctrines, and a house mind never learns from a lesson. Houses that rule badly lose legitimacy, prestige and
//! thrones, and the minds that last are the ones that kept them.
//!
//! **Ambition minds.** Each people carries a network seeded with exactly the weights ambitions were chosen by
//! before (origin, upbringing, traits), so a new world starts with the old behaviour. It then learns which
//! ambitions its young actually reach: when a life's ambition is met, or judged unmet late in life, the choice
//! that led to it is made a little more or a little less likely for people like them.
//!
//! **Which generator.** The networks' first weights and every change to a house's mind draw on `State::mind_rng`.
//! Choosing an ambition from the weights (`lives::choose_ambition`) is a draw on the world's own `rng`, as it was
//! before the networks; nothing in this file draws on it.
//!
//! **Asking a mind.** The rules ask a house for one number with `State::lean`. Anything that wants to tell a
//! player what a mind leans towards and why asks `State::explain` (`explain`), which reads these minds and draws
//! nothing.

use crate::lives::AMBITIONS;
use crate::mind::{squash, uniform_half_width, Mlp};
use crate::people::*;
use crate::rng::Pcg64;
use crate::state::State;

// ------------------------------------------------------------------ house minds: what they lean on

/// How many questions of rule a house's mind leans on.
pub const POLICY_N: usize = 6;
/// The six questions, in the order of the network's outputs. Each leaning is read in [-1, 1]; zero leaves the
/// choice where it was before houses had minds, with the ruler's own nature and judgement.
pub const POLICY: [&str; POLICY_N] = ["relief", "tax relief", "thrift", "forced loans", "war", "peace"];
/// Relief of the poor: above zero the house's rulers fund relief on less judgement, below zero they need more.
pub const P_RELIEF: usize = 0;
/// Lifting taxes while the poor recover: above zero on less judgement, below zero on more.
pub const P_TAX_RELIEF: usize = 1;
/// Thrift: above zero the crown keeps more in reserve before it builds, below zero it spends more freely.
pub const P_THRIFT: usize = 2;
/// Forced loans from the towns in a debt crisis: above zero the crown reaches for them sooner.
pub const P_LOANS: usize = 3;
/// War: above zero a war with a hated neighbour is likelier to start, below zero less likely.
pub const P_WAR: usize = 4;
/// Peace: above zero a war already being fought is likelier to end in any year, below zero less likely.
pub const P_PEACE: usize = 5;

// What a full leaning does. The rules read these (`stewardship`, `war`) and `explain` tells them, so the player is
// told exactly what the rules do.

/// The judgement a ruler needs to fund relief of the poor when the house has no lean (the compassionate and the just
/// need none).
pub const RELIEF_BAR: f64 = 12.0;
/// The judgement a ruler needs to lift taxes while the poor recover when the house has no lean.
pub const TAX_RELIEF_BAR: f64 = 14.0;
/// How far a full leaning (+1 or -1) on relief or on tax relief moves its bar: down for, up against.
pub const RELIEF_BAR_SHIFT: f64 = 6.0;
/// The judgement at which a ruler is prudent with the treasury when the house has no lean on thrift.
pub const THRIFT_BAR: f64 = 9.0;
/// How far a full leaning on thrift moves that bar: down for (prudence comes easier), up against.
pub const THRIFT_BAR_SHIFT: f64 = 4.0;
/// The share by which a full leaning on thrift swells (or, against, shrinks) the reserve the crown keeps back.
pub const THRIFT_RESERVE_SHARE: f64 = 0.5;
/// How many venal traits in a ruler a full leaning to forced loans counts as, when a crown in crisis weighs seizing
/// its towns' coin.
pub const LOANS_WEIGHT: f64 = 1.5;
/// The share by which a full leaning to war raises (or, against, lowers) the yearly chance of a war starting.
pub const WAR_CHANCE_SHARE: f64 = 0.5;
/// The share by which a full leaning to peace raises (or, against, lowers) the yearly chance of a war ending.
pub const PEACE_CHANCE_SHARE: f64 = 0.5;

// ------------------------------------------------------------------ house minds: what they see

/// How many facts of its realm and ruler a house's mind is shown.
pub const POLICY_IN: usize = 14;
/// What a house's mind sees of its realm and its ruler, each scaled to about 0 to 1 (`State::policy_inputs` says how).
pub const POLICY_INPUTS: [&str; POLICY_IN] = ["poverty", "debt", "distress", "treasury", "legitimacy", "wars", "army share", "tyranny",
                                              "era", "judgement", "compassionate", "greedy", "wrathful", "just"];
/// The width of the hidden layer between what a house's mind sees and what it leans to.
const POLICY_HIDDEN: usize = 8;
const POLICY_SHAPE: [usize; 3] = [POLICY_IN, POLICY_HIDDEN, POLICY_N];
/// A settled year: the situation a doctrine is read in, one value for each of `POLICY_INPUTS`.
pub const REFERENCE: [f64; POLICY_IN] = [
    0.35, // poverty: about a third of the people poor
    0.0,  // debt: none
    0.0,  // distress: none
    0.3,  // treasury: about a year's revenue in hand
    0.6,  // legitimacy: 60 in 100
    0.0,  // wars: at peace
    0.5,  // army share: an army of the usual size
    0.05, // tyranny: next to none
    0.33, // era: the second age of four
    0.5,  // judgement: a middling ruler and steward
    0.0,  // compassionate: no
    0.0,  // greedy: no
    0.0,  // wrathful: no
    0.0,  // just: no
];

// The scales that bring each fact to about 0 to 1 (`State::policy_inputs`).

/// Debt and treasury are counted in years of the crown's revenue, and this many years reads as 1.
pub const REVENUE_YEARS_FULL: f64 = 3.0;
/// A ruler with no legitimacy on record is read as this (in 100).
const LEGITIMACY_UNKNOWN: f64 = 50.0;
/// Legitimacy and tyranny are kept in 100; the mind is shown them in 1.
const PER_CENT: f64 = 100.0;
/// This many wars at once reads as 1.
pub const WARS_FULL: f64 = 3.0;
/// The last age (`Culture::era` counts 0 to this) reads as 1.
pub const ERA_FULL: f64 = 3.0;
/// The steward's judgement counts this much beside the ruler's own.
const STEWARD_WEIGHT: f64 = 1.3;
/// An attribute of this size reads as 1.
const ATTRIBUTE_FULL: f64 = 20.0;
/// Judgement is shown no higher than this, however able the ruler and steward.
const JUDGEMENT_CAP: f64 = 1.5;
/// The attribute a ruler and a steward judge with (stewardship).
const ATTR_STEWARDSHIP: usize = 2;
/// The steward's seat on a realm's council.
const SEAT_STEWARD: usize = 1;

// ------------------------------------------------------------------ house minds: their court

/// How many things a house weighs in a candidate for its council.
pub const COUNCIL_N: usize = 5;
/// What a house weighs in a council candidate besides the seat's own skill (which starts as the whole score).
pub const COUNCIL_FEATURES: [&str; COUNCIL_N] = ["skill", "loyalty", "kin", "renown", "years"];
/// The council weights of a house with no mind, and of every mind that begins with its house: skill alone.
pub const COUNCIL_START: [f64; COUNCIL_N] = [1.0, 0.0, 0.0, 0.0, 0.0];
/// How many things a house weighs in a match for one of its own.
pub const MATCH_N: usize = 4;
/// What a house weighs in a match besides renown (which starts as the whole score).
pub const MATCH_FEATURES: [&str; MATCH_N] = ["renown", "house prestige", "liking", "youth"];
/// The match weights of a house with no mind, and of every mind that begins with its house: renown alone.
pub const MATCH_START: [f64; MATCH_N] = [1.0, 0.0, 0.0, 0.0];

// ------------------------------------------------------------------ house minds: how they change

/// A new reign: the spread of the change to each weight that moves.
const REIGN_SIGMA: f64 = 0.08;
/// A new reign: the chance that any one weight moves.
const REIGN_RATE: f64 = 0.25;
/// A cadet branch, or a house that takes after another: the spread of the change. Wider than a reign's, so a
/// branch is its own house from the start.
const BRANCH_SIGMA: f64 = 0.12;
/// A cadet branch: the chance that any one weight moves.
const BRANCH_RATE: f64 = 0.4;
/// A mind that begins with its house: the spread of its first, mild doctrine.
const ORIGINAL_SIGMA: f64 = 0.1;
/// A mind that begins with its house: every weight of the quiet output layer is moved.
const ORIGINAL_RATE: f64 = 1.0;
/// Every change: the spread of the move to each court weight (all of them move, every time).
const COURT_SIGMA: f64 = 0.08;
/// No court weight leaves plus or minus this.
const COURT_LIMIT: f64 = 3.0;
/// Each change pulls a house mind's policy weights this share back towards zero. Without it a line of minds is a random
/// walk: after 150 reigns its weights have twice their starting spread and every doctrine sits pinned at -1 or +1.
/// With it the spread holds near where a new mind starts, and a lineage's memory has a half-life of about 115 reigns.
const DRIFT_PULL: f64 = 0.006;
/// How many doctrines a mind remembers: the one it began with, and the newest after it.
const HISTORY_CAP: usize = 48;
/// How far a doctrine must swing, across zero, between two reigns to be told in the chronicle.
const TURN: f64 = 0.2;
/// The leanings whose turning is told in the chronicle: (which, the word for leaning to it, the word for leaning
/// away). These words are part of the world's record; changing one changes the chronicle of every world.
const TOLD_TURNS: [(usize, &str, &str); 3] = [(P_WAR, "war", "peace"), (P_THRIFT, "thrift", "open-handedness"), (P_RELIEF, "relief of the poor", "a hard hand")];

/// A house's mind: its doctrine (a network that leans its rulers on six questions) and what it weighs at court.
/// It is handed down the house's line and never learns from a lesson; `drift` is the only thing that changes it.
#[derive(Clone, Debug)]
pub struct HouseMind {
    /// The doctrine: shown `POLICY_INPUTS`, it answers with a leaning for each of `POLICY`.
    pub policy: Mlp,
    /// What the house weighs when it seats its council, one weight for each of `COUNCIL_FEATURES`.
    pub council: [f64; COUNCIL_N],
    /// What the house weighs when it finds a match for one of its own, one weight for each of `MATCH_FEATURES`.
    pub matches: [f64; MATCH_N],
    /// Changes since the line began (each reign and each branching is one), counted down the whole line of houses
    /// the mind has passed through.
    pub generation: u32,
    /// The house this mind came from (an index into `State::houses`); NONE for one that began with its house.
    pub lineage: usize,
    /// Its doctrine when this house took it up (a leaning for each of `POLICY`, not a year).
    pub born: [f64; POLICY_N],
    /// Its doctrine when the house took it up, and at each reign since (year, doctrine). The first entry is always
    /// kept; past `HISTORY_CAP` the next oldest makes room.
    pub history: Vec<(i64, [f64; POLICY_N])>,
    /// Reigns this house has had under this mind (unlike `generation`, it starts again in each house).
    pub reigns: u32,
}

impl HouseMind {
    /// A mind that begins with its house: a mild doctrine of its own, and a court that weighs skill and renown only.
    pub fn original(rng: &mut Pcg64, year: i64) -> HouseMind {
        let mut policy = Mlp::new(&POLICY_SHAPE, rng, true);
        policy.mutate(rng, ORIGINAL_SIGMA, ORIGINAL_RATE);
        let mut m = HouseMind { policy, council: COUNCIL_START, matches: MATCH_START, generation: 0, lineage: NONE,
                                born: [0.0; POLICY_N], history: vec![], reigns: 0 };
        m.born = m.doctrine();
        m.history.push((year, m.born));
        m
    }

    /// A changed copy for a new house of the line: `lineage` is the house it is copied from.
    pub fn offspring(&self, rng: &mut Pcg64, lineage: usize, year: i64) -> HouseMind {
        let mut m = self.clone();
        m.drift(rng, BRANCH_SIGMA, BRANCH_RATE);
        m.lineage = lineage;
        m.reigns = 0;
        m.born = m.doctrine();
        m.history = vec![(year, m.born)];
        m
    }

    /// Change the mind a little, as inheritance does: every policy weight is pulled a hair towards zero
    /// (`DRIFT_PULL`), each then moves with chance `rate` by a draw of spread `sigma`, and every court weight moves
    /// by a draw of spread `COURT_SIGMA`. This is the only way a house's mind ever changes.
    pub fn drift(&mut self, rng: &mut Pcg64, sigma: f64, rate: f64) {
        for w in self.policy.w.iter_mut() { *w *= 1.0 - DRIFT_PULL; }
        self.policy.mutate(rng, sigma, rate);
        let a = uniform_half_width(COURT_SIGMA);
        for w in self.council.iter_mut().chain(self.matches.iter_mut()) {
            *w = (*w + rng.uniform(-a, a)).clamp(-COURT_LIMIT, COURT_LIMIT);
        }
        self.generation += 1;
    }

    /// The house's leaning on each of `POLICY` in the situation `x` (one value for each of `POLICY_INPUTS`), each
    /// in [-1, 1].
    pub fn read(&self, x: &[f64]) -> [f64; POLICY_N] {
        let o = self.policy.predict(x);
        let mut p = [0.0; POLICY_N];
        for i in 0..POLICY_N { p[i] = squash(o[i]); }
        p
    }

    /// Its leanings in a settled year (`REFERENCE`): what the house believes.
    pub fn doctrine(&self) -> [f64; POLICY_N] { self.read(&REFERENCE) }

    /// How far its doctrine has moved since the house took it up: the mean, over the six leanings, of how far each
    /// has moved.
    pub fn drift_since_born(&self) -> f64 {
        let d = self.doctrine();
        (0..POLICY_N).map(|i| (d[i] - self.born[i]).abs()).sum::<f64>() / POLICY_N as f64
    }

    /// Its doctrine as it stood `years` before `now`, and the year that doctrine dates from: the newest remembered
    /// doctrine at least that old, or the one the house began with when the mind is younger than that.
    pub fn doctrine_before(&self, now: i64, years: i64) -> (i64, [f64; POLICY_N]) {
        self.history.iter().rev().find(|e| e.0 <= now - years).or(self.history.first()).copied().unwrap_or((now, self.born))
    }
}

// ------------------------------------------------------------------ ambition minds

/// How many ambitions a life can turn on (`lives::AMBITIONS`): the outputs of an ambition mind.
pub const AMBITION_N: usize = AMBITIONS.len();
/// How many yes-or-no facts of a youth an ambition mind is shown.
pub const AMB_F: usize = 29;
/// What an ambition mind sees of a young person coming of age. In order: ten origins, an eleventh for every other
/// origin, orphanhood, thirteen traits, a gift, and three that matter only to vengeance.
pub const AMBITION_FEATURES: [&str; AMB_F] = ["hunger", "plague", "war", "highborn", "heroblood", "temple", "forge", "trade", "sea", "poor",
    "hearth or road", "orphan", "ambitious", "greedy", "zealous", "lustful", "gregarious", "content", "humble", "brave", "wrathful",
    "diligent", "lazy", "compassionate", "cynical", "genius or artistic", "a killer to avenge", "vengeful", "forgiving"];
/// The feature for every origin that has none of its own (an ordinary hearth, the road, the first tribes). The
/// features before it are the origins that do (`Character::origin`).
pub const F_HEARTH_OR_ROAD: usize = 10;
/// The feature for one who lost a parent young.
pub const F_ORPHAN: usize = 11;
/// The first of the traits; they run from here up to `F_GIFTED`, each named as `Character::has_trait` knows it.
pub const F_FIRST_TRAIT: usize = 12;
/// The feature for one born with genius or an artist's gift.
pub const F_GIFTED: usize = 25;
/// The feature for one whose parent's killer still lives. Only then can vengeance be chosen.
pub const F_KILLER_LIVES: usize = 26;
/// The feature for the vengeful, counted only when there is a killer to avenge.
pub const F_VENGEFUL: usize = 27;
/// The feature for the forgiving, counted only when there is a killer to avenge.
pub const F_FORGIVING: usize = 28;
/// In `Character::ambition_seen`, the bit that says vengeance was open to them (the features take the low bits).
const CAN_AVENGE_BIT: u32 = 31;

/// The weight every ambition but vengeance starts with for everyone, before anything is known of them.
const AMB_BASE: f64 = 1.0;
/// The weights ambitions were chosen by before the networks (`lives::choose_ambition` until rules 3):
/// (what is true of the youth, the ambition it draws them to, by how much) over `AMB_BASE` for every ambition but
/// vengeance. A new people's mind is exactly this table.
const AMB_TABLE: [(&str, &str, f64); 39] = [
    ("hunger", "wealth", 3.0), ("hunger", "home", 2.0),
    ("plague", "faith", 2.0), ("plague", "knowledge", 2.0),
    ("war", "glory", 3.0), ("war", "home", 1.0),
    ("highborn", "power", 4.0), ("highborn", "glory", 1.0),
    ("heroblood", "glory", 4.0),
    ("temple", "faith", 5.0),
    ("forge", "wealth", 2.0), ("forge", "knowledge", 2.0),
    ("trade", "wealth", 4.0),
    ("sea", "glory", 1.0), ("sea", "wealth", 2.0),
    ("poor", "wealth", 3.0), ("poor", "power", 1.0),
    ("hearth or road", "home", 3.0), ("hearth or road", "love", 2.0),
    ("orphan", "home", 1.5), ("orphan", "power", 1.0),
    ("ambitious", "power", 3.0), ("ambitious", "glory", 2.0),
    ("greedy", "wealth", 3.0),
    ("zealous", "faith", 4.0),
    ("lustful", "love", 2.0),
    ("gregarious", "love", 1.5),
    ("content", "home", 3.0),
    ("humble", "home", 2.0),
    ("brave", "glory", 2.0),
    ("wrathful", "glory", 1.5),
    ("diligent", "knowledge", 2.0),
    ("lazy", "home", 2.0),
    ("compassionate", "love", 1.5),
    ("cynical", "wealth", 1.0),
    ("genius or artistic", "knowledge", 3.0),
    ("a killer to avenge", "vengeance", 6.0), ("vengeful", "vengeance", 8.0), ("forgiving", "vengeance", -5.0),
];
/// The width of the hidden layer of the part of an ambition mind that learns what the table cannot say.
const AMB_HIDDEN: usize = 12;
/// No ambition open to someone weighs less than this, so none can be learnt out of reach for good.
const AMB_FLOOR: f64 = 0.05;
/// Nor less than this share of what the seeded table gave it for them.
const AMB_FLOOR_SHARE: f64 = 0.25;
/// How far one lesson moves an ambition mind (its learning rate).
const AMB_LR: f64 = 0.05;
/// No one lesson pushes an ambition's weight harder than this, as the push grows without bound near the floor.
const AMB_STEP_CLIP: f64 = 1.0;
/// How far each lesson pulls an ambition mind back towards its seeded table.
const AMB_ANCHOR: f64 = 0.002;
/// The share of ambitions a new people's mind expects to be reached, before it has seen any.
const AMB_BASELINE_START: f64 = 0.3;
/// How far each life judged moves that expectation towards what happened.
const AMB_BASELINE_RATE: f64 = 0.02;
/// Vengeance, in the order of `lives::AMBITIONS`: the one ambition that is closed to most.
pub const VENGEANCE: usize = 7;

/// The place of a feature in `AMBITION_FEATURES`, by name.
fn feature_named(name: &str) -> usize {
    AMBITION_FEATURES.iter().position(|f| *f == name).unwrap_or_else(|| panic!("no ambition feature is named {name}"))
}

/// The place of an ambition in `lives::AMBITIONS`, by name.
fn ambition_named(name: &str) -> usize {
    AMBITIONS.iter().position(|a| a.0 == name).unwrap_or_else(|| panic!("no ambition is named {name}"))
}

/// A people's mind for ambitions: what it has learnt about which ambitions its young can reach.
///
/// The weight it gives an ambition for someone is the sum of two networks' answers: `lin`, the old table, and
/// `deep`, which starts silent. The chance of an ambition is its weight over the sum of all of them.
#[derive(Clone, Debug)]
pub struct AmbitionMind {
    /// The old table, as one layer (a weight for each feature and ambition, and each ambition's base); it keeps
    /// learning.
    pub lin: Mlp,
    /// A hidden layer beside it that starts silent and learns what the table cannot say (two facts that matter
    /// only together).
    pub deep: Mlp,
    /// The table as it was seeded when the world began (nothing to do with the world's seed), so the Minds tab can
    /// show how far the people has moved from it. It never changes.
    pub seed: Mlp,
    /// The share of ambitions the people has come to expect its young to reach: a lesson teaches by how far a life
    /// did better or worse than this.
    pub baseline: f64,
    /// How many of its young have chosen each ambition (in the order of `lives::AMBITIONS`).
    pub chosen: [u32; AMBITION_N],
    /// How many lives were judged to have reached each ambition.
    pub met: [u32; AMBITION_N],
    /// How many lives were judged not to have reached it.
    pub unmet: [u32; AMBITION_N],
}

impl AmbitionMind {
    /// A people's mind as every world begins it: exactly the old table, with a silent network beside it.
    pub fn new(rng: &mut Pcg64) -> AmbitionMind {
        let mut lin = Mlp::zeros(&[AMB_F, AMBITION_N]);
        for a in 0..AMBITION_N { if a != VENGEANCE { let at = lin.bias_at(0, a); lin.w[at] = AMB_BASE; } }
        for &(feature, ambition, weight) in AMB_TABLE.iter() {
            let at = lin.weight_at(0, ambition_named(ambition), feature_named(feature));
            lin.w[at] += weight;
        }
        let deep = Mlp::new(&[AMB_F, AMB_HIDDEN, AMBITION_N], rng, true);
        AmbitionMind { seed: lin.clone(), lin, deep, baseline: AMB_BASELINE_START, chosen: [0; AMBITION_N], met: [0; AMBITION_N], unmet: [0; AMBITION_N] }
    }

    /// The weight of each ambition for someone (`x` is one value for each of `AMBITION_FEATURES`), and whether it is
    /// free to learn (not held at its floor or barred). Vengeance weighs nothing unless `can_avenge`.
    pub fn weights(&self, x: &[f64], can_avenge: bool) -> ([f64; AMBITION_N], [bool; AMBITION_N]) {
        let (table, beside, seeded) = (self.lin.predict(x), self.deep.predict(x), self.seed.predict(x));
        let (mut w, mut free) = ([0.0; AMBITION_N], [false; AMBITION_N]);
        for i in 0..AMBITION_N {
            let z = table[i] + beside[i];
            if i == VENGEANCE && !can_avenge { continue; }
            // the floor is a quarter of what the old table gave, and never under AMB_FLOOR, so no ambition the table
            // allowed can be learnt out of reach for good
            let floor = (AMB_FLOOR_SHARE * seeded[i]).max(AMB_FLOOR);
            if z < floor || z.is_nan() { w[i] = floor; } else { w[i] = z; free[i] = true; }
        }
        (w, free)
    }

    /// The chance of each ambition for someone: its weight as a share of all the weights. All zero when no
    /// ambition weighs anything.
    pub fn chances(&self, x: &[f64], can_avenge: bool) -> [f64; AMBITION_N] { shares(&self.weights(x, can_avenge).0) }

    /// The chances the mind gave when the world began, before it had learnt anything.
    pub fn chances_as_seeded(&self, x: &[f64], can_avenge: bool) -> [f64; AMBITION_N] {
        let seeded = self.seed.predict(x);
        let mut w = [0.0; AMBITION_N];
        for i in 0..AMBITION_N { if i != VENGEANCE || can_avenge { w[i] = seeded[i].max(AMB_FLOOR); } }
        shares(&w)
    }

    /// The table's weight for one feature and ambition, now and as seeded.
    pub fn table(&self, feature: usize, ambition: usize) -> (f64, f64) {
        let i = self.lin.weight_at(0, ambition, feature);
        (self.lin.w[i], self.seed.w[i])
    }

    /// A lesson from one life: the ambition chosen, and whether it was reached (a policy-gradient step on the
    /// chance of choosing it, against the people's running average).
    pub fn learn(&mut self, x: &[f64], can_avenge: bool, chose: usize, reached: bool) {
        let (w, free) = self.weights(x, can_avenge);
        let total: f64 = w.iter().sum();
        if total <= 0.0 || w[chose] <= 0.0 { return; }
        let reward = if reached { 1.0 } else { 0.0 };
        // how much better or worse this life went than the people has come to expect
        let advantage = reward - self.baseline;
        self.baseline += AMB_BASELINE_RATE * (reward - self.baseline);
        if reached { self.met[chose] += 1; } else { self.unmet[chose] += 1; }
        let mut step = [0.0; AMBITION_N];
        for j in 0..AMBITION_N {
            if j == VENGEANCE && !can_avenge { continue; }
            // how the chance of the ambition chosen rises as this ambition's weight rises
            let slope = if j == chose { 1.0 / w[j] } else { 0.0 } - 1.0 / total;
            // a step on an ambition held at its floor is taken only if it would lift it back (it used to get no step at
            // all, so a floored ambition stayed floored for ever); every step is clipped, as 1/w near the floor is huge
            if !free[j] && advantage * slope <= 0.0 { continue; }
            step[j] = (-advantage * slope).clamp(-AMB_STEP_CLIP, AMB_STEP_CLIP);
        }
        self.lin.backprop(x, &step, AMB_LR);
        self.deep.backprop(x, &step, AMB_LR);
        // each lesson also pulls the mind a little back towards the table it was seeded with: a people keeps learning
        // which ambitions its young reach, but the easiest one cannot crowd out every other for good
        for (w, w0) in self.lin.w.iter_mut().zip(&self.seed.w) { *w += AMB_ANCHOR * (w0 - *w); }
        for w in self.deep.w.iter_mut() { *w *= 1.0 - AMB_ANCHOR; }
    }
}

/// Each weight as a share of them all (all zero when they sum to nothing).
fn shares(w: &[f64; AMBITION_N]) -> [f64; AMBITION_N] {
    let total: f64 = w.iter().sum();
    let mut s = [0.0; AMBITION_N];
    if total > 0.0 { for i in 0..AMBITION_N { s[i] = w[i] / total; } }
    s
}

/// What an ambition mind saw of someone, unpacked from `Character::ambition_seen`: one value for each of
/// `AMBITION_FEATURES`, and whether vengeance was open to them.
pub fn unpack_seen(bits: u32) -> ([f64; AMB_F], bool) {
    let mut x = [0.0; AMB_F];
    for (i, v) in x.iter_mut().enumerate() { if bits & (1 << i) != 0 { *v = 1.0; } }
    (x, bits & (1 << CAN_AVENGE_BIT) != 0)
}

// ------------------------------------------------------------------ the world's side

impl State {
    /// Grow a house's mind the first time it needs one: a changed copy of its parent house's, or of the house of
    /// its founder's father or mother, or else one of its own.
    pub fn ensure_mind(&mut self, h: usize) {
        if h == NONE || h >= self.houses.len() || self.houses[h].mind.is_some() { return; }
        let y = self.year;
        let f = self.houses[h].founder;
        let mut from = self.houses[h].parent;
        if from == NONE || self.houses[from].mind.is_none() {
            from = NONE;
            if f < self.chars.len() {
                for p in [self.chars[f].father, self.chars[f].mother] {
                    if p == NONE { continue; }
                    let ph = self.chars[p].house;
                    if ph != NONE && ph != h && self.houses[ph].mind.is_some() { from = ph; break; }
                }
            }
        }
        let m = match self.houses.get(from).and_then(|x| x.mind.as_ref()) {
            Some(pm) => pm.offspring(&mut self.mind_rng, from, y),
            None => HouseMind::original(&mut self.mind_rng, y),
        };
        self.houses[h].mind = Some(Box::new(m));
    }

    /// A cadet branch carries a changed copy of its parent house's mind.
    pub fn mind_on_branch(&mut self, parent: usize, h: usize) {
        self.houses[h].parent = parent;
        self.ensure_mind(parent);
        let y = self.year;
        if let Some(pm) = self.houses[parent].mind.as_ref() {
            let m = pm.offspring(&mut self.mind_rng, parent, y);
            self.houses[h].mind = Some(Box::new(m));
        }
    }

    /// A new reign: the house's mind passes to the new ruler a little changed, and a doctrine that turns is told.
    /// `h` is the house, `k` the realm and `ruler` the one now crowned.
    pub fn mind_on_reign(&mut self, h: usize, k: usize, ruler: usize) {
        if h == NONE { return; }
        self.ensure_mind(h);
        let y = self.year;
        let Some(m) = self.houses[h].mind.as_mut() else { return };
        let before = m.doctrine();
        // the house's first reign under a mind takes it as it is; every later one changes it
        if m.reigns > 0 { m.drift(&mut self.mind_rng, REIGN_SIGMA, REIGN_RATE); }
        m.reigns += 1;
        let now = m.doctrine();
        // the first entry is the doctrine the house began with and is kept; the next oldest makes room
        if m.history.len() >= HISTORY_CAP { m.history.remove(1); }
        m.history.push((y, now));
        if m.reigns < 2 { return; }
        let mut turns = vec![];
        for (i, up, down) in TOLD_TURNS {
            if now[i] - before[i] < TURN && before[i] - now[i] < TURN { continue; }
            if before[i] < 0.0 && now[i] > 0.0 { turns.push(format!("from {down} to {up}")); }
            if before[i] > 0.0 && now[i] < 0.0 { turns.push(format!("from {up} to {down}")); }
        }
        if turns.is_empty() { return; }
        let what = turns.join(", and ");
        let text = format!("**A change of doctrine.** In the reign of {}, {} of {} turns {what}.", self.who(ruler), self.houses[h].name, self.realms[k].name);
        self.doctrine_turns.push((y, h, k, what));
        self.say("politics", text, true);
    }

    /// The mean army of the living realms, against which each realm's own is measured (1 when no realm lives).
    pub fn mean_army(&self) -> f64 {
        let alive: Vec<usize> = (0..self.realms.len()).filter(|&k| self.active(k)).collect();
        if alive.is_empty() { 1.0 } else { alive.iter().map(|&k| self.realms[k].army_power).sum::<f64>() / alive.len() as f64 }
    }

    /// What a realm's ruling house sees this year: one value for each of `POLICY_INPUTS`, in that order, each about
    /// 0 to 1. `mean_army` is `State::mean_army`. The realm must have a ruler.
    pub fn policy_inputs(&self, k: usize, mean_army: f64) -> [f64; POLICY_IN] {
        let y = self.year;
        let realm = &self.realms[k];
        let r = realm.ruler;
        let rc = &self.chars[r];
        let (mut poor, mut people) = (0.0, 0.0);
        for t in self.alive_towns_of(k) { for c in 0..3 { let (n, _, pv) = self.towns[t].cls[c]; poor += n * pv; people += n; } }
        let revenue = (realm.income * realm.tax_now * realm.collect).max(1.0);
        let steward = realm.council[SEAT_STEWARD];
        let s = if steward != NONE { self.chars[steward].attr(ATTR_STEWARDSHIP, y) } else { 0.0 };
        let wars = if k < self.war.len() { self.war[k].iter().filter(|&&w| w).count() } else { 0 };
        let b = |t: &str| rc.has_trait(t) as u8 as f64;
        [
            // poverty: the share of the realm's people who are poor
            if people > 0.0 { poor / people } else { 0.0 },
            // debt: years of revenue owed, three years or more reading as 1
            ((-realm.gold).max(0.0) / revenue / REVENUE_YEARS_FULL).min(1.0),
            // distress: the realm's economic distress, as the economy keeps it
            realm.econ_distress,
            // treasury: years of revenue in hand (below zero when in debt), three years reading as 1
            (realm.gold / revenue).clamp(-REVENUE_YEARS_FULL, REVENUE_YEARS_FULL) / REVENUE_YEARS_FULL,
            // legitimacy: the ruler's, in 1
            rc.legitimacy.unwrap_or(LEGITIMACY_UNKNOWN) / PER_CENT,
            // wars: how many it is fighting, three or more reading as 1
            (wars as f64 / WARS_FULL).min(1.0),
            // army share: its army against the mean army (a half is an army of the usual size)
            realm.army_power / (realm.army_power + mean_army).max(1.0),
            // tyranny: the ruler's, in 1
            (rc.tyranny / PER_CENT).clamp(0.0, 1.0),
            // era: the age its people have reached, the last reading as 1
            self.cultures[realm.people].era as f64 / ERA_FULL,
            // judgement: the ruler's stewardship and the steward's, a middling pair reading as about a half
            ((rc.attr(ATTR_STEWARDSHIP, y) + STEWARD_WEIGHT * s) / 2.0 / ATTRIBUTE_FULL).clamp(0.0, JUDGEMENT_CAP),
            // the ruler's nature: one for each trait held
            b("compassionate"), b("greedy"), b("wrathful"), b("just"),
        ]
    }

    /// Each realm's policy for the year, read from its ruling house's mind before the year's statecraft.
    pub fn minds_year(&mut self) {
        let n = self.realms.len();
        self.policy.resize(n, [0.0; POLICY_N]);
        let mean_army = self.mean_army();
        for k in 0..n {
            self.policy[k] = [0.0; POLICY_N];
            if !self.active(k) { continue; }
            let h = self.chars[self.realms[k].ruler].house;
            if h == NONE { continue; }
            self.ensure_mind(h);
            let x = self.policy_inputs(k, mean_army);
            if let Some(m) = self.houses[h].mind.as_ref() { self.policy[k] = m.read(&x); }
        }
        if !self.hands.is_empty() { self.hands_on_policy(); }
    }

    /// A realm's leaning this year on one policy (`p` is one of `P_RELIEF` to `P_PEACE`), in [-1, 1]. Zero, the old
    /// rules, for a realm with no mind yet. This is what the rules ask; to tell a player what a realm leans to and
    /// why, ask `State::explain`.
    pub fn lean(&self, k: usize, p: usize) -> f64 { self.policy.get(k).map(|x| x[p]).unwrap_or(0.0) }

    /// The court weights of the house ruling realm `k`, if it has a mind: what it weighs for its council
    /// (`COUNCIL_FEATURES`) and for a match (`MATCH_FEATURES`).
    pub fn court_weights(&self, k: usize) -> Option<([f64; COUNCIL_N], [f64; MATCH_N])> {
        let realm = self.realms.get(k)?;
        let h = if realm.ruler != NONE { self.chars[realm.ruler].house } else { realm.house };
        self.houses.get(h)?.mind.as_ref().map(|m| (m.council, m.matches))
    }

    /// What an ambition mind sees of a young person (one value for each of `AMBITION_FEATURES`), and whether they
    /// have a parent's killer to avenge.
    pub fn ambition_features(&self, c: usize) -> ([f64; AMB_F], bool) {
        let ch = &self.chars[c];
        let mut x = [0.0; AMB_F];
        match AMBITION_FEATURES[..F_HEARTH_OR_ROAD].iter().position(|o| *o == ch.origin) { Some(i) => x[i] = 1.0, None => x[F_HEARTH_OR_ROAD] = 1.0 }
        if ch.orphan { x[F_ORPHAN] = 1.0; }
        for (i, t) in AMBITION_FEATURES[F_FIRST_TRAIT..F_GIFTED].iter().enumerate() { if ch.has_trait(t) { x[F_FIRST_TRAIT + i] = 1.0; } }
        if ch.has(gene("genius")) || ch.has(gene("artistic")) { x[F_GIFTED] = 1.0; }
        let killer = ch.orphaned_by;
        let can = killer != NONE && self.chars[killer].alive;
        if can {
            x[F_KILLER_LIVES] = 1.0;
            if ch.has_trait("vengeful") { x[F_VENGEFUL] = 1.0; }
            if ch.has_trait("forgiving") { x[F_FORGIVING] = 1.0; }
        }
        (x, can)
    }

    /// The weight of each ambition for someone coming of age, from their people's mind.
    pub fn ambition_weights(&self, c: usize) -> [f64; AMBITION_N] {
        let (x, can) = self.ambition_features(c);
        self.ambition_minds[self.chars[c].people].weights(&x, can).0
    }

    /// The ambition mind's input for someone, packed to be kept until their life is judged (`unpack_seen` reads it
    /// back): bit i is set for feature i, and `CAN_AVENGE_BIT` when vengeance was open to them.
    pub fn ambition_seen(&self, c: usize) -> u32 {
        let (x, can) = self.ambition_features(c);
        let mut bits = (0..AMB_F).filter(|&i| x[i] != 0.0).fold(0u32, |b, i| b | 1 << i);
        if can { bits |= 1 << CAN_AVENGE_BIT; }
        bits
    }

    /// A life judged: its ambition reached, or not by the last quarter of the life. Each life teaches once.
    pub fn judge_ambition(&mut self, c: usize, reached: bool) {
        if self.chars[c].ambition_judged { return; }
        self.chars[c].ambition_judged = true;
        let Some(a) = AMBITIONS.iter().position(|x| x.0 == self.chars[c].ambition) else { return };
        // taught on what the choice saw, not on the person as they are now
        let (x, can) = unpack_seen(self.chars[c].ambition_seen);
        let p = self.chars[c].people;
        self.ambition_minds[p].learn(&x, can, a, reached);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rng(n: u128) -> Pcg64 { Pcg64::from_state(n * 0x9E37_79B9_7F4A_7C15 + 3, 0xDA3E_39CB_94B9_5BDB) }

    /// A thousand reigns of drift keep a line of minds near the spread it started with, so doctrines do not all pin
    /// at the ends of their range.
    #[test]
    fn a_long_line_of_minds_stays_bounded() {
        let mut r = rng(7);
        let rms = |m: &HouseMind| (m.policy.w.iter().map(|w| w * w).sum::<f64>() / m.policy.w.len() as f64).sqrt();
        let mut m = HouseMind::original(&mut r, 0);
        let start = rms(&m);
        for _ in 0..1000 { m.drift(&mut r, REIGN_SIGMA, REIGN_RATE); }
        assert!(rms(&m) < 2.0 * start, "weights spread from {start:.3} to {:.3}", rms(&m));
    }

    /// The seeded mind gives exactly the old table's weights.
    #[test]
    fn ambition_mind_starts_as_the_old_table() {
        let m = AmbitionMind::new(&mut rng(1));
        // a highborn, ambitious, greedy orphan with a living killer, vengeful
        let mut x = [0.0; AMB_F];
        x[3] = 1.0; x[11] = 1.0; x[12] = 1.0; x[13] = 1.0; x[26] = 1.0; x[27] = 1.0;
        let (w, _) = m.weights(&x, true);
        // glory 1+1(highborn)+2(ambitious), wealth 1+3, knowledge 1, faith 1, power 1+4+1(orphan)+3, love 1, home 1+1.5, vengeance 6+8
        assert_eq!(w, [4.0, 4.0, 1.0, 1.0, 9.0, 1.0, 2.5, 14.0]);
        let mut y = [0.0; AMB_F];
        y[10] = 1.0;
        assert_eq!(m.weights(&y, false).0, [1.0, 1.0, 1.0, 1.0, 1.0, 3.0, 4.0, 0.0]);
    }

    #[test]
    fn reaching_an_ambition_makes_it_likelier() {
        let mut m = AmbitionMind::new(&mut rng(2));
        let mut x = [0.0; AMB_F];
        x[7] = 1.0; // raised in trade
        let p = |m: &AmbitionMind| { let (w, _) = m.weights(&x, false); w[1] / w.iter().sum::<f64>() };
        let before = p(&m);
        for _ in 0..50 { m.learn(&x, false, 1, true); }
        assert!(p(&m) > before, "{} after, {} before", p(&m), before);
        let mut n = AmbitionMind::new(&mut rng(2));
        for _ in 0..50 { n.learn(&x, false, 1, false); }
        assert!(p(&n) < before);
    }

    #[test]
    fn vengeance_needs_a_killer() {
        let m = AmbitionMind::new(&mut rng(3));
        let x = [1.0; AMB_F];
        assert_eq!(m.weights(&x, false).0[VENGEANCE], 0.0);
        assert!(m.weights(&x, true).0[VENGEANCE] > 0.0);
    }

    #[test]
    fn house_minds_breed_true_with_drift() {
        let mut r = rng(4);
        let a = HouseMind::original(&mut r, 0);
        assert!(a.doctrine().iter().all(|d| d.abs() <= 1.0));
        let b = a.offspring(&mut r, 7, 50);
        assert_eq!(b.lineage, 7);
        assert_eq!(b.generation, a.generation + 1);
        assert!(a.policy.distance(&b.policy) > 0.0);
        assert!(b.council.iter().chain(b.matches.iter()).all(|w| w.abs() <= COURT_LIMIT));
        let again = HouseMind::original(&mut rng(4), 0);
        assert_eq!(a.policy, again.policy);
    }

    /// The table by name is the table by position that ambitions were chosen by before: (feature, ambition, weight).
    #[test]
    fn the_named_table_is_the_old_table() {
        const OLD: [(usize, usize, f64); 39] = [
            (0, 1, 3.0), (0, 6, 2.0), (1, 3, 2.0), (1, 2, 2.0), (2, 0, 3.0), (2, 6, 1.0), (3, 4, 4.0), (3, 0, 1.0), (4, 0, 4.0), (5, 3, 5.0),
            (6, 1, 2.0), (6, 2, 2.0), (7, 1, 4.0), (8, 0, 1.0), (8, 1, 2.0), (9, 1, 3.0), (9, 4, 1.0), (10, 6, 3.0), (10, 5, 2.0),
            (11, 6, 1.5), (11, 4, 1.0), (12, 4, 3.0), (12, 0, 2.0), (13, 1, 3.0), (14, 3, 4.0), (15, 5, 2.0), (16, 5, 1.5), (17, 6, 3.0),
            (18, 6, 2.0), (19, 0, 2.0), (20, 0, 1.5), (21, 2, 2.0), (22, 6, 2.0), (23, 5, 1.5), (24, 1, 1.0), (25, 2, 3.0),
            (26, 7, 6.0), (27, 7, 8.0), (28, 7, -5.0),
        ];
        let named: Vec<(usize, usize, f64)> = AMB_TABLE.iter().map(|&(f, a, w)| (feature_named(f), ambition_named(a), w)).collect();
        assert_eq!(named, OLD.to_vec());
        assert_eq!((AMBITION_N, ambition_named("vengeance")), (8, VENGEANCE));
        assert_eq!((AMBITION_FEATURES[F_HEARTH_OR_ROAD], AMBITION_FEATURES[F_ORPHAN], AMBITION_FEATURES[F_FIRST_TRAIT], AMBITION_FEATURES[F_GIFTED]),
                   ("hearth or road", "orphan", "ambitious", "genius or artistic"));
        assert_eq!((AMBITION_FEATURES[F_KILLER_LIVES], AMBITION_FEATURES[F_VENGEFUL], AMBITION_FEATURES[F_FORGIVING]), ("a killer to avenge", "vengeful", "forgiving"));
    }

    /// What a choice saw is kept in one number and read back as it was.
    #[test]
    fn what_was_seen_packs_and_unpacks() {
        let bits = (1 << 3) | (1 << F_ORPHAN) | (1 << F_KILLER_LIVES) | (1 << CAN_AVENGE_BIT);
        let (x, can) = unpack_seen(bits);
        assert!(can);
        assert_eq!((0..AMB_F).filter(|&i| x[i] != 0.0).collect::<Vec<_>>(), vec![3, F_ORPHAN, F_KILLER_LIVES]);
        assert_eq!(unpack_seen(1 << F_HEARTH_OR_ROAD), ({ let mut y = [0.0; AMB_F]; y[F_HEARTH_OR_ROAD] = 1.0; y }, false));
    }

    /// Chances are the weights as shares, and a mind that has learnt nothing gives the chances it was seeded with.
    #[test]
    fn chances_are_shares_of_the_weights() {
        let m = AmbitionMind::new(&mut rng(5));
        let mut x = [0.0; AMB_F];
        x[F_HEARTH_OR_ROAD] = 1.0;
        let c = m.chances(&x, false);
        assert!((c.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        assert_eq!(c[6], 4.0 / 12.0);
        assert_eq!(c[VENGEANCE], 0.0);
        assert_eq!(c, m.chances_as_seeded(&x, false));
    }

    /// A doctrine is remembered at each reign, and the one of fifty years back is the newest at least that old.
    #[test]
    fn a_house_remembers_its_doctrine() {
        let mut r = rng(6);
        let mut m = HouseMind::original(&mut r, 100);
        let first = m.born;
        for y in [120, 150, 190] { m.drift(&mut r, REIGN_SIGMA, REIGN_RATE); let d = m.doctrine(); m.history.push((y, d)); }
        assert_eq!(m.doctrine_before(200, 50), (150, m.history[2].1));
        assert_eq!(m.doctrine_before(200, 5), (190, m.doctrine()));
        assert_eq!(m.doctrine_before(140, 50), (100, first));
    }
}
