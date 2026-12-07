//! Hands: people of the world played from outside it, by someone at the keyboard or by an agent program.
//!
//! A played person lives by the same rules as everyone else. What changes is who makes a handful of their choices:
//!
//! | Choice | Who makes it otherwise | Where the rules read the hand |
//! |---|---|---|
//! | a hero's deed for the year (`heroes::DEEDS`) | their people's guild (`heroes::guild_act`) | `heroes_act` |
//! | a ruler's leaning on the six questions of rule (`minds::POLICY`) | their house's doctrine | `minds_year` |
//! | taking up the hero's calling | chance, pushed by their ambition | `order_act("road")` |
//! | the ambition their life turns on | their people's mind, at coming of age | `order_act("ambition")` |
//! | a ruler's war on a neighbour, and peace | the ruler's urges and the realm's relations | `order_act("war" / "peace")` |
//!
//! The leanings and the deed are standing orders: they hold, year after year, until changed. A war, a peace, the
//! road and an ambition are done at once, between years, under the same checks the rules make (a cause for war, a
//! truce, a foe who will treat). A refused order changes nothing and says why.
//!
//! **Replay.** Orders are acts on the world, so the game writes each one into the world's record (`["order", act,
//! args]`) and a replay gives them again at the same place: a played world grows the same every time it is opened.
//! A world nobody plays has no hands, and its years run exactly as before. A guild still draws its usual dice for a
//! played hero before the hand overrides it, so playing a hero moves no other draw of the year.
//!
//! **What a player sees.** `hand_view` is what the person knows of their own state, their realm and their choices
//! this year, as JSON: the game sends it to agents each turn and draws the orders screen from it.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use crate::heroes::DEEDS;
use crate::minds::{POLICY, POLICY_N};
use crate::people::NONE;
use crate::state::State;
use crate::tables::*;

/// The orders a played person stands under, and who plays them.
#[derive(Clone, Debug, PartialEq)]
pub struct Hand {
    /// Who plays them, as the books tell it: the name of the seat at the game's table.
    pub seat: String,
    /// The year the hand was taken.
    pub since: i64,
    /// The deed a hero is sent to each year (a place in `DEEDS`), or `None` to leave it to their guild.
    pub deed: Option<u8>,
    /// A ruler's own leaning on each question of rule (`POLICY`), in [-1, 1], in place of their house's doctrine;
    /// `None` keeps the doctrine's.
    pub policy: [Option<f64>; POLICY_N],
    /// The year an ambition was last chosen by hand: a life turns on a new one at most once in `AMBITION_YEARS`.
    pub ambition_set: i64,
    /// What came of the latest orders, newest last (at most `HAND_LOG` of them).
    pub log: Vec<(i64, String)>,
    /// How they answer when the powerful come to kill them (a place in `fates::ANSWERS`), or `None` for their nature.
    pub stance: Option<u8>,
    /// Whether they plot against their ruler. A played person plots only when their hand says so (`dynasty::plots`).
    pub plot: bool,
}

/// The seats of a realm's council, in the order `Realm::council` holds them.
pub const COUNCIL_SEATS: [&str; 6] = ["marshal", "steward", "spymaster", "court mage", "loremaster", "admiral"];

/// How many years must pass before a played person can set their heart on another ambition.
pub const AMBITION_YEARS: i64 = 10;
/// How many outcomes of orders a hand keeps.
pub const HAND_LOG: usize = 60;
/// The longest line a played person may write in their own journal.
pub const JOURNAL_CHARS: usize = 300;

/// The acts `order_act` takes, each with the arguments it needs.
pub const ORDERS: [(&str, &str); 11] = [
    ("take", "c, seat: begin playing person c, under the seat's name"),
    ("release", "c: stop playing them; their own nature and their people's minds choose again"),
    ("deed", "c, deed: the deed a hero goes to each year (one of DEEDS), or null to leave it to their guild"),
    ("policy", "c, question, lean: a ruler's leaning on one question of rule, -1 to 1, or null for the house's doctrine"),
    ("road", "c: take up the hero's calling"),
    ("ambition", "c, ambition: set their heart on another ambition (once in ten years)"),
    ("war", "c, on: as ruler, declare war on realm `on` (needs a cause, contact and no truce)"),
    ("peace", "c, with: as ruler, offer peace to realm `with` (it is taken or refused on how the war stands)"),
    ("journal", "c, text: a line in their own journal"),
    ("stance", "c, stance: how they answer when the powerful come to kill them: submit, flee or fight (null for their nature)"),
    ("plot", "c, on: whether they plot against their ruler (a played person never plots unless they choose to)"),
];

impl Hand {
    pub fn new(seat: &str, year: i64) -> Hand {
        Hand { seat: seat.chars().take(60).collect(), since: year, deed: None, policy: [None; POLICY_N], ambition_set: i64::MIN, log: vec![], stance: None, plot: false }
    }
}

fn get<T: serde::de::DeserializeOwned>(a: &Map<String, Value>, k: &str) -> Result<T, String> {
    let v = a.get(k).ok_or_else(|| format!("missing argument {k}"))?;
    serde_json::from_value(v.clone()).map_err(|e| format!("argument {k}: {e}"))
}

impl State {
    /// The realm person `c` rules now, if any (an extinct realm's last ruler rules nothing).
    pub fn realm_ruled_by(&self, c: usize) -> Option<usize> {
        if !self.chars.has(c) || !self.chars[c].alive || !self.chars[c].ruled.is_some_and(|r| r.2.is_none()) { return None; }
        let k = self.chars[c].realm;
        if k < self.realms.len() && self.realms[k].ruler == c && !self.realms[k].extinct { return Some(k); }
        (0..self.realms.len()).find(|&k| self.realms[k].ruler == c && !self.realms[k].extinct)
    }

    /// The deed a played hero is sent to this year, if their hand names one.
    pub(crate) fn hand_deed(&self, h: usize) -> Option<usize> {
        self.hands.get(&h).and_then(|hd| hd.deed).map(|d| d as usize).filter(|&d| d < DEEDS.len())
    }

    /// After the houses' minds have set each realm's policy for the year: a played ruler's own leanings stand in
    /// for their house's on the questions they have answered.
    pub(crate) fn hands_on_policy(&mut self) {
        let ruling: Vec<(usize, [Option<f64>; POLICY_N])> = self.hands.iter()
            .filter_map(|(&c, hd)| self.realm_ruled_by(c).map(|k| (k, hd.policy))).collect();
        for (k, pol) in ruling {
            if k >= self.policy.len() { continue; }
            for (p, v) in pol.iter().enumerate() { if let Some(v) = v { self.policy[k][p] = v.clamp(-1.0, 1.0); } }
        }
    }

    pub(crate) fn hand_note(&mut self, c: usize, text: String) -> String {
        let y = self.year;
        if let Some(hd) = self.hands.get_mut(&c) {
            hd.log.push((y, text.clone()));
            if hd.log.len() > HAND_LOG { hd.log.remove(0); }
        }
        text
    }

    /// The person an order is for: in range, kept, alive, and played.
    fn played(&self, a: &Map<String, Value>) -> Result<usize, String> {
        let c: usize = get(a, "c")?;
        if c >= self.chars.len() || !self.chars.has(c) { return Err(format!("there is no person {c}")); }
        if !self.chars[c].alive { return Err(format!("{} is dead", self.chars[c].name)); }
        if !self.hands.contains_key(&c) { return Err(format!("{} is not played by anyone", self.chars[c].name)); }
        Ok(c)
    }

    /// An order from whoever plays a person. Returns what came of it, in words; a refusal changes nothing.
    pub fn order_act(&mut self, act: &str, a: &Map<String, Value>) -> Result<String, String> {
        let y = self.year;
        match act {
            "take" => {
                let c: usize = get(a, "c")?;
                let seat: String = get(a, "seat")?;
                if c >= self.chars.len() || !self.chars.has(c) { return Err(format!("there is no person {c}")); }
                if !self.chars[c].alive { return Err(format!("{} is dead", self.chars[c].name)); }
                let seat = seat.trim().to_string();
                if seat.is_empty() { return Err("a seat needs a name".into()); }
                if let Some(hd) = self.hands.get_mut(&c) { hd.seat = seat.chars().take(60).collect(); } else { self.hands.insert(c, Hand::new(&seat, y)); }
                if !self.chars[c].tracked { self.begin_life_log(c); }
                self.life(c, "lives", format!("From now on, {seat} makes their choices."));
                let t = format!("{seat} plays {} from year {y}.", self.who(c));
                Ok(self.hand_note(c, t))
            }
            "release" => {
                let c: usize = get(a, "c")?;
                let Some(hd) = self.hands.remove(&c) else { return Err("nobody plays them".into()) };
                let name = if self.chars.has(c) { self.who(c) } else { format!("person {c}") };
                if self.chars.has(c) && self.chars[c].alive { self.life(c, "lives", format!("{} no longer makes their choices.", hd.seat)); }
                Ok(format!("{} no longer plays {name}.", hd.seat))
            }
            "deed" => {
                let c = self.played(a)?;
                let deed: Option<String> = match a.get("deed") { Some(Value::Null) | None => None, Some(_) => Some(get(a, "deed")?) };
                let d = match deed.as_deref() {
                    None | Some("guild") => None,
                    Some(name) => Some(DEEDS.iter().position(|x| *x == name).ok_or_else(|| format!("unknown deed {name}; the deeds are {}", DEEDS.join(", ")))? as u8),
                };
                if d.is_some() && !self.chars[c].hero { return Err(format!("{} is not a hero: take up the road first", self.chars[c].name)); }
                self.hands.get_mut(&c).unwrap().deed = d;
                let t = match d { Some(d) => format!("{} goes to {} each year until told otherwise.", self.chars[c].name, deed_words(DEEDS[d as usize])), None => format!("{} goes where their guild sends them.", self.chars[c].name) };
                Ok(self.hand_note(c, t))
            }
            "policy" => {
                let c = self.played(a)?;
                let q: String = get(a, "question")?;
                let p = POLICY.iter().position(|x| *x == q).ok_or_else(|| format!("unknown question {q}; the questions are {}", POLICY.join(", ")))?;
                let lean: Option<f64> = match a.get("lean") { Some(Value::Null) | None => None, Some(_) => Some(get(a, "lean")?) };
                if lean.is_some_and(|v| !v.is_finite()) { return Err("a leaning is a number from -1 to 1".into()); }
                let lean = lean.map(|v| v.clamp(-1.0, 1.0));
                self.hands.get_mut(&c).unwrap().policy[p] = lean;
                let rules = if self.realm_ruled_by(c).is_some() { "" } else { " (it holds once they rule)" };
                let t = match lean { Some(v) => format!("{} leans {} on {q}{rules}.", self.chars[c].name, lean_words(v)), None => format!("{} follows their house's doctrine on {q}{rules}.", self.chars[c].name) };
                Ok(self.hand_note(c, t))
            }
            "road" => {
                let c = self.played(a)?;
                let ch = &self.chars[c];
                if ch.hero { return Err(format!("{} is a hero already", ch.name)); }
                if !ch.adult(y) { return Err(format!("{} is too young for the road", ch.name)); }
                if self.realm_ruled_by(c).is_some() { return Err(format!("{} rules a realm and cannot leave it for the road", ch.name)); }
                self.start_hero(c, Some("takes up the hero's calling of their own will".into()));
                let t = format!("{} takes up the hero's calling.", self.chars[c].name);
                Ok(self.hand_note(c, t))
            }
            "ambition" => {
                let c = self.played(a)?;
                let want: String = get(a, "ambition")?;
                let (amb, phrase) = *crate::lives::AMBITIONS.iter().find(|x| x.0 == want)
                    .ok_or_else(|| format!("unknown ambition {want}; the ambitions are {}", crate::lives::AMBITIONS.iter().map(|x| x.0).collect::<Vec<_>>().join(", ")))?;
                let ch = &self.chars[c];
                if !ch.adult(y) { return Err(format!("{} has not come of age", ch.name)); }
                if ch.ambition == amb && ch.ambition_met.is_none() { return Err(format!("{} already wants {phrase}", ch.name)); }
                let last = self.hands[&c].ambition_set;
                if last != i64::MIN && y - last < AMBITION_YEARS { return Err(format!("{} set their heart on something new in year {last}; not again before year {}", ch.name, last + AMBITION_YEARS)); }
                if amb == "vengeance" && (ch.orphaned_by == NONE || !self.chars.has(ch.orphaned_by) || !self.chars[ch.orphaned_by].alive) {
                    return Err(format!("{} has no living killer of a parent to avenge", ch.name));
                }
                // a hand-chosen ambition teaches the people's mind nothing: it is the player's choice, not the people's
                let ch = &mut self.chars[c];
                ch.ambition = amb; ch.ambition_met = None; ch.ambition_judged = true;
                if amb == "vengeance" {
                    let k = ch.orphaned_by;
                    if !ch.vendettas.iter().any(|v| v.0 == k) { ch.vendettas.push((k, y, "their parent".into())); }
                }
                self.hands.get_mut(&c).unwrap().ambition_set = y;
                self.life(c, "lives", format!("Sets their heart on {phrase}."));
                let t = format!("{} sets their heart on {phrase}.", self.chars[c].name);
                Ok(self.hand_note(c, t))
            }
            "war" => {
                let c = self.played(a)?;
                let o: usize = get(a, "on")?;
                let k = self.realm_ruled_by(c).ok_or_else(|| format!("{} rules no realm", self.chars[c].name))?;
                let (cb, goal) = self.war_check(k, o)?;
                // a war of vengeance carries its debt, as a ruler's own does (`war::cb_against`)
                if let Some(goal) = goal { self.avenge_goal = goal; }
                // a tributary that turns on its overlord fights to be free of it, as one does of its own accord
                let freedom = self.realms[k].overlord == o;
                if freedom { self.realms[k].overlord = NONE; }
                self.start_war(k, o, cb, freedom);
                let t = format!("{} declares war on {}.", self.who(c), self.realms[o].name);
                Ok(self.hand_note(c, t))
            }
            "peace" => {
                let c = self.played(a)?;
                let o: usize = get(a, "with")?;
                let k = self.realm_ruled_by(c).ok_or_else(|| format!("{} rules no realm", self.chars[c].name))?;
                if o >= self.realms.len() || o == k { return Err(format!("there is no other realm {o}")); }
                if !self.war[k][o] { return Err(format!("{} is not at war with {}", self.realms[k].name, self.realms[o].name)); }
                self.peace_check(k, o)?;
                match self.wars.iter().position(|w| (w.attacker == k && w.defender == o) || (w.attacker == o && w.defender == k)) {
                    Some(i) => self.end_war(i, "white"),
                    None => {
                        // a feud that was never declared: it simply stops, as the borders' own peace makes it stop
                        self.war[k][o] = false; self.war[o][k] = false;
                        self.relation[k][o] = -15.0; self.relation[o][k] = -15.0;
                        self.truce[k][o] = y + 15; self.truce[o][k] = y + 15;
                        let text = format!("{} and {} make peace.", self.realms[k].name, self.realms[o].name);
                        self.say("war", text, false);
                    }
                }
                let t = format!("{} makes peace with {}.", self.who(c), self.realms[o].name);
                Ok(self.hand_note(c, t))
            }
            "journal" => {
                let c = self.played(a)?;
                let text: String = get(a, "text")?;
                let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(JOURNAL_CHARS).collect();
                if text.is_empty() { return Err("an empty line".into()); }
                self.life(c, "thoughts", text);
                Ok(String::new())
            }
            "stance" => {
                let c = self.played(a)?;
                let s: Option<String> = match a.get("stance") { Some(Value::Null) | None => None, Some(_) => Some(get(a, "stance")?) };
                let v = match s.as_deref() {
                    None => None,
                    Some(x) => Some(crate::fates::ANSWERS.iter().position(|w| *w == x).ok_or_else(|| format!("unknown stance {x}; it is submit, flee or fight"))? as u8),
                };
                self.hands.get_mut(&c).unwrap().stance = v;
                let t = match v { Some(i) => format!("If the powerful come for {}, they will {}.", self.chars[c].name, crate::fates::ANSWERS[i as usize]), None => format!("If the powerful come for {}, they will answer as their nature bids.", self.chars[c].name) };
                Ok(self.hand_note(c, t))
            }
            "plot" => {
                let c = self.played(a)?;
                let on: bool = get(a, "on")?;
                self.hands.get_mut(&c).unwrap().plot = on;
                let t = if on { format!("{} plots against their ruler.", self.chars[c].name) } else { format!("{} plots against no one.", self.chars[c].name) };
                Ok(self.hand_note(c, t))
            }
            _ => Err(format!("there is no order {act}; the orders are {}", ORDERS.iter().map(|o| o.0).collect::<Vec<_>>().join(", "))),
        }
    }

    /// Whether realm `k` can go to war on realm `o` now, and its cause: the same checks a ruler's own urge makes.
    #[allow(clippy::type_complexity)]
    fn war_check(&self, k: usize, o: usize) -> Result<((String, Option<crate::people::DKey>, bool, usize), Option<(usize, usize, usize)>), String> {
        let y = self.year;
        if o >= self.realms.len() || o == k { return Err(format!("there is no other realm {o}")); }
        let (rk, ro) = (&self.realms[k], &self.realms[o]);
        if ro.extinct || !self.active(o) { return Err(format!("{} is no more", ro.name)); }
        if self.war[k][o] { return Err(format!("{} is at war with {} already", rk.name, ro.name)); }
        if rk.allies.contains(&o) { return Err(format!("{} is an ally", ro.name)); }
        if ro.overlord == k { return Err(format!("{} pays tribute to {} already", ro.name, rk.name)); }
        if rk.overlord != NONE && rk.overlord != o { return Err(format!("{} pays tribute to {}, and makes no wars of its own", rk.name, self.realms[rk.overlord].name)); }
        if y < self.truce[k][o] { return Err(format!("a truce with {} holds until year {}", ro.name, self.truce[k][o])); }
        let r = rk.ruler;
        if r == NONE || !self.chars[r].adult(y) { return Err(format!("{} has no grown ruler to declare a war", rk.name)); }
        if !self.contact(k, o) { return Err(format!("{} cannot reach {}: no shared land, and no fleets that know the way", rk.name, ro.name)); }
        if rk.overlord == o { return Ok((("independence".into(), None, false, NONE), None)); }
        let v = self.vengeance_seen(r);
        if let Some(found) = self.cb_with(k, o, v) { return Ok(found); }
        // bad blood is cause enough for a border war, as it is when two realms come to blows on their own
        if self.relation[k][o] < -20.0 { if let Some(dk) = self.nearest_duchy(k, o) { return Ok((("border war".into(), Some(dk), false, NONE), None)); } }
        Err(format!("{} has no cause for war on {} (no claim, no holy war, nothing it lacks, no grudge)", rk.name, ro.name))
    }

    /// Whether realm `o` takes an offer of peace from realm `k`: a foe winning the war and not weary of it refuses.
    fn peace_check(&self, k: usize, o: usize) -> Result<(), String> {
        let ro = &self.realms[o];
        let weary = self.weariness[o][k];
        let doctrine = self.policy.get(o).map(|p| p[crate::minds::P_PEACE]).unwrap_or(0.0);
        let theirs = match self.wars.iter().find(|w| (w.attacker == k && w.defender == o) || (w.attacker == o && w.defender == k)) {
            Some(w) => if w.attacker == o { w.score } else { -w.score },
            // an undeclared feud: it is how hard each side presses that counts
            None => 40.0 * (ro.army_power - self.realms[k].army_power) / (ro.army_power + self.realms[k].army_power).max(1.0),
        };
        if theirs <= 10.0 || weary >= 0.5 || doctrine >= 0.4 { return Ok(()); }
        Err(format!("{} refuses: it is winning (war score {theirs:.0} for it), is not weary of the war, and its rulers' doctrine does not lean to peace", ro.name))
    }

    /// What a played person knows of themself, their realm and their choices this year, for whoever plays them.
    pub fn hand_view(&self, c: usize) -> Value {
        if c >= self.chars.len() || !self.chars.has(c) { return json!({"id": c, "alive": false, "known": false}); }
        let y = self.year;
        let ch = &self.chars[c];
        let hand = self.hands.get(&c);
        let name = |c: usize| if c != NONE && self.chars.has(c) { self.chars[c].name.clone() } else { String::new() };
        let mut v = json!({
            "id": c, "name": self.who(c), "alive": ch.alive, "year": y, "age": ch.age(y), "people": PEOPLES[ch.people.min(3)],
            "sex": if ch.female { "woman" } else { "man" }, "level": ch.level,
            "classes": ch.classes.iter().map(|(k, l)| format!("{} {l}", CLASSES[*k].name)).collect::<Vec<_>>(),
            "gold": round1(ch.gold), "renown": round1(ch.renown), "health": round1(ch.health), "hp": round1(ch.hp),
            "stress": round1(ch.stress), "happiness": round1(ch.happy),
            "personality": ch.personality.iter().map(|&p| PERSONALITY[p]).collect::<Vec<_>>(),
            "inborn": ch.genetic.iter().map(|&g| GENETIC[g]).collect::<Vec<_>>(),
            "origin": ch.origin, "ambition": {"now": ch.ambition, "met": ch.ambition_met},
            "home": if ch.home != NONE && ch.home < self.towns.len() { self.towns[ch.home].name.clone() } else { String::new() },
            "spouse": name(ch.spouse), "children": ch.children.iter().filter(|&&k| self.chars.has(k) && self.chars[k].alive).count(),
            "hero": ch.hero, "magic_tier": self.tier(ch),
        });
        if !ch.alive { v["died"] = json!(ch.died); v["cause"] = json!(ch.cause); return v; }
        let k = ch.realm;
        if k < self.realms.len() {
            let r = &self.realms[k];
            v["realm"] = json!({"id": k, "name": r.name, "rank": r.rank, "people": PEOPLES[r.people.min(3)], "ruler": name(r.ruler), "towns": self.alive_towns_of(k).len()});
        }
        if ch.hero {
            let home = self.hero_home_now(c);
            let advice: Vec<Value> = if home != NONE {
                let worth = self.hero_guilds[ch.people].worths(&self.hero_inputs(c, home));
                let mut w: Vec<(usize, f64)> = worth.into_iter().enumerate().collect();
                w.sort_by(|a, b| b.1.total_cmp(&a.1));
                w.into_iter().map(|(d, x)| json!([DEEDS[d], round2(x)])).collect()
            } else { vec![] };
            v["hero_view"] = json!({"deed_ordered": hand.and_then(|h| h.deed).map(|d| DEEDS[d as usize]), "guild_advice": advice,
                                    "last_deed": ch.last_deed, "deeds": DEEDS.iter().map(|d| json!([d, deed_words(d)])).collect::<Vec<_>>()});
        }
        if let Some(k) = self.realm_ruled_by(c) { v["ruler_view"] = self.ruler_view(c, k); }
        let can_ambition = ch.adult(y) && hand.is_none_or(|h| h.ambition_set == i64::MIN || y - h.ambition_set >= AMBITION_YEARS);
        v["options"] = json!({
            "deed": if ch.hero { json!(DEEDS) } else { Value::Null },
            "road": !ch.hero && ch.adult(y) && self.realm_ruled_by(c).is_none(),
            "ambition": if can_ambition { json!(crate::lives::AMBITIONS.iter().map(|a| json!([a.0, a.1])).collect::<Vec<_>>()) } else { Value::Null },
            "policy": json!(POLICY), "journal": true, "stance": json!(crate::fates::ANSWERS), "plot": true,
        });
        if let Some(h) = hand {
            v["orders"] = json!({"seat": h.seat, "since": h.since, "deed": h.deed.map(|d| DEEDS[d as usize]),
                                 "stance": h.stance.map(|s| crate::fates::ANSWERS[s as usize]), "plotting": h.plot,
                                 "policy": POLICY.iter().zip(h.policy.iter()).map(|(q, l)| (q.to_string(), json!(l))).collect::<Map<String, Value>>(),
                                 "latest": h.log.iter().rev().take(8).map(|(y, t)| json!([y, t])).collect::<Vec<_>>()});
        }
        v["journal"] = json!(ch.journal.iter().rev().take(12).map(|(y, cat, t)| json!([y, cat, t])).collect::<Vec<_>>());
        // the seats they hold at a court now, and every office they have held (a played person is appointed like anyone)
        let now: Vec<String> = (0..self.realms.len()).filter(|&k| self.active(k)).flat_map(|k| {
            self.realms[k].council.iter().enumerate().filter(|(_, &s)| s == c).map(move |(i, _)| (i, k)).collect::<Vec<_>>()
        }).map(|(i, k)| format!("{} of {}", COUNCIL_SEATS[i], self.realms[k].name)).collect();
        v["offices"] = json!({"now": now, "held": ch.titles.iter().rev().take(10).rev().collect::<Vec<_>>()});
        // the oldest line shown is the head of their story (where they come from) when the whole of it fits
        v["journal_from_birth"] = json!(ch.journal.len() <= 12 && !ch.journal.is_empty());
        v
    }

    fn ruler_view(&self, c: usize, k: usize) -> Value {
        let y = self.year;
        let r = &self.realms[k];
        let doctrine = self.houses.get(self.chars[c].house).and_then(|h| h.mind.as_ref()).map(|m| m.read(&self.policy_inputs(k, self.mean_army())));
        let hand = self.hands.get(&c);
        let policy: Map<String, Value> = POLICY.iter().enumerate().map(|(p, q)| (q.to_string(), json!({
            "house": doctrine.map(|d| round2(d[p])), "yours": hand.and_then(|h| h.policy[p]).map(round2), "this_year": round2(self.lean(k, p)),
        }))).collect();
        let mut wars = vec![];
        let mut others = vec![];
        for o in 0..self.realms.len() {
            if o == k || !self.active(o) { continue; }
            let ro = &self.realms[o];
            if self.war[k][o] {
                let score = self.wars.iter().find(|w| (w.attacker == k && w.defender == o) || (w.attacker == o && w.defender == k))
                    .map(|w| if w.attacker == k { w.score } else { -w.score });
                wars.push(json!({"with": o, "name": ro.name, "since": self.war_since[k][o], "score_for_you": score.map(round1), "their_weariness": round2(self.weariness[o][k]),
                                 "would_take_peace": self.peace_check(k, o).is_ok()}));
                continue;
            }
            if !self.contact(k, o) { continue; }
            let cause = self.war_check(k, o).map(|found| found.0 .0);
            others.push(json!({"id": o, "name": ro.name, "people": PEOPLES[ro.people.min(3)], "rank": ro.rank, "towns": self.alive_towns_of(o).len(),
                               "army_power": round1(ro.army_power), "relation": round1(self.relation[k][o]), "ally": r.allies.contains(&o),
                               "truce_until": if self.truce[k][o] > y { json!(self.truce[k][o]) } else { Value::Null },
                               "cause_for_war": cause.as_ref().ok(), "why_not": cause.as_ref().err()}));
        }
        others.sort_by(|a, b| b["towns"].as_u64().cmp(&a["towns"].as_u64()));
        json!({
            "realm": k, "name": r.name, "rank": r.rank, "government": r.gov, "towns": self.alive_towns_of(k).len(),
            "treasury": round1(r.gold), "army_power": round1(r.army_power), "legitimacy": self.chars[c].legitimacy.map(round1),
            "tyranny": round1(self.chars[c].tyranny), "overlord": if r.overlord != NONE { json!(self.realms[r.overlord].name) } else { Value::Null },
            "allies": r.allies.iter().filter(|&&o| o < self.realms.len()).map(|&o| self.realms[o].name.clone()).collect::<Vec<_>>(),
            "policy": policy, "wars": wars, "neighbours": others,
        })
    }

    /// Every played person, by who plays them: (person, seat).
    pub fn hands_list(&self) -> Vec<(usize, String)> { self.hands.iter().map(|(&c, h)| (c, h.seat.clone())).collect() }
}

fn round1(x: f64) -> f64 { (x * 10.0).round() / 10.0 }
fn round2(x: f64) -> f64 { (x * 100.0).round() / 100.0 }

/// A deed, as an order names it.
pub fn deed_words(d: &str) -> &'static str {
    match d {
        "rest" => "rest and mend", "train" => "train", "hunt" => "hunt the nearest monster", "delve" => "delve into the nearest ruin",
        "war" => "fight in the realm's wars", "guard" => "guard their town", "study" => "study", "serve" => "serve the crown",
        "bounty" => "hunt bounties", _ => "do as they please",
    }
}

/// A leaning in words, from -1 to 1.
pub fn lean_words(v: f64) -> &'static str {
    match v {
        v if v >= 0.67 => "strongly for it", v if v >= 0.33 => "for it", v if v > 0.05 => "a little for it",
        v if v <= -0.67 => "strongly against it", v if v <= -0.33 => "against it", v if v < -0.05 => "a little against it", _ => "neither way",
    }
}

/// The hands as the snapshot keeps them.
pub type Hands = BTreeMap<usize, Hand>;
