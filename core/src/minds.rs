//! The world's minds: the great houses' doctrines and the peoples' learned ambitions (built on `mind`).
//!
//! **House minds.** A ruling house carries a small network that leans its rulers' choices: relief for the poor,
//! relief from taxes, thrift, forced loans, going to war and suing for peace. It also carries two short lists of
//! weights for its court: whom it seats on the council and whom its children marry. Every new reign hands the
//! house's mind on a little changed; a cadet branch carries a changed copy away; a house raised from nothing
//! takes after its founder's parents' houses, or starts with a mild doctrine of its own. Nothing picks the good
//! doctrines. Houses that rule badly lose legitimacy, prestige and thrones, and the minds that last are the ones
//! that kept them.
//!
//! **Ambition minds.** Each people carries a network seeded with exactly the weights ambitions were chosen by
//! before (origin, upbringing, traits), so a new world starts with the old behaviour. It then learns which
//! ambitions its young actually reach: when a life's ambition is met, or judged unmet late in life, the choice
//! that led to it is made a little more or a little less likely for people like them.

use crate::lives::AMBITIONS;
use crate::mind::{squash, Mlp};
use crate::people::*;
use crate::rng::Pcg64;
use crate::state::State;

// ------------------------------------------------------------------ house minds

pub const POLICY_N: usize = 6;
/// What a house's mind leans on, in the order of its outputs. Each is read in [-1, 1]; zero is the old rules.
pub const POLICY: [&str; POLICY_N] = ["relief", "tax relief", "thrift", "forced loans", "war", "peace"];
pub const P_RELIEF: usize = 0;
pub const P_TAX_RELIEF: usize = 1;
pub const P_THRIFT: usize = 2;
pub const P_LOANS: usize = 3;
pub const P_WAR: usize = 4;
pub const P_PEACE: usize = 5;

pub const POLICY_IN: usize = 14;
/// What a house's mind sees of its realm and its ruler, each scaled to about 0 to 1.
pub const POLICY_INPUTS: [&str; POLICY_IN] = ["poverty", "debt", "distress", "treasury", "legitimacy", "wars", "army share", "tyranny",
                                              "era", "judgement", "compassionate", "greedy", "wrathful", "just"];
const POLICY_SHAPE: [usize; 3] = [POLICY_IN, 8, POLICY_N];
/// A settled year (some poverty, no debt, at peace, a middling ruler): the situation a doctrine is read in.
pub const REFERENCE: [f64; POLICY_IN] = [0.35, 0.0, 0.0, 0.3, 0.6, 0.0, 0.5, 0.05, 0.33, 0.5, 0.0, 0.0, 0.0, 0.0];

/// What a house weighs in a council candidate besides the seat's own skill (which starts as the whole score).
pub const COUNCIL_FEATURES: [&str; 5] = ["skill", "loyalty", "kin", "renown", "years"];
/// What a house weighs in a match besides renown (which starts as the whole score).
pub const MATCH_FEATURES: [&str; 4] = ["renown", "house prestige", "liking", "youth"];

const REIGN_SIGMA: f64 = 0.08;
const REIGN_RATE: f64 = 0.25;
const BRANCH_SIGMA: f64 = 0.12;
const BRANCH_RATE: f64 = 0.4;
const ORIGINAL_SIGMA: f64 = 0.1;
const COURT_SIGMA: f64 = 0.08;
const COURT_LIMIT: f64 = 3.0;
/// Each change pulls a house mind's policy weights this share back toward zero. Without it a line of minds is a random
/// walk: after 150 reigns its weights have twice their starting spread and every doctrine sits pinned at -1 or +1.
/// With it the spread holds near where a new mind starts, and a lineage's memory has a half-life of about 115 reigns.
const DRIFT_PULL: f64 = 0.006;
const HISTORY_CAP: usize = 48;
/// How far a doctrine must swing, across zero, between two reigns to be told in the chronicle.
const TURN: f64 = 0.2;

#[derive(Clone, Debug)]
pub struct HouseMind {
    pub policy: Mlp,
    pub council: [f64; 5],
    pub matches: [f64; 4],
    /// Changes since the line began (each reign and each branching is one).
    pub generation: u32,
    /// The house this mind came from; NONE for one that began with its house.
    pub lineage: usize,
    /// Its doctrine when the house took it up, and at each reign since (year, doctrine), the oldest kept.
    pub born: [f64; POLICY_N],
    pub history: Vec<(i64, [f64; POLICY_N])>,
    pub reigns: u32,
}

impl HouseMind {
    /// A mind that begins with its house: a mild doctrine of its own, and a court that weighs skill and renown only.
    pub fn original(rng: &mut Pcg64, year: i64) -> HouseMind {
        let mut policy = Mlp::new(&POLICY_SHAPE, rng, true);
        policy.mutate(rng, ORIGINAL_SIGMA, 1.0);
        let mut m = HouseMind { policy, council: [1.0, 0.0, 0.0, 0.0, 0.0], matches: [1.0, 0.0, 0.0, 0.0], generation: 0, lineage: NONE,
                                born: [0.0; POLICY_N], history: vec![], reigns: 0 };
        m.born = m.doctrine();
        m.history.push((year, m.born));
        m
    }

    /// A changed copy for a new house of the line.
    pub fn offspring(&self, rng: &mut Pcg64, lineage: usize, year: i64) -> HouseMind {
        let mut m = self.clone();
        m.drift(rng, BRANCH_SIGMA, BRANCH_RATE);
        m.lineage = lineage;
        m.reigns = 0;
        m.born = m.doctrine();
        m.history = vec![(year, m.born)];
        m
    }

    pub fn drift(&mut self, rng: &mut Pcg64, sigma: f64, rate: f64) {
        for w in self.policy.w.iter_mut() { *w *= 1.0 - DRIFT_PULL; }
        self.policy.mutate(rng, sigma, rate);
        let a = COURT_SIGMA * 3f64.sqrt();
        for w in self.council.iter_mut().chain(self.matches.iter_mut()) {
            *w = (*w + rng.uniform(-a, a)).clamp(-COURT_LIMIT, COURT_LIMIT);
        }
        self.generation += 1;
    }

    /// The house's leanings in a given year.
    pub fn read(&self, x: &[f64]) -> [f64; POLICY_N] {
        let o = self.policy.predict(x);
        let mut p = [0.0; POLICY_N];
        for i in 0..POLICY_N { p[i] = squash(o[i]); }
        p
    }

    /// Its leanings in a settled year: what the house believes.
    pub fn doctrine(&self) -> [f64; POLICY_N] { self.read(&REFERENCE) }

    /// How far its doctrine has moved since the house took it up.
    pub fn drift_since_born(&self) -> f64 {
        let d = self.doctrine();
        (0..POLICY_N).map(|i| (d[i] - self.born[i]).abs()).sum::<f64>() / POLICY_N as f64
    }
}

// ------------------------------------------------------------------ ambition minds

pub const AMB_F: usize = 29;
/// What an ambition mind sees of a young person coming of age.
pub const AMBITION_FEATURES: [&str; AMB_F] = ["hunger", "plague", "war", "highborn", "heroblood", "temple", "forge", "trade", "sea", "poor",
    "hearth or road", "orphan", "ambitious", "greedy", "zealous", "lustful", "gregarious", "content", "humble", "brave", "wrathful",
    "diligent", "lazy", "compassionate", "cynical", "genius or artistic", "a killer to avenge", "vengeful", "forgiving"];
const AMB_ORIGINS: [&str; 10] = ["hunger", "plague", "war", "highborn", "heroblood", "temple", "forge", "trade", "sea", "poor"];
const AMB_TRAITS: [&str; 13] = ["ambitious", "greedy", "zealous", "lustful", "gregarious", "content", "humble", "brave", "wrathful",
                                "diligent", "lazy", "compassionate", "cynical"];
/// The weights ambitions were chosen by before the networks (`lives::choose_ambition` until rules 3):
/// (feature, ambition, weight) over a base of one for every ambition but vengeance.
const AMB_TABLE: [(usize, usize, f64); 39] = [
    (0, 1, 3.0), (0, 6, 2.0), (1, 3, 2.0), (1, 2, 2.0), (2, 0, 3.0), (2, 6, 1.0), (3, 4, 4.0), (3, 0, 1.0), (4, 0, 4.0), (5, 3, 5.0),
    (6, 1, 2.0), (6, 2, 2.0), (7, 1, 4.0), (8, 0, 1.0), (8, 1, 2.0), (9, 1, 3.0), (9, 4, 1.0), (10, 6, 3.0), (10, 5, 2.0),
    (11, 6, 1.5), (11, 4, 1.0), (12, 4, 3.0), (12, 0, 2.0), (13, 1, 3.0), (14, 3, 4.0), (15, 5, 2.0), (16, 5, 1.5), (17, 6, 3.0),
    (18, 6, 2.0), (19, 0, 2.0), (20, 0, 1.5), (21, 2, 2.0), (22, 6, 2.0), (23, 5, 1.5), (24, 1, 1.0), (25, 2, 3.0),
    (26, 7, 6.0), (27, 7, 8.0), (28, 7, -5.0),
];
const AMB_FLOOR: f64 = 0.05;
const AMB_LR: f64 = 0.05;
/// How far each lesson pulls an ambition mind back toward its seeded table.
const AMB_ANCHOR: f64 = 0.002;
const VENGEANCE: usize = 7;

#[derive(Clone, Debug)]
pub struct AmbitionMind {
    /// The old table, as one layer; it keeps learning.
    pub lin: Mlp,
    /// A hidden layer beside it that starts silent and learns what the table cannot say.
    pub deep: Mlp,
    /// The table as seeded, so the Minds tab can show how far the people has moved from it.
    pub seed: Mlp,
    pub baseline: f64,
    pub chosen: [u32; 8],
    pub met: [u32; 8],
    pub unmet: [u32; 8],
}

impl AmbitionMind {
    pub fn new(rng: &mut Pcg64) -> AmbitionMind {
        let mut lin = Mlp::zeros(&[AMB_F, 8]);
        for j in 0..8 { if j != VENGEANCE { lin.w[j * (AMB_F + 1) + AMB_F] = 1.0; } }
        for &(f, a, x) in AMB_TABLE.iter() { lin.w[a * (AMB_F + 1) + f] += x; }
        let deep = Mlp::new(&[AMB_F, 12, 8], rng, true);
        AmbitionMind { seed: lin.clone(), lin, deep, baseline: 0.3, chosen: [0; 8], met: [0; 8], unmet: [0; 8] }
    }

    /// The weight of each ambition for someone, and whether it is free to learn (not held at its floor or barred).
    pub fn weights(&self, x: &[f64], can_avenge: bool) -> ([f64; 8], [bool; 8]) {
        let (a, b, s0) = (self.lin.predict(x), self.deep.predict(x), self.seed.predict(x));
        let (mut w, mut free) = ([0.0; 8], [false; 8]);
        for i in 0..8 {
            let z = a[i] + b[i];
            if i == VENGEANCE && !can_avenge { continue; }
            // the floor is a quarter of what the old table gave, and never under AMB_FLOOR, so no ambition the table
            // allowed can be learned out of reach for good
            let floor = (0.25 * s0[i]).max(AMB_FLOOR);
            if z < floor || z.is_nan() { w[i] = floor; } else { w[i] = z; free[i] = true; }
        }
        (w, free)
    }

    /// The table's weight for one feature and ambition, now and as seeded.
    pub fn table(&self, f: usize, a: usize) -> (f64, f64) {
        let i = a * (AMB_F + 1) + f;
        (self.lin.w[i], self.seed.w[i])
    }

    /// A lesson from one life: the ambition chosen, and whether it was reached (a policy-gradient step on the
    /// chance of choosing it, against the people's running average).
    pub fn learn(&mut self, x: &[f64], can_avenge: bool, chose: usize, reached: bool) {
        let (w, free) = self.weights(x, can_avenge);
        let s: f64 = w.iter().sum();
        if s <= 0.0 || w[chose] <= 0.0 { return; }
        let r = if reached { 1.0 } else { 0.0 };
        let adv = r - self.baseline;
        self.baseline += 0.02 * (r - self.baseline);
        if reached { self.met[chose] += 1; } else { self.unmet[chose] += 1; }
        let mut d = [0.0; 8];
        for j in 0..8 {
            if j == VENGEANCE && !can_avenge { continue; }
            let g = if j == chose { 1.0 / w[j] } else { 0.0 } - 1.0 / s;
            // a step on an ambition held at its floor is taken only if it would lift it back (it used to get no step at
            // all, so a floored ambition stayed floored for ever); every step is clipped, as 1/w near the floor is huge
            if !free[j] && adv * g <= 0.0 { continue; }
            d[j] = (-adv * g).clamp(-1.0, 1.0);
        }
        self.lin.backprop(x, &d, AMB_LR);
        self.deep.backprop(x, &d, AMB_LR);
        // each lesson also pulls the mind a little back toward the table it was seeded with: a people keeps learning
        // which ambitions its young reach, but the easiest one cannot crowd out every other for good
        for (w, w0) in self.lin.w.iter_mut().zip(&self.seed.w) { *w += AMB_ANCHOR * (w0 - *w); }
        for w in self.deep.w.iter_mut() { *w *= 1.0 - AMB_ANCHOR; }
    }
}

// ------------------------------------------------------------------ the world's side

impl State {
    /// Grow a house's mind the first time it needs one.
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
    pub fn mind_on_reign(&mut self, h: usize, k: usize, ruler: usize) {
        if h == NONE { return; }
        self.ensure_mind(h);
        let y = self.year;
        let Some(m) = self.houses[h].mind.as_mut() else { return };
        let before = m.doctrine();
        if m.reigns > 0 { m.drift(&mut self.mind_rng, REIGN_SIGMA, REIGN_RATE); }
        m.reigns += 1;
        let now = m.doctrine();
        if m.history.len() >= HISTORY_CAP { m.history.remove(1); }
        m.history.push((y, now));
        if m.reigns < 2 { return; }
        let mut turns = vec![];
        for (i, up, down) in [(P_WAR, "war", "peace"), (P_THRIFT, "thrift", "open-handedness"), (P_RELIEF, "relief of the poor", "a hard hand")] {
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

    /// What a realm's ruling house sees this year (`POLICY_INPUTS`).
    fn policy_inputs(&self, k: usize, mean_army: f64) -> [f64; POLICY_IN] {
        let y = self.year;
        let realm = &self.realms[k];
        let r = realm.ruler;
        let rc = &self.chars[r];
        let (mut poor, mut people) = (0.0, 0.0);
        for t in self.alive_towns_of(k) { for c in 0..3 { let (n, _, pv) = self.towns[t].cls[c]; poor += n * pv; people += n; } }
        let revenue = (realm.income * realm.tax_now * realm.collect).max(1.0);
        let steward = realm.council[1];
        let s = if steward != NONE { self.chars[steward].attr(2, y) } else { 0.0 };
        let wars = if k < self.war.len() { self.war[k].iter().filter(|&&w| w).count() } else { 0 };
        let b = |t: &str| rc.has_trait(t) as u8 as f64;
        [if people > 0.0 { poor / people } else { 0.0 }, ((-realm.gold).max(0.0) / revenue / 3.0).min(1.0), realm.econ_distress,
         (realm.gold / revenue).clamp(-3.0, 3.0) / 3.0, rc.legitimacy.unwrap_or(50.0) / 100.0, (wars as f64 / 3.0).min(1.0),
         realm.army_power / (realm.army_power + mean_army).max(1.0), (rc.tyranny / 100.0).clamp(0.0, 1.0),
         self.cultures[realm.people].era as f64 / 3.0, ((rc.attr(2, y) + 1.3 * s) / 2.0 / 20.0).clamp(0.0, 1.5),
         b("compassionate"), b("greedy"), b("wrathful"), b("just")]
    }

    /// Each realm's policy for the year, read from its ruling house's mind before the year's statecraft.
    pub fn minds_year(&mut self) {
        let n = self.realms.len();
        self.policy.resize(n, [0.0; POLICY_N]);
        let alive: Vec<usize> = (0..n).filter(|&k| self.active(k)).collect();
        let mean_army = if alive.is_empty() { 1.0 } else { alive.iter().map(|&k| self.realms[k].army_power).sum::<f64>() / alive.len() as f64 };
        for k in 0..n {
            self.policy[k] = [0.0; POLICY_N];
            if !self.active(k) { continue; }
            let h = self.chars[self.realms[k].ruler].house;
            if h == NONE { continue; }
            self.ensure_mind(h);
            let x = self.policy_inputs(k, mean_army);
            if let Some(m) = self.houses[h].mind.as_ref() { self.policy[k] = m.read(&x); }
        }
    }

    /// A realm's leaning this year on one policy (zero, the old rules, for a realm with no mind yet).
    pub fn lean(&self, k: usize, p: usize) -> f64 { self.policy.get(k).map(|x| x[p]).unwrap_or(0.0) }

    /// The court weights of the house ruling realm `k`, if it has a mind.
    pub fn court_weights(&self, k: usize) -> Option<([f64; 5], [f64; 4])> {
        let realm = self.realms.get(k)?;
        let h = if realm.ruler != NONE { self.chars[realm.ruler].house } else { realm.house };
        self.houses.get(h)?.mind.as_ref().map(|m| (m.council, m.matches))
    }

    /// What an ambition mind sees of a young person, and whether they have a parent's killer to avenge.
    pub fn ambition_features(&self, c: usize) -> ([f64; AMB_F], bool) {
        let ch = &self.chars[c];
        let mut x = [0.0; AMB_F];
        match AMB_ORIGINS.iter().position(|o| *o == ch.origin) { Some(i) => x[i] = 1.0, None => x[10] = 1.0 }
        if ch.orphan { x[11] = 1.0; }
        for (i, t) in AMB_TRAITS.iter().enumerate() { if ch.has_trait(t) { x[12 + i] = 1.0; } }
        if ch.has(gene("genius")) || ch.has(gene("artistic")) { x[25] = 1.0; }
        let killer = ch.orphaned_by;
        let can = killer != NONE && self.chars[killer].alive;
        if can {
            x[26] = 1.0;
            if ch.has_trait("vengeful") { x[27] = 1.0; }
            if ch.has_trait("forgiving") { x[28] = 1.0; }
        }
        (x, can)
    }

    /// The weight of each ambition for someone coming of age, from their people's mind.
    pub fn ambition_weights(&self, c: usize) -> [f64; 8] {
        let (x, can) = self.ambition_features(c);
        self.ambition_minds[self.chars[c].people].weights(&x, can).0
    }

    /// The ambition mind's input for someone, packed to be kept until their life is judged.
    pub fn ambition_seen(&self, c: usize) -> u32 {
        let (x, can) = self.ambition_features(c);
        let mut bits = (0..AMB_F).filter(|&i| x[i] != 0.0).fold(0u32, |b, i| b | 1 << i);
        if can { bits |= 1 << 31; }
        bits
    }

    /// A life judged: its ambition reached, or not by the last quarter of the life. Each life teaches once.
    pub fn judge_ambition(&mut self, c: usize, reached: bool) {
        if self.chars[c].ambition_judged { return; }
        self.chars[c].ambition_judged = true;
        let Some(a) = AMBITIONS.iter().position(|x| x.0 == self.chars[c].ambition) else { return };
        // taught on what the choice saw, not on the person as they are now
        let bits = self.chars[c].ambition_seen;
        let mut x = [0.0; AMB_F];
        for (i, v) in x.iter_mut().enumerate() { if bits & (1 << i) != 0 { *v = 1.0; } }
        let can = bits & (1 << 31) != 0;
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
}
