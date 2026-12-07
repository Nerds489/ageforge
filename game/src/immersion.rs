//! Immersive seats: what a played person is told, as a person living in the world would know it.
//!
//! A seat set to immersive (`agents::Spec::immersive`) is sent no levels, scores, ratings, ids or game words. Its turn
//! carries a dispatch in plain prose (`dispatch`) and the same facts in words (`view`): "a master of your craft", "badly
//! wounded", "very rich", "their army is the stronger"; realms by name; the chronicle with its bookkeeping taken out
//! (class-and-level tags, legitimacy scores, the acts of the gods, the lines that say who plays whom). What came of
//! its decisions is told in the second person. Everything is still there for whoever watches from outside: the
//! game's screens and books are unchanged, and a seat that is not immersive is told everything as before.

use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Value};
use world::state::State;

/// Ordinal words for the circles of magic.
const CIRCLES: [&str; 11] = ["no", "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth"];

/// A deed as a decision of one's own.
pub fn deed_phrase(d: &str) -> &'static str {
    match d {
        "rest" => "rest and mend", "train" => "train", "hunt" => "hunt the nearest beast or monster", "delve" => "delve into the nearest ruin",
        "war" => "fight in your realm's wars", "guard" => "guard your town", "study" => "study", "serve" => "serve the crown at court",
        "bounty" => "hunt the bounties posted on the wicked", _ => "go where you please",
    }
}

/// The questions of rule, as a ruler would put them.
pub fn question_phrase(q: &str) -> &'static str {
    match q {
        "relief" => "relief of the poor (or a hard hand with them)",
        "tax relief" => "lifting taxes in hard years (or holding them firm)",
        "thrift" => "keeping coin in reserve (or spending openly)",
        "forced loans" => "seizing merchants' gold when the crown is in debt (or sparing them)",
        "war" => "readiness to make war",
        "peace" => "readiness to end wars early",
        _ => "a matter of rule",
    }
}

fn level_words(l: f64) -> &'static str {
    match l as i64 { ..=4 => "a novice", 5..=11 => "trained", 12..=19 => "seasoned", 20..=29 => "a master of your craft", 30..=49 => "among the greatest of your age", _ => "beyond any living rival" }
}
fn health_words(h: f64) -> &'static str {
    if h >= 8.0 { "in the full flower of health" } else if h >= 6.0 { "hale" } else if h >= 4.0 { "in middling health" } else if h >= 2.0 { "ailing" } else { "gravely ill" }
}
fn wound_words(hp: f64) -> &'static str {
    if hp >= 90.0 { "unhurt" } else if hp >= 60.0 { "lightly wounded" } else if hp >= 35.0 { "wounded" } else { "badly wounded" }
}
fn gold_words(g: f64) -> &'static str {
    if g <= 0.5 { "without a coin to your name" } else if g < 20.0 { "poor" } else if g < 100.0 { "comfortable" } else if g < 400.0 { "wealthy" } else { "very rich" }
}
fn renown_words(r: f64) -> &'static str {
    if r < 10.0 { "unknown beyond your own door" } else if r < 100.0 { "known in your town" } else if r < 400.0 { "known across the realm" } else if r < 1500.0 { "famous" } else { "a legend in your own lifetime" }
}
fn stress_words(s: f64) -> &'static str {
    if s < 20.0 { "at peace with yourself" } else if s < 50.0 { "under some strain" } else if s < 80.0 { "heavily burdened" } else { "near breaking" }
}
fn mood_words(h: f64) -> &'static str { if h > 20.0 { "content" } else if h > -10.0 { "neither glad nor sorrowful" } else { "unhappy" } }
fn treasury_words(g: f64) -> &'static str { if g < 0.0 { "in debt" } else if g < 50.0 { "lean" } else if g < 300.0 { "sound" } else { "overflowing" } }
fn legitimacy_words(l: f64) -> &'static str { if l >= 80.0 { "unquestioned" } else if l >= 55.0 { "accepted" } else if l >= 30.0 { "doubted" } else { "contested" } }
fn relation_words(r: f64) -> &'static str {
    if r > 30.0 { "warm" } else if r > 0.0 { "cordial" } else if r > -30.0 { "cool" } else if r > -60.0 { "hostile" } else { "bitter" }
}
fn score_words(s: f64) -> &'static str {
    if s > 40.0 { "going well for you" } else if s > 0.0 { "leaning your way" } else if s > -40.0 { "leaning against you" } else { "going badly for you" }
}
fn army_words(mine: f64, theirs: f64) -> &'static str {
    if theirs > mine * 1.5 { "far stronger than yours" } else if theirs > mine * 1.1 { "stronger than yours" } else if theirs * 1.1 >= mine { "about the match of yours" } else if theirs * 1.5 >= mine { "weaker than yours" } else { "far weaker than yours" }
}
fn size_words(towns: u64) -> &'static str { match towns { 0..=1 => "a single town", 2..=5 => "a few towns", 6..=20 => "a fair realm", 21..=80 => "a great realm", _ => "a vast realm" } }

/// A line of the chronicle or a journal as someone in the world would hear it: no class-and-level tags, no scores,
/// no markdown. None for a line that is only bookkeeping (the acts of the gods, who plays whom).
pub fn scrub(text: &str) -> Option<String> {
    static TAG: OnceLock<Regex> = OnceLock::new();
    static SCORE: OnceLock<Regex> = OnceLock::new();
    static LEVEL: OnceLock<Regex> = OnceLock::new();
    let t = text.trim();
    let low = t.to_lowercase();
    if t.starts_with("**God.**") || low.contains("makes their choices") || low.contains("the gods turn their eyes") || low.contains(" plays ") && low.contains(" from year ") { return None; }
    // the ten-year summary a followed life gets ("At 110: level 1 Ranger, renown 0, ... health 5, stress 5") is all numbers
    static TALLY: OnceLock<Regex> = OnceLock::new();
    if TALLY.get_or_init(|| Regex::new(r"^At \d+: level \d+").unwrap()).is_match(t) { return None; }
    let tag = TAG.get_or_init(|| Regex::new(r"\s*\((?:Human|Elf|Dwarf|Orc)\s[^()]*?\d+\)").unwrap());
    let score = SCORE.get_or_init(|| Regex::new(r"\s*\((?:legitimacy|level|lv|tier)\s*[-+]?\d+[^()]*\)").unwrap());
    let level = LEVEL.get_or_init(|| Regex::new(r"reaches level \d+").unwrap());
    let t = tag.replace_all(t, "");
    let t = score.replace_all(&t, "");
    let t = level.replace_all(&t, "grows in power");
    let t = t.replace("**", "");
    let t = t.trim().to_string();
    if t.is_empty() { None } else { Some(t) }
}

/// What a played person knows (`State::hand_view`), told in words.
pub fn view(st: &State, c: usize, v: &Value) -> Value {
    let f = |k: &str| v[k].as_f64().unwrap_or(0.0);
    let name = crate::sheet::full_name(st, c);
    let classes: Vec<String> = {
        let mut seen: Vec<String> = vec![];
        for x in v["classes"].as_array().into_iter().flatten() {
            let n = x.as_str().unwrap_or("").rsplit_once(' ').map(|p| p.0.to_string()).unwrap_or_default();
            if !n.is_empty() && !seen.contains(&n) { seen.push(n); }
        }
        seen
    };
    let tier = v["magic_tier"].as_i64().unwrap_or(-1);
    let mut out = json!({
        "name": name, "age": v["age"], "people": v["people"], "sex": v["sex"], "callings": classes,
        "standing": level_words(f("level")), "health": health_words(f("health")), "wounds": wound_words(f("hp")),
        "purse": gold_words(f("gold")), "fame": renown_words(f("renown")), "mind": stress_words(f("stress")), "mood": mood_words(f("happiness")),
        "magic": if tier > 0 { format!("your sorcery reaches the {} circle", CIRCLES[tier.min(10) as usize]) } else { String::new() },
        "personality": v["personality"], "born_with": v["inborn"], "upbringing": v["origin"],
        "heart_set_on": v["ambition"]["now"], "heart_fulfilled": !v["ambition"]["met"].is_null(),
        "home": v["home"], "spouse": v["spouse"], "living_children": v["children"],
        "realm": v["realm"]["name"], "realm_people": v["realm"]["people"], "realm_ruler": v["realm"]["ruler"],
        "hero": v["hero"],
    });
    if let Some(h) = v.get("hero_view").filter(|h| !h.is_null()) {
        out["your_work"] = json!(h["deed_ordered"].as_str().map(deed_phrase).unwrap_or("go wherever the heroes' guild sends you"));
        out["the_guild_would_send_you_to"] = json!(h["guild_advice"].as_array().into_iter().flatten().take(4).filter_map(|a| a[0].as_str().map(deed_phrase)).collect::<Vec<_>>());
    }
    if let Some(r) = v.get("ruler_view").filter(|r| !r.is_null()) {
        let mine = r["army_power"].as_f64().unwrap_or(0.0);
        let policy: serde_json::Map<String, Value> = world::minds::POLICY.iter().map(|q| {
            let p = &r["policy"][q];
            let w = |x: &Value| x.as_f64().map(world::agency::lean_words).unwrap_or("not decided");
            (q.to_string(), json!({"matter": question_phrase(q), "your_house_tradition": w(&p["house"]), "your_own_will": w(&p["yours"])}))
        }).collect();
        out["you_rule"] = json!({
            "realm": r["name"], "rank": r["rank"], "government": r["government"], "towns": r["towns"],
            "treasury": treasury_words(r["treasury"].as_f64().unwrap_or(0.0)), "your_claim": legitimacy_words(r["legitimacy"].as_f64().unwrap_or(50.0)),
            "how_you_are_seen": if r["tyranny"].as_f64().unwrap_or(0.0) >= 40.0 { "called a tyrant" } else if r["tyranny"].as_f64().unwrap_or(0.0) >= 10.0 { "feared by some" } else { "not feared" },
            "overlord": r["overlord"], "allies": r["allies"], "matters_of_rule": policy,
            "wars": r["wars"].as_array().into_iter().flatten().map(|w| json!({
                "against": w["name"], "since": w["since"], "how_it_goes": score_words(w["score_for_you"].as_f64().unwrap_or(0.0)),
                "would_they_take_peace": w["would_take_peace"]})).collect::<Vec<_>>(),
            "neighbours": r["neighbours"].as_array().into_iter().flatten().take(30).map(|n| json!({
                "realm": n["name"], "people": n["people"], "size": size_words(n["towns"].as_u64().unwrap_or(0)),
                "their_army": army_words(mine, n["army_power"].as_f64().unwrap_or(0.0)), "feeling_between_you": relation_words(n["relation"].as_f64().unwrap_or(0.0)),
                "ally": n["ally"], "truce_until": n["truce_until"], "cause_for_war": n["cause_for_war"]})).collect::<Vec<_>>(),
        });
    }
    let stance = v["orders"]["stance"].as_str().map(|s| match s { "flee" => "slip away and flee into exile", "fight" => "fight your way free", _ => "submit to it" }).unwrap_or("answer as your nature bids");
    out["if_they_come_for_you"] = json!(stance);
    out["seats_you_hold"] = v["offices"]["now"].clone();
    out["offices_you_have_held"] = v["offices"]["held"].clone();
    out["plotting_against_your_ruler"] = json!(v["orders"]["plotting"].as_bool().unwrap_or(false));
    out["what_you_may_do"] = json!({
        "work": if v["options"]["deed"].is_null() { Value::Null } else { json!(world::heroes::DEEDS.iter().map(|d| json!([d, deed_phrase(d)])).collect::<Vec<_>>()) },
        "take_up_the_road": v["options"]["road"],
        "set_your_heart": v["options"]["ambition"],
        "if_they_come_for_you": world::fates::ANSWERS,
        "plot_against_your_ruler": true,
    });
    out
}

/// The latest lines of their own life, as they would remember them, newest first. The first line of a life is where
/// they come from: it is told without a year (`null`), since it may tell of many.
pub fn memories(v: &Value) -> Vec<Value> {
    let j = v["journal"].as_array().cloned().unwrap_or_default();
    let n = j.len();
    j.iter().enumerate().filter_map(|(i, e)| {
        let full = v["journal_from_birth"].as_bool() == Some(true) && i + 1 == n;
        scrub(e[2].as_str().unwrap_or("")).map(|t| json!([if full { Value::Null } else { e[0].clone() }, t]))
    }).collect()
}

/// The news, as it is told in the realm.
pub fn news(items: &[Value]) -> Vec<Value> {
    items.iter().filter_map(|n| scrub(n[2].as_str().unwrap_or("")).map(|t| json!([n[0], t]))).collect()
}

/// The dispatch: the whole of a turn in prose.
pub fn dispatch(year: i64, view: &Value, memories: &[Value], news: &[Value], outcomes: &[String], private: &[(i64, String)]) -> String {
    let s = |x: &Value| x.as_str().map(String::from).unwrap_or_default();
    let mut l: Vec<String> = vec![format!("The year is {year}.")];
    let callings = view["callings"].as_array().map(|a| a.iter().map(s).collect::<Vec<_>>().join(", ")).unwrap_or_default();
    l.push(format!("You are {}, {} years old, of the {}{}. In your craft you are {}.", s(&view["name"]), view["age"], s(&view["people"]),
                   if callings.is_empty() { String::new() } else { format!("; {callings}") }, s(&view["standing"])));
    if !s(&view["magic"]).is_empty() { l.push(format!("{}.", cap(&s(&view["magic"])))); }
    l.push(format!("You are {}, {}; {}, {}, {}, {}.", s(&view["health"]), s(&view["wounds"]), s(&view["purse"]), s(&view["fame"]), s(&view["mind"]), s(&view["mood"])));
    let home = s(&view["home"]);
    l.push(if home.is_empty() { format!("You have no settled home; you belong to {} of the {}, ruled by {}.", s(&view["realm"]), s(&view["realm_people"]), s(&view["realm_ruler"])) }
           else { format!("You live in {home}, in {} of the {}, ruled by {}.", s(&view["realm"]), s(&view["realm_people"]), s(&view["realm_ruler"])) });
    if !s(&view["spouse"]).is_empty() { l.push(format!("You are wed to {}.", s(&view["spouse"]))); }
    if view["living_children"].as_u64().unwrap_or(0) > 0 { l.push(format!("You have {} living children.", view["living_children"])); }
    let heart = s(&view["heart_set_on"]);
    l.push(if heart.is_empty() { "Your heart is set on nothing yet.".into() } else { format!("Your heart is set on {heart}{}.", if view["heart_fulfilled"].as_bool() == Some(true) { ", and you have it" } else { "" }) });
    if view["hero"].as_bool() == Some(true) {
        l.push(format!("You walk the hero's road; each year you {}.", s(&view["your_work"])));
        let g: Vec<String> = view["the_guild_would_send_you_to"].as_array().into_iter().flatten().map(s).collect();
        if !g.is_empty() { l.push(format!("The heroes' guild would have you {}.", g.join(", or "))); }
    }
    let seats: Vec<String> = view["seats_you_hold"].as_array().into_iter().flatten().map(s).collect();
    if !seats.is_empty() { l.push(format!("You sit on the council as {}.", seats.join(", and as "))); }
    let held: Vec<String> = view["offices_you_have_held"].as_array().into_iter().flatten().map(s).collect();
    if !held.is_empty() { l.push(format!("Offices you have held: {}.", held.join("; "))); }
    l.push(format!("Should the powerful ever come to kill you, you will {}.", s(&view["if_they_come_for_you"])));
    if view["plotting_against_your_ruler"].as_bool() == Some(true) { l.push(format!("You are plotting against {}.", s(&view["realm_ruler"]))); }
    if let Some(r) = view.get("you_rule") {
        l.push(String::new());
        l.push(format!("You rule {} ({}, {} government, {} towns). Its treasury is {}; your claim to the throne is {}; you are {}.", s(&r["realm"]), s(&r["rank"]), s(&r["government"]), r["towns"], s(&r["treasury"]), s(&r["your_claim"]), s(&r["how_you_are_seen"])));
        for (q, p) in r["matters_of_rule"].as_object().into_iter().flatten() {
            l.push(format!("On {} ({q}): your house's tradition leans {}; your own will: {}.", s(&p["matter"]), s(&p["your_house_tradition"]), s(&p["your_own_will"])));
        }
        for w in r["wars"].as_array().into_iter().flatten() {
            l.push(format!("You are at war with {} since {}; it is {}; they {} take peace now.", s(&w["against"]), w["since"], s(&w["how_it_goes"]), if w["would_they_take_peace"].as_bool() == Some(true) { "would" } else { "would not" }));
        }
        for n in r["neighbours"].as_array().into_iter().flatten() {
            let cause = n["cause_for_war"].as_str().map(|c| format!("; you have cause for war: {c}")).unwrap_or_default();
            l.push(format!("{} ({} of the {}): their army is {}; feeling between you is {}{}{}.", s(&n["realm"]), s(&n["size"]), s(&n["people"]), s(&n["their_army"]), s(&n["feeling_between_you"]),
                           if n["ally"].as_bool() == Some(true) { "; your ally" } else { "" }, cause));
        }
    }
    if !memories.is_empty() {
        l.push(String::new());
        l.push("What has befallen you of late:".into());
        for m in memories.iter().take(12).rev() { l.push(if m[0].is_null() { format!("  Of old: {}", s(&m[1])) } else { format!("  {}: {}", m[0], s(&m[1])) }); }
    }
    if !news.is_empty() {
        l.push(String::new());
        l.push("What is said in the realm:".into());
        for n in news { l.push(format!("  {}: {}", n[0], s(&n[1]))); }
    }
    if !outcomes.is_empty() {
        l.push(String::new());
        l.push("What came of your last decisions:".into());
        for o in outcomes { l.push(format!("  {o}")); }
    }
    if !private.is_empty() {
        l.push(String::new());
        l.push("Your private journal (yours alone; no one else reads it):".into());
        for (y, t) in private.iter().rev().take(8).rev() { l.push(format!("  {y}: {t}")); }
    }
    l.join("\n") + "\n"
}

/// What came of an order, told to the one who gave it.
pub fn outcome(st: &State, c: usize, act: &str, a: &serde_json::Map<String, Value>, r: &Result<String, String>) -> String {
    let name = if st.chars.has(c) { st.chars[c].name.clone() } else { String::new() };
    match r {
        Ok(_) => match act {
            "deed" => match a.get("deed").and_then(|d| d.as_str()) { Some(d) => format!("From now on, each year you {}.", deed_phrase(d)), None => "You go where the heroes' guild sends you.".into() },
            "road" => "You take up the hero's road.".into(),
            "ambition" => format!("Your heart turns to {}.", a.get("ambition").and_then(|x| x.as_str()).unwrap_or("something new")),
            "policy" => format!("Your will on {} is made known.", a.get("question").and_then(|x| x.as_str()).map(question_phrase).unwrap_or("that matter")),
            "war" => "War is declared.".into(),
            "peace" => "Peace is made.".into(),
            "stance" => match a.get("stance").and_then(|x| x.as_str()) {
                Some("flee") => "If they come for you, you will slip away.".into(), Some("fight") => "If they come for you, you will fight.".into(),
                Some(_) => "If they come for you, you will submit.".into(), None => "If they come for you, you will answer as your nature bids.".into() },
            "plot" => if a.get("on").and_then(|x| x.as_bool()) == Some(true) { "You begin to plot.".into() } else { "You plot against no one.".into() },
            _ => "It is done.".into(),
        },
        Err(e) => {
            let e = if e.contains("not again before") { "your heart is not ready to turn again so soon".to_string() } else { e.replace(&name, "you").replace(" their ", " your ").replace(" they ", " you ").replace(" is not ", " are not ") };
            format!("That could not be done: {e}.")
        }
    }
}

fn cap(s: &str) -> String { let mut c = s.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookkeeping_is_taken_out_of_what_is_heard() {
        assert_eq!(scrub("**Ithriel (Elf Knight 100) casts Dawn Unending**, the first tenth-tier spell.").unwrap(), "Ithriel casts Dawn Unending, the first tenth-tier spell.");
        assert_eq!(scrub("Lorion I of the Line of Ilidell is crowned, chosen by the great (legitimacy 62).").unwrap(), "Lorion I of the Line of Ilidell is crowned, chosen by the great.");
        assert_eq!(scrub("Ithriel (Elf Archmage 30) reaches level 30 and becomes an Archmage.").unwrap(), "Ithriel grows in power and becomes an Archmage.");
        for meta in ["**God.** Ithriel gains the trait starblood.", "From now on, The Archmage makes their choices.", "The gods turn their eyes on them, aged 150.",
                     "The Archmage plays Ithriel from year 200.", "At 110: level 1 Ranger, renown 0, married to Eiliel, 1 child living, 0 gold; health 5, stress 5."] {
            assert!(scrub(meta).is_none(), "{meta} was kept");
        }
    }
}
