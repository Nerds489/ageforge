//! The minds, explained in plain words: what each one is, what it sees, what it leans towards and why, and what it
//! has learnt.
//!
//! **One question.** `State::explain(MindOf::...)` is the one way to ask a mind what it leans towards and why. It
//! answers for all three kinds of mind in one shape, an `Explanation`, so a page, a book and a test all read the
//! same words:
//!
//! | Ask | And it tells |
//! |---|---|
//! | `MindOf::House(h)` | the doctrine a house hands down, how it has moved, where it came from, its court |
//! | `MindOf::Realm(k)` | what the ruling house sees of the realm this year, what that leans it to, and why |
//! | `MindOf::Guild(p)` | what a people's guild of heroes would have its living heroes do, and what it has learnt |
//! | `MindOf::Hero(c)` | what that guild would have one living hero do now, and why |
//! | `MindOf::People(p)` | which ambitions a people draws its young to, and what it has learnt |
//! | `MindOf::Person(c)` | what the mind saw of one person, how it weighed their ambition, and why |
//!
//! **Why.** A reason is found by asking the network again: one thing it sees is put back to its ordinary value,
//! and the answer read a second time. The sights that move the answer most are the reasons. Nothing is guessed.
//!
//! **This module only reads.** Nothing here takes `&mut`, draws on either generator or changes a world: a mind can
//! be explained at any moment without touching how the world grows.

use crate::heroes::{HeroGuild, DEEDS, DEED_N, EXPLORE_FLOOR, GUILD_IN, GUILD_INPUTS};
use crate::lives::AMBITIONS;
use crate::minds::*;
use crate::people::NONE;
use crate::prose::{cap, list};
use crate::state::State;
use crate::tables::PEOPLES;

// ------------------------------------------------------------------ what is asked and what is answered

/// Whose mind is asked about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MindOf {
    /// A people's guild of heroes (the people's index): what it would have its living heroes do, and what it has
    /// learnt.
    Guild(usize),
    /// The guild's counsel for one living hero (a character's id), as they stand now.
    Hero(usize),
    /// A house's doctrine (the house's index): what it believes in a settled year, and how that has changed.
    House(usize),
    /// A realm's ruling house this year (the realm's index): what it sees of the realm, and what that leans it to.
    Realm(usize),
    /// A people's mind for ambitions (the people's index): what it draws a youth to, and what it has learnt.
    People(usize),
    /// One person's ambition (a character's id): what their people's mind saw of them and how it weighed it.
    Person(usize),
}

/// Which of the three kinds of mind an explanation is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MindKind {
    /// A guild's network: it learns the worth of deeds from what they earned.
    Guild,
    /// A house's network: it is inherited a little changed and never learns.
    House,
    /// A people's network: it learns which ambitions its young reach.
    Ambition,
}

/// One thing a mind sees, as a number and in words.
#[derive(Clone, Debug, PartialEq)]
pub struct Sight {
    /// Its name among the mind's inputs (`POLICY_INPUTS`, `GUILD_INPUTS` or `AMBITION_FEATURES`).
    pub name: &'static str,
    /// What the network is shown for it.
    pub value: f64,
    /// What that means, when it is worth telling: `None` for a sight that is ordinary.
    pub words: Option<String>,
    /// The figure behind the words ("62% poor"), where there is one.
    pub figure: Option<String>,
}

impl Sight {
    /// The words with the figure after them: "much poverty (62% poor)".
    pub fn told(&self) -> Option<String> {
        let w = self.words.as_ref()?;
        Some(match &self.figure { Some(f) => format!("{w} ({f})"), None => w.clone() })
    }
}

/// One thing a mind leans towards or away from.
#[derive(Clone, Debug, PartialEq)]
pub struct Leaning {
    /// What is leaned on, by its short name: one of `POLICY`, `DEEDS` or the ambitions.
    pub name: &'static str,
    /// How strongly, on the mind's own scale. A house: -1 to +1, zero for no lean. A guild: the worth it gives the
    /// deed. A people: the chance of the ambition, 0 to 1.
    pub strength: f64,
    /// The same in words: "favours starting wars", "hunting monsters", "a quiet life".
    pub words: String,
    /// What it does in the world ("a war is 22% likelier to start"), for a leaning that acts through a rule.
    pub effect: Option<String>,
    /// How it has moved ("more than it did 50 years ago"), for a mind that remembers.
    pub moved: Option<String>,
}

impl Leaning {
    /// The words, with how the leaning has moved after them in brackets.
    pub fn told(&self) -> String {
        match &self.moved { Some(m) => format!("{} ({m})", self.words), None => self.words.clone() }
    }
}

/// A mind explained. Every part is a finished sentence or a list of them, in the order a player would ask: what is
/// it, what does it see, what does it lean towards, what did it choose, why, and what has it learnt.
#[derive(Clone, Debug, PartialEq)]
pub struct Explanation {
    /// Which kind of mind this is.
    pub kind: MindKind,
    /// Whose mind it is, by a name the player knows: "House Kingsbridge", "the heroes' guild of the Elves".
    pub owner: String,
    /// The whole of it in one sentence, for a place with room for no more.
    pub summary: String,
    /// What this mind is and what it decides.
    pub what: String,
    /// What it sees, in a sentence.
    pub sees: String,
    /// What it sees, one entry for each of the network's inputs, in the network's order.
    pub sights: Vec<Sight>,
    /// What it leans towards, the strongest first.
    pub leanings: Vec<Leaning>,
    /// The leanings in a sentence.
    pub leans: String,
    /// What it chose, where a choice was made or tallied.
    pub chose: Option<String>,
    /// Why it leans as it does, the strongest reason first.
    pub why: Vec<String>,
    /// What it has learnt, or for a house how it has changed.
    pub learnt: Vec<String>,
    /// Anything else the mind decides or that the reader should know.
    pub also: Vec<String>,
}

impl Explanation {
    /// Its strongest leaning.
    pub fn top(&self) -> Option<&Leaning> { self.leanings.first() }

    /// What the plain and the strong leanings do in the world, for those that say (a house's; the slight ones do
    /// too little to be worth a sentence each, though `Leaning::effect` holds theirs).
    pub fn effects(&self) -> Vec<&str> { self.leanings.iter().filter(|l| l.strength.abs() >= LEAN_CLEAR).filter_map(|l| l.effect.as_deref()).collect() }

    /// The explanation as lines of a book (markdown bullets), without `what`: a book says what a kind of mind is
    /// once, not for every mind.
    pub fn lines(&self) -> Vec<String> {
        let mut l = vec![format!("- **Sees:** {}", self.sees), format!("- **Leans:** {}", self.leans)];
        let effects = self.effects();
        if !effects.is_empty() { l.push(format!("- **Which means:** {}.", effects.join("; "))); }
        if let Some(c) = &self.chose { l.push(format!("- **Chose:** {c}")); }
        if !self.why.is_empty() { l.push(format!("- **Why:** {}", self.why.join(" "))); }
        let label = if self.kind == MindKind::House { "How it has changed" } else { "What it has learnt" };
        if !self.learnt.is_empty() { l.push(format!("- **{label}:** {}", self.learnt.join(" "))); }
        if !self.also.is_empty() { l.push(format!("- **Besides:** {}", self.also.join(" "))); }
        l
    }
}

impl State {
    /// Ask a mind what it leans towards and why. `None` when there is no such mind to ask: a house that has never
    /// ruled or branched, a realm with no ruler, someone who is no living hero, or someone whose ambition no mind
    /// chose.
    pub fn explain(&self, of: MindOf) -> Option<Explanation> {
        match of {
            MindOf::Guild(p) => self.explain_guild(p),
            MindOf::Hero(c) => self.explain_hero(c),
            MindOf::House(h) => self.explain_house(h),
            MindOf::Realm(k) => self.explain_realm(k),
            MindOf::People(p) => self.ambition_minds.get(p).map(|m| m.explain(p)),
            MindOf::Person(c) => self.explain_person(c),
        }
    }
}

// ------------------------------------------------------------------ words shared by every kind

/// "a", "a or b", "a, b or c".
fn list_or(items: &[String]) -> String {
    match items.len() {
        0 => String::new(),
        1 => items[0].clone(),
        n => format!("{} or {}", items[..n - 1].join(", "), items[n - 1]),
    }
}

/// A share as a whole percentage: "41%".
fn pct(x: f64) -> String { format!("{:.0}%", 100.0 * x) }

/// A count with its noun: `one` for a count of one, `many` otherwise (`prose::count` forms its own plural, and has
/// none for "hero").
fn count(n: u64, one: &str, many: &str) -> String { format!("{n} {}", if n == 1 { one } else { many }) }

// ------------------------------------------------------------------ houses: the words

/// A house leaning smaller than this either way is no lean at all.
pub const LEAN_SLIGHT: f64 = 0.05;
/// From this size a leaning is a plain preference ("favours").
pub const LEAN_CLEAR: f64 = 0.2;
/// From this size it is a strong one ("strongly favours").
pub const LEAN_STRONG: f64 = 0.5;
/// A leaning must have moved this far to be told as having moved.
pub const MOVED_NOTICE: f64 = 0.08;
/// How far back a doctrine is compared with, when the mind is old enough.
pub const LOOK_BACK_YEARS: i64 = 50;
/// A sight must stand this far from the settled year's value to be told as out of the ordinary.
const SIGHT_FAR: f64 = 0.15;
/// Debt of a year's revenue or more is heavy (the mind is shown debt in `REVENUE_YEARS_FULL` years).
const DEBT_HEAVY: f64 = 1.0 / REVENUE_YEARS_FULL;
/// A sight must move a house's leaning this far to be given as a reason for it.
const REASON_NOTICE: f64 = 0.03;
/// How many reasons are given at most.
const REASONS_MOST: usize = 3;
/// A court weight smaller than this either way is not told.
const COURT_NOTICE: f64 = 0.15;
/// Doctrine movement (`HouseMind::drift_since_born`) below this is "hardly", below `DRIFT_MUCH` "a little".
const DRIFT_LITTLE: f64 = 0.05;
const DRIFT_MUCH: f64 = 0.15;

/// For each of `POLICY`: what a leaning above zero is towards, and what a leaning below zero is towards.
pub const POLICY_WORDS: [(&str, &str); POLICY_N] = [
    ("relief of the poor", "a hard hand with the poor"),
    ("lifting taxes in hard years", "holding taxes firm in hard years"),
    ("thrift", "open-handed spending"),
    ("forced loans from its merchants", "sparing its merchants forced loans"),
    ("starting wars", "keeping out of new wars"),
    ("ending its wars early", "fighting its wars to the end"),
];

/// What a house leaning of `x` on policy `p` is towards: the first of `POLICY_WORDS` above zero, the second below.
pub fn policy_side(p: usize, x: f64) -> &'static str { if x >= 0.0 { POLICY_WORDS[p].0 } else { POLICY_WORDS[p].1 } }

/// How strongly a house leans, as a verb: now ("favours") or of the past ("favoured"). `None` for no lean.
fn lean_verb(x: f64, past: bool) -> Option<&'static str> {
    let a = x.abs();
    if a >= LEAN_STRONG { Some(if past { "strongly favoured" } else { "strongly favours" }) }
    else if a >= LEAN_CLEAR { Some(if past { "favoured" } else { "favours" }) }
    else if a >= LEAN_SLIGHT { Some(if past { "leant towards" } else { "leans towards" }) }
    else { None }
}

/// A house leaning in words: "favours starting wars", "leans towards thrift", "has no lean on peace".
pub fn policy_words(p: usize, x: f64) -> String { policy_words_at(p, x, false) }

fn policy_words_at(p: usize, x: f64, past: bool) -> String {
    match lean_verb(x, past) {
        Some(v) => format!("{v} {}", policy_side(p, x)),
        None => format!("{} no lean on {}", if past { "had" } else { "has" }, POLICY[p]),
    }
}

/// A house leaning as a mark for a table: `+++`, `++`, `+` for, `-`, `--`, `---` against, and `.` for no lean.
pub fn lean_mark(x: f64) -> &'static str {
    let a = x.abs();
    let n = if a >= LEAN_STRONG { 3 } else if a >= LEAN_CLEAR { 2 } else if a >= LEAN_SLIGHT { 1 } else { 0 };
    match (n, x > 0.0) { (0, _) => ".", (1, true) => "+", (2, true) => "++", (_, true) => "+++", (1, false) => "-", (2, false) => "--", _ => "---" }
}

/// What a house leaning of `x` on policy `p` does in the world, from the constants the rules themselves read.
/// `None` for no lean.
pub fn policy_effect(p: usize, x: f64) -> Option<String> {
    if x.abs() < LEAN_SLIGHT { return None; }
    let (more, quicker, likelier) = if x > 0.0 { ("less", "quicker", "likelier") } else { ("more", "slower", "less likely") };
    let share = |per_lean: f64| pct((per_lean * x).abs());
    Some(match p {
        P_RELIEF => format!("its rulers fund relief of the poor on {more} judgement ({:.1}, where {RELIEF_BAR:.0} is usual)", RELIEF_BAR - RELIEF_BAR_SHIFT * x),
        P_TAX_RELIEF => format!("its rulers lift taxes for the poor on {more} judgement ({:.1}, where {TAX_RELIEF_BAR:.0} is usual)", TAX_RELIEF_BAR - RELIEF_BAR_SHIFT * x),
        P_THRIFT => format!("the crown keeps {} {} in reserve before it builds", share(THRIFT_RESERVE_SHARE), if x > 0.0 { "more" } else { "less" }),
        P_LOANS => format!("in a debt crisis the crown is {quicker} to seize its merchants' coin"),
        P_WAR => format!("a war with a hated neighbour is {} {likelier} to start", share(WAR_CHANCE_SHARE)),
        _ => format!("a war it is fighting is {} {likelier} to end in any year", share(PEACE_CHANCE_SHARE)),
    })
}

/// How a leaning differs between `then` and `now`. `than` completes "more than ..." ("it did 50 years ago") and
/// `when` begins a clause about the other time ("50 years ago"); `past` is whether that other time is gone (a
/// doctrine of years back) or only elsewhere (a settled year). `None` when the two are too close to tell apart.
fn policy_moved(p: usize, now: f64, then: f64, than: &str, when: &str, past: bool) -> Option<String> {
    if (now - then).abs() < MOVED_NOTICE { return None; }
    let (leans_now, leant_then) = (now.abs() >= LEAN_SLIGHT, then.abs() >= LEAN_SLIGHT);
    if !leans_now && !leant_then { return None; }
    // a lean lost, or turned to the other side: say what it was, not "more" or "less"
    if !leans_now || (leant_then && (now > 0.0) != (then > 0.0)) { return Some(format!("{when} it {}", policy_words_at(p, then, past))); }
    Some(format!("{} than {than}", if now.abs() > then.abs() { "more" } else { "less" }))
}

/// One thing a house's mind sees (`i` counts along `POLICY_INPUTS`), with words when it is far from a settled year.
fn policy_sight(i: usize, v: f64) -> Sight {
    let name = POLICY_INPUTS[i];
    let (high, low) = (v >= REFERENCE[i] + SIGHT_FAR, v <= REFERENCE[i] - SIGHT_FAR);
    let w = |s: &str| Some(s.to_string());
    let (words, figure) = match name {
        "poverty" => (if high { w("much poverty") } else if low { w("little poverty") } else { None }, Some(format!("{} poor", pct(v)))),
        "debt" if v > 0.0 => (w(if v >= 1.0 { "crushing debt" } else if v >= DEBT_HEAVY { "heavy debt" } else { "some debt" }), Some(format!("{:.1} years of revenue", v * REVENUE_YEARS_FULL))),
        "distress" if high => (w("an economy in distress"), None),
        "treasury" => (if high { w("a full treasury") } else if (0.0..0.03).contains(&v) { w("an empty treasury") } else { None }, None),
        "legitimacy" => (if high { w("a ruler of sure title") } else if low { w("a ruler of doubtful title") } else { None }, None),
        "wars" => (match (v * WARS_FULL).round() as i64 { 0 => None, 1 => w("a war"), 2 => w("two wars"), _ => w("three wars or more") }, None),
        "army share" => (if high { w("a strong army") } else if low { w("a weak army") } else { None }, None),
        "tyranny" if high => (w("a tyrant's rule"), None),
        "era" => (match (v * ERA_FULL).round() as i64 { 0 => w("an early age"), 1 => None, 2 => w("a later age"), _ => w("the last age") }, None),
        "judgement" => (if high { w("a ruler of sound judgement") } else if low { w("a ruler of poor judgement") } else { None }, None),
        "compassionate" | "greedy" | "wrathful" | "just" if v > 0.0 => (Some(format!("a {name} ruler")), None),
        _ => (None, None),
    };
    let figure = if words.is_some() { figure } else { None };
    Sight { name, value: v, words, figure }
}

/// What a house weighs at court, as nouns: for each of `COUNCIL_FEATURES`, then for each of `MATCH_FEATURES`.
const COUNCIL_WORDS: [&str; COUNCIL_N] = ["skill at the seat's work", "loyalty to the ruler", "kinship with the house", "renown", "age"];
const MATCH_WORDS: [&str; MATCH_N] = ["renown", "the standing of the other house", "liking between the two", "youth"];

/// One of a house's two lists of court weights in a sentence. `opening` begins it ("It seats its council"), and
/// `against` names what a weight below zero is held against ("a candidate").
fn court_sentence(opening: &str, against: &str, weights: &[f64], words: &[&str]) -> String {
    let mut order: Vec<usize> = (0..weights.len()).filter(|&i| weights[i].abs() >= COURT_NOTICE).collect();
    order.sort_by(|&a, &b| weights[b].abs().total_cmp(&weights[a].abs()).then(a.cmp(&b)));
    let wanted: Vec<String> = order.iter().filter(|&&i| weights[i] > 0.0).map(|&i| words[i].to_string()).collect();
    let unwanted: Vec<String> = order.iter().filter(|&&i| weights[i] < 0.0).map(|&i| words[i].to_string()).collect();
    let mut s = match wanted.len() {
        0 => format!("{opening} for nothing in particular"),
        1 => format!("{opening} for {} alone", wanted[0]),
        _ => format!("{opening} first for {}, then for {}", wanted[0], list(&wanted[1..])),
    };
    if !unwanted.is_empty() { s += &format!(", and counts {} against {against}", list(&unwanted)); }
    s + "."
}

// ------------------------------------------------------------------ houses: the explanations

const HOUSE_WHAT: &str = "A doctrine handed down the house's line. It leans the house's rulers on six questions: relief of the poor, \
lifting taxes in hard years, thrift, forced loans, starting wars and ending them. It never learns: each new reign and each cadet branch \
takes it on a little changed, and the houses that rule badly lose their thrones.";

impl HouseMind {
    /// The house's doctrine explained: what it believes in a settled year, how that has moved, where the mind came
    /// from and what it weighs at court. `name` is the house's name, `from` the name of the house it was copied
    /// from (if any), `now` the year and `turns` the doctrine's turns the chronicle has told of this house (year,
    /// what turned).
    pub fn explain(&self, name: &str, from: Option<&str>, now: i64, turns: &[(i64, String)]) -> Explanation {
        let doctrine = self.doctrine();
        let (then_year, then) = self.doctrine_before(now, LOOK_BACK_YEARS);
        let took_up = self.history.first().map(|e| e.0).unwrap_or(now);
        // an old mind is set beside itself of fifty years back, a young one beside itself as the house took it up
        let (than, when) = if then_year <= now - LOOK_BACK_YEARS {
            (format!("it did {LOOK_BACK_YEARS} years ago"), format!("{LOOK_BACK_YEARS} years ago"))
        } else {
            (format!("when the house took up this mind in year {took_up}"), format!("in year {took_up}, when the house took up this mind,"))
        };
        let mut leanings: Vec<Leaning> = (0..POLICY_N).map(|p| Leaning {
            name: POLICY[p], strength: doctrine[p], words: policy_words(p, doctrine[p]), effect: policy_effect(p, doctrine[p]),
            moved: policy_moved(p, doctrine[p], then[p], &than, &when, true),
        }).collect();
        sort_by_size(&mut leanings);
        let leans = house_leans(&leanings, "It");

        let mut learnt = vec![match from {
            Some(f) => format!("It is a changed copy of the mind of {f}, taken up in year {took_up}."),
            None => format!("It began with this house in year {took_up}."),
        }];
        let changed = if self.generation == 0 { "has never yet been changed".to_string() } else { format!("has been changed {} down its whole line", count(self.generation as u64, "time", "times")) };
        learnt.push(if self.reigns == 0 { format!("This house has not yet ruled with it; it {changed}.") } else { format!("It has seen {} here and {changed}.", count(self.reigns as u64, "reign", "reigns")) });
        let moved = self.drift_since_born();
        learnt.push(format!("Taken over all six questions, its doctrine has moved {} since the house took it up.", if moved < DRIFT_LITTLE { "hardly at all" } else if moved < DRIFT_MUCH { "a little" } else { "a good deal" }));
        if let Some((y, what)) = turns.last() {
            learnt.push(format!("It last turned in year {y}, {what}{}.", if turns.len() > 1 { format!(" ({} turns in all)", turns.len()) } else { String::new() }));
        }
        let also = vec![court_sentence("At court it seats its council", "a candidate", &self.council, &COUNCIL_WORDS),
                        court_sentence("It marries its own", "a match", &self.matches, &MATCH_WORDS)];
        let summary = match leanings.first().filter(|l| l.strength.abs() >= LEAN_SLIGHT) {
            Some(top) => format!("{} {}.", cap(name), top.told()),
            None => format!("{} has no marked lean: it leaves rule to its rulers' own judgement.", cap(name)),
        };
        Explanation {
            kind: MindKind::House, owner: name.to_string(), summary, what: HOUSE_WHAT.to_string(),
            sees: "Its doctrine is read in a settled year: some poverty, no debt, at peace, a middling ruler.".to_string(),
            sights: (0..POLICY_IN).map(|i| policy_sight(i, REFERENCE[i])).collect(),
            leanings, leans, chose: None,
            why: vec!["No lesson taught a house its doctrine: it believes what it was handed, and each handing-on changed it a little by chance.".to_string()],
            learnt, also,
        }
    }

    /// The house's leanings in one year explained: what it sees (`x`, one value for each of `POLICY_INPUTS`), what
    /// that leans it to, and which sights push it there. `house` and `realm` are their names.
    pub fn explain_year(&self, house: &str, realm: &str, x: &[f64; POLICY_IN]) -> Explanation {
        let (now, doctrine) = (self.read(x), self.doctrine());
        let sights: Vec<Sight> = (0..POLICY_IN).map(|i| policy_sight(i, x[i])).collect();
        let told: Vec<String> = sights.iter().filter_map(|s| s.told()).collect();
        let sees = if told.is_empty() { "A settled year: nothing far from the ordinary.".to_string() } else { format!("{}.", cap(&list(&told))) };
        let mut leanings: Vec<Leaning> = (0..POLICY_N).map(|p| Leaning {
            name: POLICY[p], strength: now[p], words: policy_words(p, now[p]), effect: policy_effect(p, now[p]),
            moved: policy_moved(p, now[p], doctrine[p], "in a settled year", "in a settled year", false),
        }).collect();
        sort_by_size(&mut leanings);
        let leans = house_leans(&leanings, "This year it");

        // why: put each sight back to its settled value in turn. The sight whose loss would weaken a leaning most is
        // what pushes it; the one whose loss would strengthen it most is what holds it back. Each reason is a clause
        // to follow "It is".
        let mut why = vec![];
        for l in leanings.iter().filter(|l| l.strength.abs() >= LEAN_SLIGHT).take(REASONS_MOST) {
            let p = POLICY.iter().position(|n| *n == l.name).unwrap_or(0);
            let (mut pushes, mut holds): (Option<(usize, f64)>, Option<(usize, f64)>) = (None, None);
            for i in (0..POLICY_IN).filter(|&i| sights[i].words.is_some()) {
                let mut without = *x;
                without[i] = REFERENCE[i];
                // above zero when this sight carries the leaning further the way it already goes
                let with = (now[p] - self.read(&without)[p]) * now[p].signum();
                if with >= REASON_NOTICE && pushes.is_none_or(|b| with > b.1) { pushes = Some((i, with)); }
                if -with >= REASON_NOTICE && holds.is_none_or(|b| -with > b.1) { holds = Some((i, -with)); }
            }
            let sight = |i: usize| sights[i].words.clone().unwrap_or_default();
            match (pushes, holds) {
                (Some((i, _)), Some((j, _))) => why.push(format!("pushed towards {} by {}, though held back by {}", policy_side(p, now[p]), sight(i), sight(j))),
                (Some((i, _)), None) => why.push(format!("pushed towards {} by {}", policy_side(p, now[p]), sight(i))),
                (None, Some((j, _))) => why.push(format!("held back from {} by {}", policy_side(p, now[p]), sight(j))),
                (None, None) => {}
            }
        }
        let why = if why.is_empty() { vec!["No one thing it sees this year moves it far from its doctrine.".to_string()] } else { vec![format!("It is {}.", why.join("; "))] };
        let summary = match leanings.first().filter(|l| l.strength.abs() >= LEAN_SLIGHT) {
            Some(top) => format!("This year {house} {} in {realm}.", top.words),
            None => format!("This year {house} has no marked lean in {realm}."),
        };
        Explanation {
            kind: MindKind::House, owner: format!("{house}, ruling {realm}"), summary, what: HOUSE_WHAT.to_string(), sees, sights, leanings, leans,
            chose: None, why, learnt: vec![], also: vec![],
        }
    }
}

/// Strongest first, whichever way it leans; equal leanings stay in the order of `POLICY`.
fn sort_by_size(leanings: &mut [Leaning]) { leanings.sort_by(|a, b| b.strength.abs().total_cmp(&a.strength.abs())); }

/// A house's leanings in a sentence: the strong ones, then the plain, then the slight, then those it has not.
fn house_leans(leanings: &[Leaning], subject: &str) -> String {
    let mut parts = vec![];
    for verb in ["strongly favours", "favours", "leans towards"] {
        let these: Vec<String> = leanings.iter().filter(|l| lean_verb(l.strength, false) == Some(verb)).map(|l| {
            let side = l.words.strip_prefix(verb).map(|w| w.trim_start()).unwrap_or(&l.words);
            match &l.moved { Some(m) => format!("{side} ({m})"), None => side.to_string() }
        }).collect();
        if !these.is_empty() { parts.push(format!("{verb} {}", list(&these))); }
    }
    let none: Vec<String> = leanings.iter().filter(|l| l.strength.abs() < LEAN_SLIGHT).map(|l| l.name.to_string()).collect();
    match (parts.is_empty(), none.is_empty()) {
        (true, _) => format!("{subject} has no marked lean on anything: all six questions are left to the ruler's own judgement."),
        (false, true) => format!("{subject} {}.", parts.join("; it ")),
        (false, false) => format!("{subject} {}. It has no lean on {}.", parts.join("; it "), list_or(&none)),
    }
}

impl State {
    /// A house's doctrine explained (`MindOf::House`).
    fn explain_house(&self, h: usize) -> Option<Explanation> {
        let house = self.houses.get(h)?;
        let m = house.mind.as_ref()?;
        let from = self.houses.get(m.lineage).map(|x| x.name.as_str());
        let turns: Vec<(i64, String)> = self.doctrine_turns.iter().filter(|t| t.1 == h).map(|t| (t.0, t.3.clone())).collect();
        Some(m.explain(&house.name, from, self.year, &turns))
    }

    /// A realm's ruling house this year explained (`MindOf::Realm`): read from the realm as it stands now, which
    /// may have moved since the leanings the year's statecraft used were read (`State::policy`).
    fn explain_realm(&self, k: usize) -> Option<Explanation> {
        if k >= self.realms.len() || !self.active(k) { return None; }
        let ruler = self.realms[k].ruler;
        let h = self.chars.get(ruler)?.house;
        let m = self.houses.get(h)?.mind.as_ref()?;
        let x = self.policy_inputs(k, self.mean_army());
        Some(m.explain_year(&self.houses[h].name, &self.realms[k].name, &x))
    }
}

// ------------------------------------------------------------------ guilds

/// A quiet year for a hero of middling standing, with nothing near to fight or delve: one value for each of
/// `GUILD_INPUTS`. A reason for a guild's counsel is found by putting one sight back to its value here, and a guild
/// with no living hero is read here.
pub const QUIET_YEAR: [f64; GUILD_IN] = [
    0.3,  // level: 15
    1.0,  // health: whole
    0.0,  // threat: none
    0.0,  // monster near: no
    0.0,  // at war: no
    0.0,  // ruin near: no
    0.0,  // calamity abroad: no
    0.0,  // tier: no magic
    0.05, // renown: 50
    0.25, // gold: 50
    0.4,  // age: 40
    1.0,  // potions: the realm's store is full
    0.0,  // on the council: no
    0.0,  // town under threat: no
];

/// For each of `DEEDS`: what a hero is sent to do, and the same as a thing rated ("rates hunting monsters").
pub const DEED_WORDS: [(&str, &str); DEED_N] = [
    ("rest", "resting"), ("train", "training"), ("hunt monsters", "hunting monsters"), ("delve into ruins", "delving into ruins"),
    ("fight in the realm's wars", "fighting in the realm's wars"), ("guard their town", "guarding their town"), ("study", "study"),
    ("serve the crown", "serving the crown"), ("hunt bounties", "hunting bounties"),
];

/// Turns of fortune a guild's counsel is tried against: what would have to happen, and what the guild would then
/// see differently (an input of `GUILD_INPUTS` by name, and its value).
const WHAT_IFS: [(&str, &[(&str, f64)]); 6] = [
    ("they were badly hurt", &[("health", 0.25)]),
    ("a monster that was their match came near", &[("monster near", 1.0), ("threat", 0.33)]),
    ("a monster too strong for them came near", &[("monster near", 1.0), ("threat", 1.0)]),
    ("the realm went to war", &[("at war", 1.0)]),
    ("a calamity woke", &[("calamity abroad", 1.0)]),
    ("their town came under threat", &[("town under threat", 1.0)]),
];
/// How many such turns are told at most.
const WHAT_IFS_MOST: usize = 3;

/// A sight must move a deed's worth this far to be given as a reason for choosing it.
const GUILD_REASON_NOTICE: f64 = 0.02;
/// Worths closer together than this are not told apart at all.
const WORTH_TIE: f64 = 1e-9;
/// A first choice that leads the second by less than this share of the whole range of worths is barely a choice.
const WORTH_CLOSE: f64 = 0.1;
/// `HeroGuild::surprise` below this is a guild that knows its world; above `SURPRISE_MUCH`, one that does not yet.
const SURPRISE_LITTLE: f64 = 0.3;
const SURPRISE_MUCH: f64 = 0.8;

/// The place of a guild input in `GUILD_INPUTS`, by name.
fn guild_input(name: &str) -> usize { GUILD_INPUTS.iter().position(|n| *n == name).unwrap_or(0) }

/// One thing a guild sees of a hero (`i` counts along `GUILD_INPUTS`), with words when it is out of the ordinary.
fn guild_sight(i: usize, v: f64) -> Sight {
    let name = GUILD_INPUTS[i];
    let w = |s: &str| Some(s.to_string());
    let (words, figure) = match name {
        "level" => (if v >= 0.6 { w("long experience") } else if v <= 0.1 { w("little experience") } else { None }, Some(format!("level {:.0}", v * 50.0))),
        "health" if v <= 0.5 => (w("their wounds"), Some(format!("{} of their strength left", pct(v)))),
        "threat" if v > 0.0 => (w(if v >= 0.5 { "a monster too strong for them" } else if v >= 0.2 { "a monster that is their match" } else { "a monster weaker than they are" }), None),
        "monster near" if v > 0.0 => (w("a monster near"), None),
        "at war" if v > 0.0 => (w("the realm's war"), None),
        "ruin near" if v > 0.0 => (w("a ruin within reach"), None),
        "calamity abroad" if v > 0.0 => (w("a calamity abroad"), None),
        "tier" if v >= 0.3 => (w("their magic"), Some(format!("tier {:.0}", v * 10.0))),
        "renown" if v >= 0.3 => (w("their renown"), None),
        "gold" => (if v >= 0.75 { w("a full purse") } else if v <= 0.02 { w("an empty purse") } else { None }, None),
        "age" if v >= 0.7 => (w("their age"), None),
        "potions" if v <= 0.2 => (w(if v <= 0.0 { "no potions in the realm's store" } else { "few potions in the realm's store" }), None),
        "on the council" if v > 0.0 => (w("a seat on the council"), None),
        "town under threat" if v >= 0.5 => (w("the threat to their town"), None),
        _ => (None, None),
    };
    let figure = if words.is_some() { figure } else { None };
    Sight { name, value: v, words, figure }
}

const GUILD_WHAT: &str = "A people's guild of heroes, which outlives every hero it sends out. Each year it looks at a hero's situation and \
sends them to the deed it rates highest of nine: rest, train, hunt, delve, war, guard, study, serve or bounty. It learns from what each \
hero's year brought.";

/// Why a guild rates a deed as it does: the same for every guild, as it is how they all learn.
const GUILD_WHY: &str = "It rates a deed by what that deed has brought its heroes before: renown gained counts for it, a death in a fight \
counts heavily against it, and it looks a year ahead.";

/// The deeds in order of worth, the best first; equal worths stay in the order of `DEEDS`.
fn deeds_by_worth(worth: &[f64]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..DEED_N).collect();
    order.sort_by(|&a, &b| worth[b].total_cmp(&worth[a]).then(a.cmp(&b)));
    order
}

impl HeroGuild {
    /// The name the guild goes by in an explanation.
    fn title(&self) -> String { format!("the heroes' guild of the {}", PEOPLES.get(self.people).copied().unwrap_or("unknown")) }

    /// How often the guild sends a hero to a deed picked at random, in words: "about one year in 3".
    fn at_random(&self) -> String { format!("about one year in {:.0}", 1.0 / self.explore_chance()) }

    /// The guild's mind explained over the heroes it has: `living` is what it sees of each living hero (one value
    /// for each of `GUILD_INPUTS`). It tells where it would send each of them, which deeds it rates highest across
    /// them, what it has chosen over its whole history and what it has learnt. A guild with no living hero is read
    /// in `QUIET_YEAR`.
    pub fn explain(&self, living: &[Vec<f64>]) -> Explanation {
        let guild = self.title();
        let quiet = [QUIET_YEAR.to_vec()];
        let seen: &[Vec<f64>] = if living.is_empty() { &quiet } else { living };
        let n = seen.len();
        // the mean worth of each deed over the situations in hand, and how many heroes each deed would be chosen for
        let (mut worth, mut sent) = (vec![0.0; DEED_N], [0usize; DEED_N]);
        for x in seen {
            let w = self.worths(x);
            for d in 0..DEED_N { worth[d] += w[d] / n as f64; }
            sent[deeds_by_worth(&w)[0]] += 1;
        }
        let order = deeds_by_worth(&worth);
        let (best, range) = (order[0], worth[order[0]] - worth[order[DEED_N - 1]]);
        let undecided = range < WORTH_TIE;
        let leanings: Vec<Leaning> = order.iter().map(|&d| Leaning { name: DEEDS[d], strength: worth[d], words: DEED_WORDS[d].1.to_string(), effect: None, moved: None }).collect();
        let sees = if living.is_empty() { "It has no living hero. It is read for a hero of middling standing in a quiet year, with nothing near to fight or delve.".to_string() }
                   else if n == 1 { "Its one living hero, as they stand today.".to_string() }
                   else { format!("Its {n} living heroes, each as they stand today.") };
        let mut by_sent: Vec<usize> = (0..DEED_N).filter(|&d| sent[d] > 0).collect();
        by_sent.sort_by(|&a, &b| sent[b].cmp(&sent[a]).then(a.cmp(&b)));
        let leans = if undecided {
            "It has learnt nothing yet and rates every deed alike: it picks between them at random.".to_string()
        } else {
            let today = if living.is_empty() { format!("It would send a hero to {}.", DEED_WORDS[best].0) }
                        else if n == 1 { format!("Today it would send its one hero to {}.", DEED_WORDS[by_sent[0]].0) }
                        else if by_sent.len() == 1 { format!("Today it would send {} its heroes to {}.", if n == 2 { "both".to_string() } else { format!("all {n} of") }, DEED_WORDS[by_sent[0]].0) }
                        else { format!("Today it would send {}.", list(&by_sent.iter().map(|&d| format!("{} to {}", sent[d], DEED_WORDS[d].0)).collect::<Vec<_>>())) };
            let close = worth[best] - worth[order[1]] < WORTH_CLOSE * range;
            format!("{today} {} it rates {} highest{}, then {} and {}; {} lowest.", if n > 1 { "Across them" } else { "In all" }, DEED_WORDS[best].1,
                    if close { format!(" (only just ahead of {})", DEED_WORDS[order[1]].1) } else { String::new() },
                    DEED_WORDS[order[1]].1, DEED_WORDS[order[2]].1, DEED_WORDS[order[DEED_N - 1]].1)
        };

        // what it actually chose, over its whole history
        let total: u32 = self.acts.iter().sum();
        let chose = if total == 0 { None } else {
            let mut by: Vec<usize> = (0..DEED_N).filter(|&d| self.acts[d] > 0).collect();
            by.sort_by(|&a, &b| self.acts[b].cmp(&self.acts[a]).then(a.cmp(&b)));
            let top: Vec<String> = by.iter().take(3).map(|&d| format!("{} ({})", DEED_WORDS[d].1, pct(self.acts[d] as f64 / total as f64))).collect();
            Some(format!("Of {} it has directed since the world began, most went to {}.", count(total as u64, "hero-year", "hero-years"), list(&top)))
        };

        let mut learnt = vec![if self.lessons == 0 { "It has had no lesson yet.".to_string() } else {
            format!("{} have taught it; it has had {} and lost {}.", cap(&count(self.lessons, "hero-year", "hero-years")), count(self.heroes_total as u64, "hero", "heroes"), self.deaths_total)
        }];
        if self.lessons > 0 {
            learnt.push(if self.surprise < SURPRISE_LITTLE { "A year seldom surprises it now." } else if self.surprise < SURPRISE_MUCH { "A year still surprises it fairly often." }
                        else { "It is still often badly wrong about what a year will bring." }.to_string());
        }
        learnt.push(format!("It sends a hero to a deed picked at random {}, to keep finding out what each is worth{}.", self.at_random(),
                            if self.explore_chance() <= EXPLORE_FLOOR { " (as seldom as it ever will)" } else { "" }));

        // what would change its counsel: each turn of fortune is tried on every hero in hand
        let mut also = vec![];
        if !undecided {
            let mut turns: Vec<(usize, String)> = vec![];
            for (what, differs) in WHAT_IFS {
                let mut to = [0usize; DEED_N];
                for x in seen {
                    let mut y = x.clone();
                    for (input, v) in differs { y[guild_input(input)] = *v; }
                    let (was, then) = (deeds_by_worth(&self.worths(x))[0], deeds_by_worth(&self.worths(&y))[0]);
                    if then != was { to[then] += 1; }
                }
                let changed: usize = to.iter().sum();
                let Some(most) = (0..DEED_N).filter(|&d| to[d] > 0).max_by(|&a, &b| to[a].cmp(&to[b]).then(b.cmp(&a))) else { continue };
                turns.push((changed, if n == 1 { format!("if {what}, it would send them to {} instead", DEED_WORDS[most].0) }
                                     else { format!("if {what}, it would change its counsel for {changed} of the {n}, mostly to {}", DEED_WORDS[most].0) }));
            }
            // the turn that would change most heroes' counsel first; equal ones stay in the order of `WHAT_IFS`
            turns.sort_by_key(|t| std::cmp::Reverse(t.0));
            also.push(if turns.is_empty() { "Its counsel would be the same whether they were hurt or whole, at war or at peace, with a monster near or none: it has not learnt to tell those years apart.".to_string() }
                      else { format!("{}.", cap(&turns.iter().take(WHAT_IFS_MOST).map(|t| t.1.clone()).collect::<Vec<_>>().join("; "))) });
        }
        let summary = if undecided { format!("{} has learnt nothing yet.", cap(&guild)) }
                      else if living.is_empty() { format!("{} would send a hero to {}.", cap(&guild), DEED_WORDS[best].0) }
                      else { format!("{} would send most of its heroes to {} today.", cap(&guild), DEED_WORDS[by_sent[0]].0) };
        Explanation {
            kind: MindKind::Guild, owner: guild, summary, what: GUILD_WHAT.to_string(), sees,
            sights: (0..GUILD_IN).map(|i| guild_sight(i, seen.iter().map(|x| x[i]).sum::<f64>() / n as f64)).collect(),
            leanings, leans, chose,
            why: vec![GUILD_WHY.to_string()],
            learnt, also,
        }
    }

    /// The guild's counsel for one hero explained: `name` is theirs and `x` what the guild sees of them (one value
    /// for each of `GUILD_INPUTS`). It tells the deed the guild rates highest for them and which sights make it so.
    pub fn explain_hero(&self, name: &str, x: &[f64]) -> Explanation {
        let guild = self.title();
        let worth = self.worths(x);
        let order = deeds_by_worth(&worth);
        let (best, range) = (order[0], worth[order[0]] - worth[order[DEED_N - 1]]);
        let undecided = range < WORTH_TIE;
        let leanings: Vec<Leaning> = order.iter().map(|&d| Leaning { name: DEEDS[d], strength: worth[d], words: DEED_WORDS[d].1.to_string(), effect: None, moved: None }).collect();
        let sights: Vec<Sight> = (0..GUILD_IN).map(|i| guild_sight(i, x[i])).collect();
        let told: Vec<String> = sights.iter().filter_map(|s| s.told()).collect();
        let sees = if told.is_empty() { "A quiet year for them: nothing out of the ordinary.".to_string() } else { format!("{}.", cap(&list(&told))) };
        let leans = if undecided { "It has learnt nothing yet and rates every deed alike: it picks between them at random.".to_string() } else {
            let close = worth[best] - worth[order[1]] < WORTH_CLOSE * range;
            format!("It would send them to {}{}; after that it rates {} and {}. It rates {} lowest.", DEED_WORDS[best].0,
                    if close { ", though only just" } else { "" }, DEED_WORDS[order[1]].1, DEED_WORDS[order[2]].1, DEED_WORDS[order[DEED_N - 1]].1)
        };
        // why: put each sight back to its quiet-year value and see what the chosen deed loses
        let mut why = vec![];
        if !undecided {
            let mut pushes: Vec<(f64, usize)> = vec![];
            for i in (0..GUILD_IN).filter(|&i| sights[i].words.is_some()) {
                let mut without = x.to_vec();
                without[i] = QUIET_YEAR[i];
                let push = worth[best] - self.worths(&without)[best];
                if push >= GUILD_REASON_NOTICE { pushes.push((push, i)); }
            }
            pushes.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
            let reasons: Vec<String> = pushes.iter().take(2).map(|p| sights[p.1].words.clone().unwrap_or_default()).collect();
            why.push(if reasons.is_empty() { format!("Nothing it sees of them weighs for it in particular: it would send most heroes to {} in a year like this.", DEED_WORDS[best].0) }
                     else { format!("Because of {}.", list(&reasons)) });
        }
        why.push(format!("{} it sends a hero to a deed picked at random instead, to keep learning, so a year may not go as it counsels.", cap(&self.at_random())));
        let summary = if undecided { format!("{} has learnt nothing yet, and sends {name} to a deed at random.", cap(&guild)) }
                      else { format!("{} would send {name} to {}.", cap(&guild), DEED_WORDS[best].0) };
        Explanation { kind: MindKind::Guild, owner: guild, summary, what: GUILD_WHAT.to_string(), sees, sights, leanings, leans, chose: None, why, learnt: vec![], also: vec![] }
    }
}

impl State {
    /// What a people's guild sees of each of its living heroes who has a town to work from.
    fn guild_sees(&self, p: usize) -> Vec<Vec<f64>> {
        self.chars.iter().filter(|c| c.alive && c.hero && c.people == p).filter_map(|c| {
            let home = self.hero_home_now(c.id);
            if home == NONE { None } else { Some(self.hero_inputs(c.id, home)) }
        }).collect()
    }

    /// A people's guild explained over its living heroes (`MindOf::Guild`).
    fn explain_guild(&self, p: usize) -> Option<Explanation> { Some(self.hero_guilds.get(p)?.explain(&self.guild_sees(p))) }

    /// A guild's counsel for one living hero explained (`MindOf::Hero`).
    fn explain_hero(&self, c: usize) -> Option<Explanation> {
        let ch = self.chars.get(c).filter(|ch| ch.alive && ch.hero)?;
        let home = self.hero_home_now(c);
        if home == NONE { return None; }
        let x = self.hero_inputs(c, home);
        Some(self.hero_guilds.get(ch.people)?.explain_hero(&ch.name, &x))
    }
}

// ------------------------------------------------------------------ peoples and their ambitions

/// For each of `lives::AMBITIONS`: the ambition as a thing sought.
pub const AMBITION_WORDS: [&str; AMBITION_N] = ["glory", "wealth", "knowledge", "the faith", "power", "love", "a quiet life", "vengeance"];

/// For each of `AMBITION_FEATURES`: one who has it, to follow "someone" or "being" ("born into a ruling house"), and
/// those who have it ("the highborn").
pub const FEATURE_WORDS: [(&str, &str); AMB_F] = [
    ("born in a hungry year", "those born in hungry years"), ("born in a plague year", "those born in plague years"),
    ("born into a war", "those born into war"), ("born into a ruling house", "the highborn"), ("born a hero's child", "heroes' children"),
    ("raised in a temple", "the temple-raised"), ("raised at a craftsman's bench", "craftsmen's children"),
    ("raised in a merchant's house", "merchants' children"), ("raised by the harbour", "the harbour-raised"),
    ("raised among the poorest", "the poorest"), ("of ordinary birth", "those of ordinary birth"), ("orphaned young", "orphans"),
    ("ambitious", "the ambitious"), ("greedy", "the greedy"), ("zealous", "the zealous"), ("lustful", "the lustful"),
    ("gregarious", "the gregarious"), ("content", "the content"), ("humble", "the humble"), ("brave", "the brave"),
    ("wrathful", "the wrathful"), ("diligent", "the diligent"), ("lazy", "the lazy"), ("compassionate", "the compassionate"),
    ("cynical", "the cynical"), ("gifted", "the gifted"), ("left with a parent's killer still living", "those with a parent's killer still living"),
    ("vengeful", "the vengeful"), ("forgiving", "the forgiving"),
];

/// A chance must have moved this far (one point in a hundred) to be told as having moved.
const CHANCE_MOVED: f64 = 0.01;
/// A weight of the table must have moved this far from its seeded value to be told.
const TABLE_MOVED: f64 = 0.05;
/// How many of the table's moves are told.
const TABLE_MOVES_MOST: usize = 4;
/// An ambition needs this many lives judged before its rate of being reached is told.
const JUDGED_ENOUGH: u32 = 5;
/// A fact about someone must move the chance of their ambition this far to be given as a reason for it.
const AMBITION_REASON_NOTICE: f64 = 0.02;

const AMBITION_WHAT: &str = "A people's sense of what its young can hope for. When someone comes of age it weighs their birth, upbringing and \
nature, and gives each of eight ambitions a chance: glory, wealth, knowledge, the faith, power, love, a quiet life, or vengeance on a \
parent's killer. It learns from every life that is judged.";

/// A plain youth: of ordinary birth, with no marked nature. The situation a people's leanings are read in.
fn plain_youth() -> [f64; AMB_F] {
    let mut x = [0.0; AMB_F];
    x[F_HEARTH_OR_ROAD] = 1.0;
    x
}

/// Each ambition's chance as a leaning, the likeliest first; one of no chance is left out.
fn ambition_leanings(now: &[f64; AMBITION_N], seeded: Option<&[f64; AMBITION_N]>) -> Vec<Leaning> {
    let mut order: Vec<usize> = (0..AMBITION_N).filter(|&a| now[a] > 0.0).collect();
    order.sort_by(|&a, &b| now[b].total_cmp(&now[a]).then(a.cmp(&b)));
    order.iter().map(|&a| Leaning {
        name: AMBITIONS[a].0, strength: now[a], words: format!("{} {}", AMBITION_WORDS[a], pct(now[a])), effect: None,
        moved: seeded.filter(|s| (now[a] - s[a]).abs() >= CHANCE_MOVED).map(|s| format!("{} when the world began", pct(s[a]))),
    }).collect()
}

impl AmbitionMind {
    /// A people's mind for ambitions explained: what it draws a plain youth to, what its young have chosen and
    /// reached, and how it has moved since the world began. `people` is an index into `tables::PEOPLES`.
    pub fn explain(&self, people: usize) -> Explanation {
        let name = format!("the {}", PEOPLES.get(people).copied().unwrap_or("unknown"));
        let x = plain_youth();
        let (now, seeded) = (self.chances(&x, false), self.chances_as_seeded(&x, false));
        let leanings = ambition_leanings(&now, Some(&seeded));
        let leans = format!("A plain youth of the people is drawn to: {}.", leanings.iter().map(|l| l.told()).collect::<Vec<_>>().join("; "));

        let total: u32 = self.chosen.iter().sum();
        let chose = if total == 0 { Some("None of its young has come of age yet.".to_string()) } else {
            let mut by: Vec<usize> = (0..AMBITION_N).filter(|&a| self.chosen[a] > 0).collect();
            by.sort_by(|&a, &b| self.chosen[b].cmp(&self.chosen[a]).then(a.cmp(&b)));
            let top: Vec<String> = by.iter().take(3).map(|&a| format!("{} ({})", AMBITION_WORDS[a], pct(self.chosen[a] as f64 / total as f64))).collect();
            Some(format!("Of the {total} who have come of age, most set their hearts on {}.", list(&top)))
        };

        let mut learnt = vec![];
        let judged = |a: usize| self.met[a] + self.unmet[a];
        let rate = |a: usize| self.met[a] as f64 / judged(a).max(1) as f64;
        let mut known: Vec<usize> = (0..AMBITION_N).filter(|&a| judged(a) >= JUDGED_ENOUGH).collect();
        known.sort_by(|&a, &b| rate(b).total_cmp(&rate(a)).then(a.cmp(&b)));
        if let (Some(&best), Some(&worst)) = (known.first(), known.last()) {
            let told = |a: usize| format!("{} ({} of {} lives judged)", AMBITION_WORDS[a], pct(rate(a)), judged(a));
            learnt.push(if best == worst { format!("Its young reach {}.", told(best)) } else { format!("Its young most often reach {}, and least often {}.", told(best), told(worst)) });
        } else {
            learnt.push("Too few of its lives have been judged to say which ambitions its young reach.".to_string());
        }
        let mut moves: Vec<(f64, usize, usize)> = vec![];
        for a in 0..AMBITION_N { for f in 0..AMB_F {
            let (is, was) = self.table(f, a);
            if (is - was).abs() >= TABLE_MOVED { moves.push((is - was, f, a)); }
        } }
        moves.sort_by(|p, q| q.0.abs().total_cmp(&p.0.abs()).then(p.1.cmp(&q.1)).then(p.2.cmp(&q.2)));
        if moves.is_empty() {
            let lessons: u32 = (0..AMBITION_N).map(judged).sum();
            learnt.push(if lessons == 0 { "What it believes of each kind of youth has not yet moved from where the world began.".to_string() }
                        else { "What it believes of each kind of youth has moved too little since the world began to tell.".to_string() });
        } else {
            // the largest moves, told together for each kind of youth they are about
            let largest = &moves[..moves.len().min(TABLE_MOVES_MOST)];
            let mut who: Vec<usize> = vec![];
            for m in largest { if !who.contains(&m.1) { who.push(m.1); } }
            let told: Vec<String> = who.iter().map(|&f| {
                let drawn = |more: bool| list(&largest.iter().filter(|m| m.1 == f && (m.0 > 0.0) == more).map(|m| AMBITION_WORDS[m.2].to_string()).collect::<Vec<_>>());
                let (more, less) = (drawn(true), drawn(false));
                format!("{} are drawn {}", FEATURE_WORDS[f].1, match (more.is_empty(), less.is_empty()) {
                    (false, false) => format!("more to {more} and less to {less}"), (false, true) => format!("more to {more}"), _ => format!("less to {less}"),
                })
            }).collect();
            learnt.push(format!("Since the world began it has come to hold that {}.", told.join("; ")));
        }
        learnt.push(format!("It expects about {:.0} in 10 ambitions to be reached.", 10.0 * self.baseline));
        let summary = match leanings.first() {
            Some(top) => format!("{} draw a plain youth most to {}.", cap(&name), top.told()),
            None => format!("{} draw their young to nothing yet.", cap(&name)),
        };
        Explanation {
            kind: MindKind::Ambition, owner: name, summary, what: AMBITION_WHAT.to_string(),
            sees: "Read for a plain youth: of ordinary birth, with no marked nature and no one to avenge.".to_string(),
            sights: (0..AMB_F).map(|f| feature_sight(f, x[f])).collect(),
            leanings, leans, chose,
            why: vec!["Every life judged moves it: an ambition reached becomes a little likelier for the young like the one who reached it, one missed a little less.".to_string()],
            learnt, also: vec![],
        }
    }

    /// One person's ambition explained: what the mind saw of them (`seen`, as `Character::ambition_seen` keeps it),
    /// how it weighs someone like that today, and which facts about them drew them to the ambition they `chose`
    /// (an index into `lives::AMBITIONS`). `people` is an index into `tables::PEOPLES`; `fate` is whether their
    /// life has been judged, and if so whether the ambition was reached.
    pub fn explain_choice(&self, people: usize, who: &str, seen: u32, chose: usize, fate: Option<bool>) -> Explanation {
        let folk = PEOPLES.get(people).copied().unwrap_or("unknown");
        let (x, can_avenge) = unpack_seen(seen);
        let now = self.chances(&x, can_avenge);
        let leanings = ambition_leanings(&now, None);
        let sights: Vec<Sight> = (0..AMB_F).map(|f| feature_sight(f, x[f])).collect();
        let told: Vec<String> = sights.iter().filter_map(|s| s.told()).collect();
        let sees = format!("Someone {}.", list(&told));
        let leans = format!("For someone like that it weighs {}.", list(&leanings.iter().take(3).map(|l| l.words.clone()).collect::<Vec<_>>()));

        // why: take each fact about them away in turn, and see how much less likely their ambition becomes
        let mut pulls: Vec<(f64, usize, f64)> = vec![];
        for f in (0..AMB_F).filter(|&f| x[f] != 0.0) {
            let mut without = x;
            without[f] = 0.0;
            // with no killer living there is no one to avenge, whatever their nature
            let open = can_avenge && f != F_KILLER_LIVES;
            if !open { without[F_KILLER_LIVES] = 0.0; without[F_VENGEFUL] = 0.0; without[F_FORGIVING] = 0.0; }
            let then = self.chances(&without, open)[chose];
            if now[chose] - then >= AMBITION_REASON_NOTICE { pulls.push((now[chose] - then, f, then)); }
        }
        pulls.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let goal = AMBITION_WORDS[chose];
        let mut why: Vec<String> = pulls.iter().take(2).map(|&(_, f, then)| format!("Being {} drew them to {goal}: without it, {} rather than {}.", FEATURE_WORDS[f].0, pct(then), pct(now[chose]))).collect();
        if why.is_empty() { why.push(format!("Nothing about them drew them to {goal} in particular.")); }
        let likeliest = leanings.first().is_some_and(|l| l.name == AMBITIONS[chose].0);
        if !likeliest { why.push(format!("It was not the likeliest choice for them, but the draw fell on it ({}).", pct(now[chose]))); }

        let chosen = format!("{}{}.", cap(AMBITIONS[chose].1), if likeliest { ": the likeliest choice for them" } else { "" });
        let learnt = vec![match fate {
            Some(true) => format!("They reached it, which taught the {folk} to make that choice a little likelier for the young like them."),
            Some(false) => format!("They did not reach it, which taught the {folk} to make that choice a little less likely for the young like them."),
            None => format!("Their life is not yet judged. When it is, it will teach the {folk} once: likelier if they reach it, less likely if they do not."),
        }];
        let summary = match pulls.first() {
            Some(&(_, f, _)) => format!("Drawn to {goal} by being {} ({} of those like them choose it).", FEATURE_WORDS[f].0, pct(now[chose])),
            None => format!("Drawn to {goal} by the fall of the draw ({} of those like them choose it).", pct(now[chose])),
        };
        Explanation {
            kind: MindKind::Ambition, owner: format!("the {folk}, weighing {who}"), summary, what: AMBITION_WHAT.to_string(), sees, sights, leanings, leans,
            chose: Some(chosen), why, learnt,
            also: vec!["The chances are the mind's of today: it has gone on learning since they came of age.".to_string()],
        }
    }
}

/// One thing an ambition mind sees of a youth (`f` counts along `AMBITION_FEATURES`): told only when it is true of them.
fn feature_sight(f: usize, v: f64) -> Sight {
    Sight { name: AMBITION_FEATURES[f], value: v, words: if v != 0.0 { Some(FEATURE_WORDS[f].0.to_string()) } else { None }, figure: None }
}

impl State {
    /// One person's ambition explained (`MindOf::Person`). `None` for someone with no ambition yet, or one that
    /// was given to them rather than chosen by their people's mind (nothing was seen).
    fn explain_person(&self, c: usize) -> Option<Explanation> {
        let ch = self.chars.get(c)?;
        if ch.ambition.is_empty() || ch.ambition_seen == 0 { return None; }
        let chose = AMBITIONS.iter().position(|a| a.0 == ch.ambition)?;
        let fate = if ch.ambition_met.is_some() { Some(true) } else if ch.ambition_judged { Some(false) } else { None };
        Some(self.ambition_minds.get(ch.people)?.explain_choice(ch.people, &ch.name, ch.ambition_seen, chose, fate))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mind::Mlp;
    use crate::rng::Pcg64;

    fn rng(n: u128) -> Pcg64 { Pcg64::from_state(n * 0x9E37_79B9_7F4A_7C15 + 5, 0xDA3E_39CB_94B9_5BDB) }

    /// A house whose doctrine is exactly `doctrine` whatever it sees, save that it adds `per_sight` to its leaning
    /// on `policy` for each unit of the input `sight`.
    fn house(doctrine: [f64; POLICY_N], sight: &str, policy: usize, per_sight: f64) -> HouseMind {
        let mut m = HouseMind::original(&mut rng(1), 100);
        for w in m.policy.w.iter_mut() { *w = 0.0; }
        for p in 0..POLICY_N { let at = m.policy.bias_at(1, p); m.policy.w[at] = doctrine[p]; }
        // the first hidden unit passes the one sight on, and only the one policy listens to it
        let i = POLICY_INPUTS.iter().position(|n| *n == sight).unwrap();
        let (a, b) = (m.policy.weight_at(0, 0, i), m.policy.weight_at(1, policy, 0));
        m.policy.w[a] = 1.0;
        m.policy.w[b] = per_sight;
        // a doctrine is read in a settled year, where the sight may not be zero: take that back out of the bias
        let at = m.policy.bias_at(1, policy);
        m.policy.w[at] -= per_sight * REFERENCE[i];
        m.born = m.doctrine();
        m.history = vec![(100, m.born)];
        m
    }

    #[test]
    fn a_house_explanation_names_its_top_leaning() {
        let m = house([0.1, 0.0, -0.3, 0.0, 0.7, 0.0], "wrathful", P_WAR, 0.0);
        let e = m.explain("House Vael", None, 120, &[]);
        let top = e.top().unwrap();
        assert_eq!((top.name, top.words.as_str()), ("war", "strongly favours starting wars"));
        assert_eq!(e.summary, "House Vael strongly favours starting wars.");
        assert_eq!(top.effect.as_deref(), Some("a war with a hated neighbour is 35% likelier to start"));
        // strongest first whichever way it leans, and both sides of a question have their own words
        assert_eq!(e.leanings.iter().map(|l| l.name).collect::<Vec<_>>()[..3], ["war", "thrift", "relief"]);
        assert_eq!(e.leanings[1].words, "favours open-handed spending");
        assert_eq!(e.leans, "It strongly favours starting wars; it favours open-handed spending; it leans towards relief of the poor. It has no lean on tax relief, forced loans or peace.");
        assert_eq!(e.kind, MindKind::House);
        assert!(e.learnt[0].contains("began with this house in year 100"), "{:?}", e.learnt);
        assert!(e.lines().iter().any(|l| l.starts_with("- **How it has changed:**")));
    }

    #[test]
    fn a_house_with_no_lean_says_so() {
        let e = house([0.0; POLICY_N], "wrathful", P_WAR, 0.0).explain("House Vael", None, 120, &[]);
        assert!(e.summary.contains("no marked lean"), "{}", e.summary);
        assert!(e.leans.contains("no marked lean on anything"), "{}", e.leans);
        assert!(e.effects().is_empty());
    }

    #[test]
    fn a_house_is_told_how_its_doctrine_has_moved() {
        let mut m = house([0.0, 0.0, 0.3, 0.0, 0.6, -0.3], "wrathful", P_WAR, 0.0);
        // sixty years ago it kept out of wars, leant to thrift only a little, and was as set against peace as now
        m.history = vec![(100, [0.0, 0.0, 0.1, 0.0, -0.3, -0.3]), (140, [0.0, 0.0, 0.1, 0.0, -0.3, -0.3]), (190, m.doctrine())];
        let e = m.explain("House Vael", Some("House Orrin"), 200, &[(190, "from peace to war".to_string())]);
        let moved = |name: &str| e.leanings.iter().find(|l| l.name == name).unwrap().moved.clone();
        assert_eq!(moved("war").as_deref(), Some("50 years ago it favoured keeping out of new wars"));
        assert_eq!(moved("thrift").as_deref(), Some("more than it did 50 years ago"));
        assert_eq!(moved("peace"), None);
        assert!(e.leans.contains("thrift (more than it did 50 years ago)"), "{}", e.leans);
        assert!(e.learnt[0].contains("a changed copy of the mind of House Orrin"), "{:?}", e.learnt);
        assert!(e.learnt.iter().any(|l| l.contains("last turned in year 190, from peace to war")), "{:?}", e.learnt);
        // a mind younger than the look-back is set beside itself as the house took it up
        m.history = vec![(180, [0.0, 0.0, 0.1, 0.0, 0.6, -0.3])];
        let young = m.explain("House Vael", None, 200, &[]);
        assert_eq!(young.leanings.iter().find(|l| l.name == "thrift").unwrap().moved.as_deref(), Some("more than when the house took up this mind in year 180"));
    }

    #[test]
    fn a_realms_year_names_what_pushes_its_house() {
        // no lean on war by doctrine; a wrathful ruler adds 0.5 to it
        let m = house([0.0, 0.0, 0.3, 0.0, 0.0, 0.0], "wrathful", P_WAR, 0.5);
        assert_eq!(m.doctrine()[P_WAR], 0.0);
        let mut x = REFERENCE;
        x[POLICY_INPUTS.iter().position(|n| *n == "wrathful").unwrap()] = 1.0;
        x[POLICY_INPUTS.iter().position(|n| *n == "poverty").unwrap()] = 0.62;
        let e = m.explain_year("House Vael", "the Kingdom of Aldmere", &x);
        assert_eq!(e.top().unwrap().name, "war");
        assert_eq!(e.summary, "This year House Vael strongly favours starting wars in the Kingdom of Aldmere.");
        assert_eq!(e.sees, "Much poverty (62% poor) and a wrathful ruler.");
        assert_eq!(e.why, vec!["It is pushed towards starting wars by a wrathful ruler.".to_string()]);
        assert_eq!(e.top().unwrap().moved.as_deref(), Some("more than in a settled year"));
        // in a settled year it sees nothing to tell and nothing pushes it
        let quiet = m.explain_year("House Vael", "the Kingdom of Aldmere", &REFERENCE);
        assert_eq!(quiet.sees, "A settled year: nothing far from the ordinary.");
        assert_eq!(quiet.top().unwrap().name, "thrift");
        assert_eq!(quiet.why, vec!["No one thing it sees this year moves it far from its doctrine.".to_string()]);
        // a house that favours war by doctrine, and whose wrathful rulers favour it less: the sight holds it back
        let m = house([0.0, 0.0, 0.0, 0.0, 0.6, 0.0], "wrathful", P_WAR, -0.3);
        let mut x = REFERENCE;
        x[POLICY_INPUTS.iter().position(|n| *n == "wrathful").unwrap()] = 1.0;
        let held = m.explain_year("House Vael", "the Kingdom of Aldmere", &x);
        assert_eq!(held.top().unwrap().words, "favours starting wars");
        assert_eq!(held.top().unwrap().moved.as_deref(), Some("less than in a settled year"));
        assert_eq!(held.why, vec!["It is held back from starting wars by a wrathful ruler.".to_string()]);
    }

    #[test]
    fn leanings_have_words_and_marks_for_every_size() {
        assert_eq!([0.9, 0.3, 0.1, 0.0, -0.1, -0.3, -0.9].map(lean_mark), ["+++", "++", "+", ".", "-", "--", "---"]);
        assert_eq!(policy_words(P_THRIFT, 0.1), "leans towards thrift");
        assert_eq!(policy_words(P_THRIFT, -0.6), "strongly favours open-handed spending");
        assert_eq!(policy_words(P_PEACE, 0.01), "has no lean on peace");
        assert_eq!(policy_effect(P_RELIEF, 0.5).as_deref(), Some("its rulers fund relief of the poor on less judgement (9.0, where 12 is usual)"));
        assert_eq!(policy_effect(P_THRIFT, -0.4).as_deref(), Some("the crown keeps 20% less in reserve before it builds"));
        assert_eq!(policy_effect(P_WAR, 0.01), None);
        assert_eq!((list(&[]), list(&["a".to_string()]), list(&["a".to_string(), "b".to_string(), "c".to_string()])), (String::new(), "a".to_string(), "a, b and c".to_string()));
    }

    /// A guild that rates resting 1.5 and hunting 1.0 everywhere, and hunting 2.0 more with a monster near.
    fn guild() -> HeroGuild {
        let mut g = HeroGuild::new(1, &mut rng(2));
        for w in g.net.w.iter_mut() { *w = 0.0; }
        let (rest, hunt) = (DEEDS.iter().position(|d| *d == "rest").unwrap(), DEEDS.iter().position(|d| *d == "hunt").unwrap());
        let (a, b, c, d) = (g.net.bias_at(1, rest), g.net.bias_at(1, hunt), g.net.weight_at(0, 0, guild_input("monster near")), g.net.weight_at(1, hunt, 0));
        g.net.w[a] = 1.5; g.net.w[b] = 1.0; g.net.w[c] = 1.0; g.net.w[d] = 2.0;
        g.acts[rest] = 30; g.acts[hunt] = 10;
        g.lessons = 40; g.heroes_total = 3; g.deaths_total = 1; g.decisions = 40;
        g
    }

    #[test]
    fn a_guild_explanation_names_the_deed_it_rates_highest() {
        let g = guild();
        let e = g.explain(&[]);
        assert_eq!((e.top().unwrap().name, e.top().unwrap().words.as_str(), e.leanings[1].name), ("rest", "resting", "hunt"));
        assert_eq!(e.summary, "The heroes' guild of the Elves would send a hero to rest.");
        assert!(e.leans.starts_with("It would send a hero to rest. In all it rates resting highest, then hunting monsters"), "{}", e.leans);
        assert_eq!(e.chose.as_deref(), Some("Of 40 hero-years it has directed since the world began, most went to resting (75%) and hunting monsters (25%)."));
        assert_eq!(e.also, vec!["If a monster that was their match came near, it would send them to hunt monsters instead; if a monster too strong for them came near, it would send them to hunt monsters instead.".to_string()]);
        assert!(e.learnt[0].starts_with("40 hero-years have taught it; it has had 3 heroes and lost 1."), "{:?}", e.learnt);
        assert!(e.learnt.iter().any(|l| l.contains("picked at random about one year in 3")), "{:?}", e.learnt);
        // read over its living heroes: one in a quiet year, two with a monster near
        let mut near = QUIET_YEAR.to_vec();
        near[guild_input("monster near")] = 1.0;
        let living = g.explain(&[QUIET_YEAR.to_vec(), near.clone(), near.clone()]);
        assert_eq!(living.top().unwrap().name, "hunt");
        assert!(living.leans.starts_with("Today it would send 2 to hunt monsters and 1 to rest. Across them it rates hunting monsters highest"), "{}", living.leans);
        assert_eq!(living.summary, "The heroes' guild of the Elves would send most of its heroes to hunt monsters today.");
        assert_eq!(living.sees, "Its 3 living heroes, each as they stand today.");
    }

    #[test]
    fn a_heros_counsel_names_the_deed_and_the_reason() {
        let g = guild();
        let mut x = QUIET_YEAR.to_vec();
        x[guild_input("monster near")] = 1.0;
        x[guild_input("health")] = 0.4;
        let e = g.explain_hero("Aldric", &x);
        assert_eq!(e.top().unwrap().name, "hunt");
        assert_eq!(e.summary, "The heroes' guild of the Elves would send Aldric to hunt monsters.");
        assert_eq!(e.sees, "Their wounds (40% of their strength left) and a monster near.");
        assert_eq!(e.why[0], "Because of a monster near.");
        assert!(e.leans.starts_with("It would send them to hunt monsters; after that it rates resting"), "{}", e.leans);
        // with nothing out of the ordinary it says so, and gives no reason it does not have
        let quiet = g.explain_hero("Aldric", &QUIET_YEAR);
        assert_eq!((quiet.top().unwrap().name, quiet.sees.as_str()), ("rest", "A quiet year for them: nothing out of the ordinary."));
        assert!(quiet.why[0].starts_with("Nothing it sees of them weighs for it in particular"), "{:?}", quiet.why);
    }

    #[test]
    fn a_guild_that_has_learnt_nothing_says_so() {
        let g = HeroGuild::new(0, &mut rng(3));
        let e = g.explain(&[]);
        assert_eq!(e.summary, "The heroes' guild of the Humans has learnt nothing yet.");
        assert!(e.leans.contains("rates every deed alike"), "{}", e.leans);
        assert_eq!((e.chose, e.learnt[0].as_str()), (None, "It has had no lesson yet."));
        assert!(e.also.is_empty());
    }

    #[test]
    fn a_peoples_explanation_names_what_it_draws_its_young_to_and_what_it_learnt() {
        let mut m = AmbitionMind::new(&mut rng(4));
        let e = m.explain(2);
        assert_eq!((e.owner.as_str(), e.top().unwrap().name, e.top().unwrap().words.as_str()), ("the Dwarves", "home", "a quiet life 33%"));
        assert_eq!(e.summary, "The Dwarves draw a plain youth most to a quiet life 33%.");
        assert!(e.leanings.iter().all(|l| l.moved.is_none() && l.name != "vengeance"));
        assert_eq!(e.chose.as_deref(), Some("None of its young has come of age yet."));
        assert!(e.learnt.iter().any(|l| l.contains("has not yet moved from where the world began")), "{:?}", e.learnt);
        // forty plain youths reach glory: the people comes to draw the plain to glory more than it did
        let plain = plain_youth();
        let glory = AMBITIONS.iter().position(|a| a.0 == "glory").unwrap();
        for _ in 0..40 { m.chosen[glory] += 1; m.learn(&plain, false, glory, true); }
        let e = m.explain(2);
        let g = e.leanings.iter().find(|l| l.name == "glory").unwrap();
        assert!(g.strength > 1.0 / 12.0 && g.moved.as_deref() == Some("8% when the world began"), "{g:?}");
        assert_eq!(e.chose.as_deref(), Some("Of the 40 who have come of age, most set their hearts on glory (100%)."));
        assert!(e.learnt.iter().any(|l| l == "Its young reach glory (100% of 40 lives judged)."), "{:?}", e.learnt);
        assert!(e.learnt.iter().any(|l| l.contains("those of ordinary birth are drawn more to glory")), "{:?}", e.learnt);
    }

    #[test]
    fn a_persons_ambition_is_explained_by_what_was_seen_of_them() {
        let m = AmbitionMind::new(&mut rng(5));
        let feature = |n: &str| AMBITION_FEATURES.iter().position(|f| *f == n).unwrap();
        let power = AMBITIONS.iter().position(|a| a.0 == "power").unwrap();
        let seen = (1 << feature("highborn")) | (1 << feature("ambitious"));
        let e = m.explain_choice(0, "Aldric", seen, power, None);
        // power 1 + 4 + 3 of 17 in all; without the high birth 4 of 12, without the ambition 5 of 12
        assert_eq!((e.top().unwrap().name, e.top().unwrap().words.as_str()), ("power", "power 47%"));
        assert_eq!(e.sees, "Someone born into a ruling house and ambitious.");
        assert_eq!(e.leans, "For someone like that it weighs power 47%, glory 24% and wealth 6%.");
        assert_eq!(e.why, vec!["Being born into a ruling house drew them to power: without it, 33% rather than 47%.".to_string(),
                               "Being ambitious drew them to power: without it, 42% rather than 47%.".to_string()]);
        assert_eq!(e.summary, "Drawn to power by being born into a ruling house (47% of those like them choose it).");
        assert_eq!(e.chose.as_deref(), Some("Power, a seat among those who rule: the likeliest choice for them."));
        assert!(e.learnt[0].starts_with("Their life is not yet judged."), "{:?}", e.learnt);
        // the same youth who chose love against the odds, and reached it
        let love = AMBITIONS.iter().position(|a| a.0 == "love").unwrap();
        let e = m.explain_choice(0, "Aldric", seen, love, Some(true));
        assert!(e.why.iter().any(|w| w == "It was not the likeliest choice for them, but the draw fell on it (6%)."), "{:?}", e.why);
        assert!(e.learnt[0].starts_with("They reached it, which taught the Humans to make that choice a little likelier"), "{:?}", e.learnt);
        // vengeance needs a living killer: take the killer away and it cannot be chosen at all
        let seen = (1 << F_HEARTH_OR_ROAD) | (1 << F_KILLER_LIVES) | (1 << F_VENGEFUL) | (1 << 31);
        let e = m.explain_choice(0, "Aldric", seen, VENGEANCE, Some(false));
        assert_eq!(e.top().unwrap().name, "vengeance");
        assert!(e.why[0].starts_with("Being left with a parent's killer still living drew them to vengeance: without it, 0% rather than"), "{:?}", e.why);
    }

    /// Nothing an explanation says may be in the wrong spelling or use a dash the house style forbids.
    #[test]
    fn explanations_keep_the_house_style() {
        let (g, m, h) = (guild(), AmbitionMind::new(&mut rng(6)), house([0.1, -0.2, 0.3, -0.6, 0.7, 0.0], "debt", P_LOANS, 0.5));
        let mut all = vec![g.explain(&[]), g.explain_hero("Aldric", &QUIET_YEAR), m.explain(0), m.explain_choice(0, "Aldric", 1 << F_HEARTH_OR_ROAD, 6, None),
                           h.explain("House Vael", None, 300, &[]), h.explain_year("House Vael", "Aldmere", &REFERENCE)];
        let text: String = all.drain(..).flat_map(|e| { let mut l = e.lines(); l.push(e.summary); l.push(e.what); l }).collect::<Vec<_>>().join("\n");
        for bad in ["\u{2014}", "\u{2013}", "favor", "learned", "behavior", "NaN", "inf", "-0%", "  "] { assert!(!text.contains(bad), "an explanation holds {bad:?}:\n{text}"); }
        // a network's shape is not part of the house style, but nothing told is a bare list of weights
        assert!(!text.contains('[') && !text.contains("0.0,"), "{text}");
        let _ = Mlp::zeros(&[1, 1]);
    }
}
