//! The news desk: what the world tells you while its years run, and when they stop.
//!
//! The engine marks each chronicle entry major or minor and opens many with a bold lead ("**A dark age.**"). The
//! leads are exact strings, written in one place each, so they are what an entry is weighed by. Entries that matter
//! are kept as letters for the session; a watched run stops when one of the kinds ticked in `Watch` arrives; and
//! a run that ends leaves a digest of what changed. None of it touches the world: a watched run is recorded as the
//! same years a button would have run.

use std::collections::VecDeque;

use serde_json::{json, Value};
use world::people::NONE;
use world::state::State;

use crate::session::Event;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Weight { Log, Note, Headline, Stop }

/// An entry worth keeping: it stays on the desk for the session.
#[derive(Clone, Debug)]
pub struct Letter { pub year: i64, pub weight: Weight, pub kind: &'static str, pub text: String }

/// (lead, kind, weight).
const LEADS: [(&str, &str, Weight); 30] = [
    ("An empire", "politics", Weight::Stop),
    ("A dark age", "culture", Weight::Stop),
    ("A new era", "culture", Weight::Stop),
    ("The Concord is dead", "magic", Weight::Stop),
    ("The Concord returns", "magic", Weight::Stop),
    ("A cold age begins", "nature", Weight::Stop),
    ("An extinction", "nature", Weight::Stop),
    ("A new realm", "politics", Weight::Headline),
    ("A new dynasty", "politics", Weight::Headline),
    ("The realm frays", "politics", Weight::Headline),
    ("Succession war", "war", Weight::Headline),
    ("A claimant war", "war", Weight::Headline),
    ("An independence war", "war", Weight::Headline),
    ("A liberty war", "war", Weight::Headline),
    ("A reform war", "war", Weight::Headline),
    ("A new faith", "faith", Weight::Headline),
    ("Two crowns, one head", "politics", Weight::Headline),
    ("The crowns are divided", "politics", Weight::Headline),
    ("Famine", "economy", Weight::Headline),
    ("The land is cursed", "magic", Weight::Headline),
    ("A legendary forging", "heroes", Weight::Headline),
    ("The rising wins", "people", Weight::Headline),
    ("A masterwork", "culture", Weight::Note),
    ("A monument", "culture", Weight::Note),
    ("War", "war", Weight::Note),
    ("Peace", "war", Weight::Note),
    ("A bargain with a dragon", "monsters", Weight::Note),
    ("A heist", "crime", Weight::Note),
    ("A colony", "sea", Weight::Note),
    ("A royal court", "politics", Weight::Note),
];

/// The markets' bold lead names the good and the town ("**Salt doubles in price in Vess.**"), so it is known by these
/// words within it: a price doubles (`core/src/criers.rs`). It weighs as a war does, and is filed under "trade".
pub const PRICE_LEAD: &str = " in price in ";

/// What can stop a watched run: (the key kept in meta.json, how the checklist names it, the leads it covers, on
/// unless the player says otherwise). A lead written with a space before it is matched by its end, and one with a
/// space before and after by the words anywhere in it.
pub const STOPS: [(&str, &str, &[&str], bool); 8] = [
    ("followed", "someone I follow dies or takes a throne", &[], true),
    ("empire", "an empire is proclaimed", &["An empire"], true),
    ("dark-age", "a dark age falls", &["A dark age"], true),
    ("era", "a new era begins", &["A new era"], true),
    ("concord", "the Concord dies or returns", &["The Concord is dead", "The Concord returns"], true),
    ("nature", "a cold age begins or a kind dies out", &["A cold age begins", "An extinction"], true),
    ("realm-falls", "a realm falls", &[" is no more"], false),
    ("trade", "a price doubles in a town", &[PRICE_LEAD], false),
];

/// The bold lead an entry opens with, without its full stop.
pub fn lead(text: &str) -> Option<&str> { text.strip_prefix("**")?.split_once("**").map(|x| x.0.trim_end_matches('.')) }

/// How much an entry matters, and its kind (the lead's own, where it has one).
pub fn weigh(e: &Event) -> (Weight, &'static str) {
    if let Some(l) = lead(&e.text) {
        if let Some(&(_, kind, w)) = LEADS.iter().find(|x| x.0 == l) { return (w, kind); }
        if l.ends_with(" is no more") { return (Weight::Headline, "politics"); }
        if l.contains(PRICE_LEAD) { return (Weight::Note, "trade"); }
    }
    (if e.major { Weight::Note } else { Weight::Log }, e.cat)
}

/// What stops time: the keys of `STOPS` that are ticked.
#[derive(Clone, Debug, PartialEq)]
pub struct Watch { pub on: Vec<&'static str> }

impl Default for Watch {
    fn default() -> Watch { Watch { on: STOPS.iter().filter(|s| s.3).map(|s| s.0).collect() } }
}

impl Watch {
    /// From the keys saved with a world; keys this build does not know are dropped.
    pub fn from_keys(keys: &[String]) -> Watch { Watch { on: STOPS.iter().filter(|s| keys.iter().any(|k| k == s.0)).map(|s| s.0).collect() } }
    pub fn followed(&self) -> bool { self.on.contains(&"followed") }
    /// True when an entry with this lead stops a watched run.
    pub fn stops_for(&self, lead: &str) -> bool {
        STOPS.iter().any(|s| self.on.contains(&s.0) && s.2.iter().any(|l| match (l.starts_with(' '), l.ends_with(' ')) {
            (true, true) => lead.contains(l), (true, false) => lead.ends_with(l), _ => lead == *l,
        }))
    }
}

/// People alive in towns, and realms standing.
pub fn vitals(st: &State) -> (f64, usize) {
    (st.towns.iter().filter(|t| t.alive).map(|t| t.pop).sum(), st.realms.iter().filter(|k| !k.extinct).count())
}

fn commas(x: f64) -> String {
    let s = (x.round().abs() as i64).to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() { if i > 0 && (s.len() - i).is_multiple_of(3) { out.push(','); } out.push(ch); }
    out
}

/// What changed in a run of years.
#[derive(Clone, Debug)]
pub struct Digest {
    pub from: i64,
    pub to: i64,
    /// Rebuilt from the record when the world was reopened: it tells the last run, not one just watched.
    pub again: bool,
    pub seconds: f64,
    /// Why the run stopped, when it stopped for something.
    pub why: Option<String>,
    people: (Option<f64>, f64),
    realms: (Option<usize>, usize),
    born: usize,
    fell: usize,
    wars: (usize, usize, usize),
    /// How many entries of the run were kept as letters.
    letters: usize,
}

impl Digest {
    /// `run` is the chronicle of the years from `from` to `to`; `before` the people and realms at its start, when
    /// that is known (it is not when the world has been reopened).
    #[allow(clippy::too_many_arguments)]
    pub fn of(run: &[Event], from: i64, to: i64, before: Option<(f64, usize)>, st: &State, seconds: f64, why: Option<String>, again: bool) -> Digest {
        let count = |want: &dyn Fn(&str) -> bool| run.iter().filter(|e| lead(&e.text).is_some_and(want)).count();
        let (people, realms) = vitals(st);
        Digest { from, to, again, seconds, why, people: (before.map(|b| b.0), people), realms: (before.map(|b| b.1), realms),
                 born: count(&|l| l == "A new realm"), fell: count(&|l| l.ends_with(" is no more")),
                 wars: (count(&|l| l == "War" || l.ends_with(" war")), count(&|l| l == "Peace"), st.wars.len()),
                 letters: run.iter().filter(|e| weigh(e).0 >= Weight::Headline).count() }
    }

    /// The card: a heading, why it stopped, and the figures.
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![if self.again { format!("Last time: years {} to {}.", self.from, self.to) }
                           else { format!("Years {} to {} ({:.1} s). The books and the map are written.", self.from, self.to, self.seconds) }];
        if let Some(w) = &self.why { out.push(w.clone()); }
        let realms = match self.realms.0 { Some(b) => format!("{} realms born, {} fell ({b} -> {}).", self.born, self.fell, self.realms.1),
                                           None => format!("{} realms born, {} fell ({} stand).", self.born, self.fell, self.realms.1) };
        let people = match self.people.0 { Some(b) => format!("People {} -> {}.", commas(b), commas(self.people.1)), None => format!("People {}.", commas(self.people.1)) };
        out.push(format!("{realms}  {people}  {} wars begun, {} ended in a peace, {} now.  {} letters.", self.wars.0, self.wars.1, self.wars.2, self.letters));
        out
    }
}

// ---------------------------------------------------------------- following a house

/// A house followed. A life ends in fifty years or so; a house lasts five hundred. While a house is followed its head
/// is tracked, and when the head dies, leaves it or is passed over for a kinsman who takes a throne, the tracking goes
/// on to the next head with a letter. It is kept beside the record in `meta.json` (`houses`), not in the world: the
/// world only ever sees the `track` acts the hand-overs write into the record, so a reopened world is the same world.
#[derive(Clone, Debug, PartialEq)]
pub struct Follow {
    pub house: usize,
    /// The year it was first followed.
    pub since: i64,
    /// Who heads it now; NONE once no one of it is left living.
    pub head: usize,
    /// The house began the head's tracking, so unfollowing the house ends it. False for someone followed by hand.
    pub brought: bool,
    /// Every head followed, oldest first: who (NONE for the end of the line), the year, and the letter that said so.
    pub heads: Vec<(usize, i64, String)>,
}

fn id_json(c: usize) -> Value { if c == NONE { Value::Null } else { json!(c) } }
fn id_of(v: &Value) -> usize { v.as_u64().map(|n| n as usize).unwrap_or(NONE) }

impl Follow {
    pub fn to_json(&self) -> Value {
        json!({"house": self.house, "since": self.since, "head": id_json(self.head), "brought": self.brought,
               "heads": self.heads.iter().map(|h| json!([id_json(h.0), h.1, h.2])).collect::<Vec<Value>>()})
    }
    /// From `meta.json`; an entry this build cannot read is dropped, never guessed at.
    pub fn from_json(v: &Value) -> Option<Follow> {
        let house = v["house"].as_u64()? as usize;
        let heads = v["heads"].as_array().map(|a| a.iter().filter_map(|h| Some((id_of(&h[0]), h[1].as_i64()?, h[2].as_str()?.to_string()))).collect()).unwrap_or_default();
        Some(Follow { house, since: v["since"].as_i64().unwrap_or(0), head: id_of(&v["head"]), brought: v["brought"].as_bool().unwrap_or(false), heads })
    }
}

/// The houses a world's `meta.json` says are followed.
pub fn follows_of(meta: &Value) -> Vec<Follow> { meta["houses"].as_array().map(|a| a.iter().filter_map(Follow::from_json).collect()).unwrap_or_default() }

/// Write the houses followed into `meta.json`.
pub fn set_follows(meta: &mut Value, follows: &[Follow]) { meta["houses"] = Value::Array(follows.iter().map(Follow::to_json).collect()); }

/// Who heads house `h`, given who did (`was`, NONE when no one has yet): a living member on a throne (the current
/// head first, then the longest reigning, then the lowest id); else the head while they live and are of it; else
/// their heir (`State::heir_of`) when the heir is of the house; else its eldest living member. NONE when no one of
/// it is left living. Read from the world only: it draws nothing and changes nothing.
pub fn head_of(st: &State, h: usize, was: usize) -> usize {
    let of_house = |c: usize| c != NONE && st.chars.get(c).is_some_and(|ch| ch.alive && ch.house == h);
    let crowned: Vec<usize> = st.realms.iter().filter(|k| !k.extinct && of_house(k.ruler)).map(|k| k.ruler).collect();
    if crowned.contains(&was) { return was; }
    if let Some(&c) = crowned.iter().min_by_key(|&&c| (st.chars[c].ruled.map(|r| r.1).unwrap_or(i64::MAX), c)) { return c; }
    if of_house(was) { return was; }
    if was != NONE && st.chars.get(was).is_some() {
        let heir = st.heir_of(was);
        if of_house(heir) { return heir; }
    }
    st.living.iter().copied().filter(|&c| of_house(c)).min_by_key(|&c| (st.chars[c].born, c)).unwrap_or(NONE)
}

/// A house's name, or what stands for it once the world has forgotten it.
pub fn house_name(st: &State, h: usize) -> String { st.houses.get(h).map(|x| x.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| "a forgotten house".into()) }

fn who(st: &State, c: usize) -> String { crate::sheet::full_name(st, c) }

/// How `now` stands to `was`: "the son of Aldo I", "the widow of Aldo I", or "a kinsman" when it is further off.
fn kin(st: &State, was: usize, now: usize) -> String {
    let (Some(a), Some(b)) = (st.chars.get(was), st.chars.get(now)) else { return "of the house".into() };
    let of = who(st, was);
    let she = b.female;
    if a.children.contains(&now) { return format!("the {} of {of}", if she { "daughter" } else { "son" }); }
    if a.spouse == now || b.spouse == was { return format!("the {} of {of}", match (a.alive, she) { (false, true) => "widow", (false, false) => "widower", (true, true) => "wife", (true, false) => "husband" }); }
    if b.children.contains(&was) { return format!("the {} of {of}", if she { "mother" } else { "father" }); }
    let shared = |x: usize| x != NONE && (x == b.father || x == b.mother);
    if shared(a.father) || shared(a.mother) { return format!("the {} of {of}", if she { "sister" } else { "brother" }); }
    if she { "a kinswoman".into() } else { "a kinsman".into() }
}

/// The throne `c` sits on, if any.
fn throne(st: &State, c: usize) -> Option<String> { st.realms.iter().find(|k| !k.extinct && k.ruler == c).map(|k| k.name.clone()) }

/// The letter that begins following a house.
pub fn followed_letter(st: &State, h: usize, head: usize) -> String {
    let rules = throne(st, head).map(|k| format!(" and rules {k}")).unwrap_or_default();
    format!("You follow {}. {}, aged {}, heads it{rules}.", house_name(st, h), who(st, head), st.chars[head].age(st.year))
}

/// The letter of a succession: the head was `was` and is now `now` (NONE: no one of the house is left living).
pub fn succession(st: &State, h: usize, was: usize, now: usize) -> String {
    // what became of the head before: nothing to say when they live on in the house and a kinsman took a throne
    let before = st.chars.get(was).map(|c| {
        if !c.alive { format!("{} {}, aged {}.", who(st, was), c.cause.as_deref().unwrap_or("died"), c.age(c.died.unwrap_or(st.year))) }
        else if c.house != h { format!("{} has left the house.", who(st, was)) }
        else { String::new() }
    }).unwrap_or_default();
    let next = if now == NONE { "No one of the house is left living: the line you followed has ended.".to_string() } else {
        let (name, age) = (who(st, now), st.chars[now].age(st.year));
        let rel = if was == NONE { "of the house".to_string() } else { kin(st, was, now) };
        match throne(st, now) {
            Some(k) if before.is_empty() && st.chars.get(was).is_some() =>
                format!("{name}, {rel}, aged {age}, sits on the throne of {k} and heads the house now; you follow them. {} lives on, aged {}.", who(st, was), st.chars[was].age(st.year)),
            Some(k) => format!("{name}, {rel}, aged {age}, rules {k} and heads the house now; you follow them."),
            None => format!("{name}, {rel}, aged {age}, heads the house now; you follow them."),
        }
    };
    let parts = [format!("{}:", house_name(st, h)), before, next];
    capital(&parts.iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<String>>().join(" "))
}

/// A sentence that begins with a name such as "the Zuggash Blood" begins with a capital.
pub fn capital(text: &str) -> String {
    let mut c = text.chars();
    match c.next() { Some(f) => f.to_uppercase().chain(c).collect(), None => String::new() }
}

/// How many letters the desk keeps.
pub const KEPT: usize = 200;

/// The desk of one world in play. The years thread writes it once a year; the screens read it without the world.
#[derive(Default)]
pub struct Desk {
    /// The vital signs, as of the last year run.
    pub pulse: String,
    /// The newest entry that matters.
    pub headline: Option<Letter>,
    /// Newest first.
    pub letters: VecDeque<Letter>,
    pub watch: Watch,
    pub stopped_for: Option<String>,
    pub digest: Option<Digest>,
    /// The digest is of a run that has just ended and no screen has shown it yet.
    pub fresh: bool,
}

impl Desk {
    fn file(&mut self, l: Letter) {
        if self.headline.as_ref().is_none_or(|h| h.year < l.year || h.weight <= l.weight) { self.headline = Some(l.clone()); }
        self.letters.push_front(l);
        self.letters.truncate(KEPT);
    }

    /// The year just run: its entries weighed and the heavy ones filed, the people followed looked in on. Returns
    /// why time should stop, if it should: in a watched run for anything ticked, in a counted run only for the
    /// people followed. `followed` loses those who died.
    pub fn post(&mut self, st: &State, new: &[Event], followed: &mut Vec<usize>, watching: bool) -> Option<String> {
        self.pulse = crate::ui::status_line(st);
        let mut why = None;
        for e in new {
            let (weight, kind) = weigh(e);
            let stops = lead(&e.text).is_some_and(|l| self.watch.stops_for(l));
            if weight < Weight::Headline && !stops { continue; }
            let text = e.text.replace("**", "");
            if stops && watching && why.is_none() { why = Some(format!("Stopped in year {}: {text}", e.year)); }
            self.file(Letter { year: e.year, weight: if stops { Weight::Stop } else { weight }, kind, text });
        }
        let mut gone = vec![];
        for &c in followed.iter() {
            let Some(ch) = st.chars.get(c) else { continue };
            let name = crate::sheet::full_name(st, c);
            let text = if !ch.alive { gone.push(c); format!("{name}, whom you follow, is dead ({}), aged {}.", ch.cause.as_deref().unwrap_or("died"), ch.age(ch.died.unwrap_or(st.year))) }
                       else if ch.ruled.is_some_and(|r| r.1 == st.year && r.2.is_none()) { format!("{name}, whom you follow, takes the throne of {}.", st.realms.get(ch.realm).map(|r| r.name.as_str()).unwrap_or("a realm")) }
                       else { continue };
            if self.watch.followed() && why.is_none() { why = Some(format!("Stopped in year {}: {text}", st.year)); }
            self.file(Letter { year: st.year, weight: Weight::Stop, kind: "lives", text });
        }
        followed.retain(|c| !gone.contains(c));
        why
    }

    /// Letters of the houses followed changing heads: each is filed as a Stop letter of the lives, and the answer
    /// is why time should stop, when "someone I follow" is ticked.
    pub fn handed(&mut self, year: i64, texts: &[String]) -> Option<String> {
        let mut why = None;
        for t in texts {
            if self.watch.followed() && why.is_none() { why = Some(format!("Stopped in year {year}: {t}")); }
            self.file(Letter { year, weight: Weight::Stop, kind: "lives", text: t.clone() });
        }
        why
    }

    /// A reopened world: the desk is filled from its replayed chronicle, and the digest tells its last run.
    pub fn refill(&mut self, st: &State, events: &[Event], last_run: Option<(i64, i64)>) {
        self.pulse = crate::ui::status_line(st);
        let mut kept: Vec<Letter> = events.iter().rev().filter_map(|e| {
            let (weight, kind) = weigh(e);
            (weight >= Weight::Headline).then(|| Letter { year: e.year, weight, kind, text: e.text.replace("**", "") })
        }).take(KEPT).collect();
        kept.reverse();
        for l in kept { self.file(l); }
        if let Some((from, to)) = last_run.filter(|r| r.1 > r.0) {
            let run: Vec<Event> = events.iter().filter(|e| e.year > from && e.year <= to).cloned().collect();
            self.digest = Some(Digest::of(&run, from, to, None, st, 0.0, None, true));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(year: i64, text: &str, major: bool) -> Event { Event { year, cat: "misc", major, text: text.to_string() } }

    #[test]
    fn every_faction_war_is_a_headline() {
        // the lead as the faction wars write it (core/src/titles.rs): the kind with its article, then "war"
        for kind in ["independence", "liberty", "claimant"] {
            let text = format!("**{} war.** The dukes demand their due.", world::prose::cap(&world::prose::a(kind)));
            assert_eq!(weigh(&ev(1, &text, true)), (Weight::Headline, "war"), "{text}");
        }
        assert_eq!(weigh(&ev(1, "**A reform war.** The great of Vess rise.", true)), (Weight::Headline, "war"));
    }

    #[test]
    fn an_entry_is_weighed_by_its_lead() {
        assert_eq!(lead("**A dark age.** The schools close."), Some("A dark age"));
        assert_eq!(lead("A dark age. The schools close."), None);
        assert_eq!(weigh(&ev(1, "**A dark age.** The schools close.", true)), (Weight::Stop, "culture"));
        assert_eq!(weigh(&ev(1, "**A new realm.** The Chiefdom of Muggul breaks away.", true)), (Weight::Headline, "politics"));
        assert_eq!(weigh(&ev(1, "**The Chiefdom of Ugrskar is no more.** Its last town has fallen.", true)), (Weight::Headline, "politics"));
        assert_eq!(weigh(&ev(1, "**War.** The Azak Clans march.", true)), (Weight::Note, "war"));
        assert_eq!(weigh(&ev(1, "Yazga takes up the trade of Rukob.", false)), (Weight::Log, "misc"));
        // every lead in the table is one a full stop can follow, and none is listed twice
        for (i, l) in LEADS.iter().enumerate() { assert!(!l.0.ends_with('.') && LEADS.iter().skip(i + 1).all(|o| o.0 != l.0), "{}", l.0); }
        for s in STOPS { for l in s.2 { assert!(l.starts_with(' ') || LEADS.iter().any(|x| x.0 == *l), "{l} stops time but is in no table"); } }
    }

    /// A year's entries reach the desk: the heavy ones are letters, the newest is the headline, and only a watched run
    /// stops for them.
    #[test]
    fn the_desk_files_what_matters_and_stops_a_watched_run() {
        let st = { let (s, i) = world::engine::seed_state(6); State::new_world(60, 30, s, i) };
        let year = [ev(7, "Yazga takes up the trade of Rukob.", false), ev(7, "**War.** The Azak Clans march.", true),
                    ev(7, "**A new realm.** The Chiefdom of Muggul breaks away.", true), ev(7, "**A dark age.** The schools close.", true)];
        let mut desk = Desk::default();
        assert_eq!(desk.post(&st, &year, &mut vec![], false), None, "a counted run stopped for the news");
        assert_eq!(desk.letters.iter().map(|l| (l.weight, l.kind)).collect::<Vec<_>>(), vec![(Weight::Stop, "culture"), (Weight::Headline, "politics")]);
        assert_eq!(desk.headline.as_ref().map(|h| h.text.as_str()), Some("A dark age. The schools close."));
        assert!(!desk.pulse.is_empty());
        let why = desk.post(&st, &year, &mut vec![], true).expect("a watched run did not stop for a dark age");
        assert_eq!(why, "Stopped in year 7: A dark age. The schools close.");
        desk.watch = Watch::from_keys(&["realm-falls".to_string()]);
        assert_eq!(desk.post(&st, &year, &mut vec![], true), None);
        let fall = [ev(9, "**The Chiefdom of Ugrskar is no more.** Its last town has fallen.", true)];
        assert!(desk.post(&st, &fall, &mut vec![], true).is_some_and(|w| w.starts_with("Stopped in year 9: The Chiefdom of Ugrskar is no more.")));
        // a price that doubles is a note filed under trade, and stops a run only for a player who ticked it
        let dear = [ev(9, "**Salt doubles in price in Vess.** The road from Karth has been shut two years by the war with the Kingdom of Normar.", true)];
        assert_eq!(weigh(&dear[0]), (Weight::Note, "trade"));
        assert_eq!(desk.post(&st, &dear, &mut vec![], true), None);
        desk.watch = Watch::from_keys(&["trade".to_string()]);
        assert!(desk.post(&st, &dear, &mut vec![], true).is_some_and(|w| w.starts_with("Stopped in year 9: Salt doubles in price in Vess.")));
        assert_eq!(weigh(&ev(9, "**Horses double in price in Vess.** The ports of the Kingdom of Normar are blockaded.", true)), (Weight::Note, "trade"));
        for _ in 0..KEPT { desk.post(&st, &year, &mut vec![], false); }
        assert_eq!(desk.letters.len(), KEPT);
        let d = Digest::of(&year, 0, 7, Some((100.0, 3)), &st, 1.0, None, false);
        assert!(d.lines()[0].starts_with("Years 0 to 7") && d.lines()[1].contains("1 realms born, 0 fell"), "{:?}", d.lines());
    }

    /// A followed house is kept in meta.json as it was, the end of a line included; what cannot be read is dropped.
    #[test]
    fn a_followed_house_is_kept_with_the_world_as_it_was() {
        let f = Follow { house: 4, since: 30, head: NONE, brought: true,
                         heads: vec![(7, 30, "You follow the Kragskar Blood.".into()), (NONE, 43, "The line has ended.".into())] };
        let mut meta = json!({"ops": []});
        set_follows(&mut meta, std::slice::from_ref(&f));
        assert!(meta["houses"][0]["head"].is_null() && meta["houses"][0]["heads"][1][0].is_null());
        assert_eq!(follows_of(&meta), vec![f]);
        meta["houses"] = json!([{"since": 3}, {"house": 2}]);
        assert_eq!(follows_of(&meta).iter().map(|f| f.house).collect::<Vec<_>>(), vec![2]);
        assert!(follows_of(&json!({})).is_empty());
        assert_eq!(capital("the Kragskar Blood: ..."), "The Kragskar Blood: ...");
    }

    #[test]
    fn what_stops_time_is_what_is_ticked() {
        let w = Watch::default();
        assert!(w.followed() && w.stops_for("An empire") && w.stops_for("The Concord returns"));
        assert!(!w.stops_for("The Chiefdom of Ugrskar is no more") && !w.stops_for("War") && !w.stops_for("Salt doubles in price in Vess"));
        let w = Watch::from_keys(&["realm-falls".to_string(), "no-such-key".to_string()]);
        assert_eq!(w.on, vec!["realm-falls"]);
        assert!(w.stops_for("The Chiefdom of Ugrskar is no more") && !w.stops_for("An empire") && !w.followed());
    }
}
