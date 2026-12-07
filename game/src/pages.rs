//! Pages: anything named in the world can be opened, and the names on its page open in turn.
//!
//! A realm, a house, a town and a person each have a page, built from what the world already holds: rulers and
//! reigns, members, towns, wars, and the chronicle lines that name them. A page also tells the mind behind what it
//! shows (`world::explain`): a house's doctrine, how a realm's ruling house leans this year, why a person holds
//! their ambition and what a hero's guild would have them do. The chronicle is prose with no ids in it, so
//! the names in a line are found with an index of every name the world has given out (`Names`): whole words only, and
//! the longest name first.

use std::collections::{HashMap, HashSet};

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use world::explain::{Explanation, MindOf};
use world::people::NONE;
use world::state::State;
use world::tables::PEOPLES;

use crate::kit::{Seg, ACCENT, MAGENTA, SUCCESS, TEXT};
use crate::news::Follow;
use crate::session::Event;

/// Something with a page of its own.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ref { Person(usize), Realm(usize), House(usize), Town(usize) }

/// How a door is drawn: underlined, in the colour of its kind (people blue, realms amber, houses magenta, towns green).
pub fn door_style(to: Ref) -> Style {
    let c = match to { Ref::Person(_) => Color::Rgb(110, 170, 255), Ref::Realm(_) => ACCENT, Ref::House(_) => MAGENTA, Ref::Town(_) => SUCCESS };
    Style::default().fg(c).add_modifier(Modifier::UNDERLINED)
}

/// True when the world still holds what the door leads to.
pub fn exists(st: &State, to: Ref) -> bool {
    match to { Ref::Person(c) => c < st.chars.len(), Ref::Realm(k) => k < st.realms.len(), Ref::House(h) => h < st.houses.len(), Ref::Town(t) => t < st.towns.len() }
}

/// The name on a door.
pub fn title(st: &State, to: Ref) -> String {
    if !exists(st, to) { return "-".into(); }
    match to {
        Ref::Person(c) => crate::sheet::full_name(st, c),
        Ref::Realm(k) => st.realms[k].name.clone(),
        Ref::House(h) => st.houses[h].name.clone(),
        Ref::Town(t) => st.towns[t].name.clone(),
    }
}

/// The name with enough beside it to tell two of the same name apart, for the list shown when a name could be several.
pub fn label(st: &State, to: Ref) -> String {
    if !exists(st, to) { return "-".into(); }
    let realm = |k: usize| st.realms.get(k).map(|r| r.short.clone()).unwrap_or_else(|| "no realm".into());
    match to {
        Ref::Person(c) => {
            let ch = &st.chars[c];
            let life = match ch.died { Some(d) if !ch.alive => format!("{} to {d}", ch.born), _ => format!("born {}", ch.born) };
            format!("{}  (person: {}, {life}, of {})", title(st, to), PEOPLES[ch.people], realm(ch.realm))
        }
        Ref::Realm(k) => {
            let r = &st.realms[k];
            match r.ended { Some(e) => format!("{}  (realm, {} to {e})", r.name, r.founded_year), None => format!("{}  (realm, since {})", r.name, r.founded_year) }
        }
        Ref::House(h) => format!("{}  (house of the {}, founded {})", st.houses[h].name, PEOPLES[st.houses[h].people], st.houses[h].founded),
        Ref::Town(t) => format!("{}  (town of {}{})", st.towns[t].name, realm(st.towns[t].realm), if st.towns[t].alive { "" } else { ", fallen" }),
    }
}

fn commas(x: f64) -> String {
    let s = (x.round() as i64).abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() { if i > 0 && (s.len() - i).is_multiple_of(3) { out.push(','); } out.push(ch); }
    if x < -0.5 { format!("-{out}") } else { out }
}

fn bare(name: &str) -> &str { name.strip_prefix("the ").unwrap_or(name) }

// ---------------------------------------------------------------- the name index

/// The words a realm's rank puts in front of its place ("the Chiefdom of Muggul") or after it ("the Karhold Clans").
/// A realm that changed rank is still found by its place under any of them. "Duchy" is left out on purpose: the
/// chronicle's duchies are nearly always lands inside a realm.
const TITLES_BEFORE: [&str; 17] = ["Empire", "Court", "Horde", "Kingdom", "March", "Hold", "Warband", "Republic", "See", "Chiefdom", "Kin", "Dominion",
                                   "Hegemony", "Commune", "Under-Throne", "Throne", "Realm"];
const TITLES_AFTER: [&str; 3] = ["Tribe", "Clans", "Warband"];

/// Every name that opens a page, by its exact text.
#[derive(Default)]
pub struct Names {
    by_key: HashMap<String, Vec<Ref>>,
    /// Keys that are a place: a town's name, which a realm seated there shares.
    places: HashSet<String>,
    longest: usize,
    labels: HashMap<Ref, String>,
}

/// The words of a line: where each starts and ends. A possessive's "'s" is left outside its word.
fn words(text: &str) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut start = None;
    let inside = |c: char| c.is_alphanumeric() || c == '\'' || c == '-' || c == '\u{2019}';
    for (i, c) in text.char_indices() {
        match (start, inside(c)) {
            (None, true) => start = Some(i),
            (Some(s), false) => { out.push((s, i)); start = None; }
            _ => {}
        }
    }
    if let Some(s) = start { out.push((s, text.len())); }
    for w in out.iter_mut() {
        let t = &text[w.0..w.1];
        if let Some(cut) = t.strip_suffix("'s").or_else(|| t.strip_suffix("\u{2019}s")) { w.1 = w.0 + cut.len(); }
        while w.1 > w.0 && text[w.0..w.1].ends_with(['\'', '-']) { w.1 -= 1; }
    }
    out.retain(|w| w.1 > w.0);
    out
}

impl Names {
    /// Built from the world between years: realms (living and gone), houses, towns, and the people worth a page
    /// (anyone who ruled, a hero, anyone tracked or with renown).
    pub fn build(st: &State) -> Names {
        let mut n = Names::default();
        for t in &st.towns { n.add(&t.name, Ref::Town(t.id)); n.places.insert(t.name.clone()); }
        // living realms before the gone, so the one still standing heads a list of namesakes
        let mut ks: Vec<usize> = (0..st.realms.len()).collect();
        ks.sort_by_key(|&k| (st.realms[k].extinct, std::cmp::Reverse(st.realms[k].founded_year)));
        for k in ks {
            let r = &st.realms[k];
            n.add(bare(&r.name), Ref::Realm(k));
            if !r.short.is_empty() && r.short != r.name { n.add(bare(&r.short), Ref::Realm(k)); }
            if !r.place.is_empty() { n.add(&r.place, Ref::Realm(k)); n.places.insert(r.place.clone()); }
        }
        for h in &st.houses { n.add(bare(&h.name), Ref::House(h.id)); }
        let mut cs: Vec<usize> = (0..st.chars.len()).filter(|&c| { let ch = &st.chars[c]; ch.ruled.is_some() || ch.hero || ch.tracked || ch.renown > 0.0 }).collect();
        cs.sort_by(|&a, &b| st.chars[b].alive.cmp(&st.chars[a].alive).then(st.chars[b].renown.total_cmp(&st.chars[a].renown)));
        for c in cs {
            let ch = &st.chars[c];
            let full = crate::sheet::full_name(st, c);
            n.add(&full, Ref::Person(c));
            if let Some(r) = ch.regnal.as_ref().filter(|r| !r.is_empty()) { n.add(&format!("{} {r}", ch.name), Ref::Person(c)); }
            else { n.add(&ch.name, Ref::Person(c)); }
        }
        let all: Vec<Ref> = n.by_key.values().flatten().copied().collect();
        for r in all { n.labels.entry(r).or_insert_with(|| label(st, r)); }
        n
    }

    fn add(&mut self, key: &str, to: Ref) {
        if key.is_empty() || !key.starts_with(char::is_uppercase) { return; }
        let v = self.by_key.entry(key.to_string()).or_default();
        if !v.contains(&to) { v.push(to); }
        self.longest = self.longest.max(key.split(' ').count());
    }

    /// The realms a table cell names. A table cuts a long name short, so a cell that opens nothing whole is matched
    /// as the start of a realm's name.
    pub fn realms_named(&self, cell: &str) -> Vec<Ref> {
        let realms = |v: &Vec<Ref>| v.iter().copied().filter(|r| matches!(r, Ref::Realm(_))).collect::<Vec<Ref>>();
        let cell = bare(cell.trim());
        if cell.is_empty() { return vec![]; }
        if let Some(v) = self.by_key.get(cell) { return realms(v); }
        let mut out: Vec<Ref> = self.by_key.iter().filter(|(k, _)| k.starts_with(cell)).flat_map(|(_, v)| realms(v)).collect();
        out.sort_by_key(|r| match r { Ref::Realm(k) => *k, _ => 0 });
        out.dedup();
        out
    }

    /// The label of anything indexed.
    pub fn label(&self, to: Ref) -> String { self.labels.get(&to).cloned().unwrap_or_else(|| "(gone)".into()) }

    /// The doors in a line: (byte start, byte end, who it may be), in order, none overlapping. Longest name first,
    /// whole words only. A place with a realm's title in front ("the Chiefdom of Muggul") or behind ("the Edbury
    /// Tribe") is the realm and the door covers the title; a bare place is the town first, then the realm seated there.
    pub fn find(&self, text: &str) -> Vec<(usize, usize, Vec<Ref>)> {
        let ws = words(text);
        let word = |i: usize| &text[ws[i].0..ws[i].1];
        let mut out: Vec<(usize, usize, Vec<Ref>)> = vec![];
        let mut i = 0;
        while i < ws.len() {
            if !word(i).starts_with(char::is_uppercase) { i += 1; continue; }
            let s = ws[i].0;
            let hit = (1..=self.longest.min(ws.len() - i)).rev().find_map(|len| self.by_key.get(&text[s..ws[i + len - 1].1]).map(|c| (len, c)));
            let Some((len, cands)) = hit else { i += 1; continue };
            let (mut start, mut end, mut cands) = (s, ws[i + len - 1].1, cands.clone());
            if self.places.contains(&text[s..end]) {
                let realms: Vec<Ref> = cands.iter().copied().filter(|r| matches!(r, Ref::Realm(_))).collect();
                let floor = out.last().map(|m| m.1).unwrap_or(0);
                let before = i >= 2 && word(i - 1) == "of" && TITLES_BEFORE.contains(&word(i - 2)) && &text[ws[i - 2].1..s] == " of " && ws[i - 2].0 >= floor;
                let after = i + len < ws.len() && TITLES_AFTER.contains(&word(i + len)) && &text[end..ws[i + len].0] == " ";
                if !realms.is_empty() && (before || after) {
                    cands = realms;
                    if before { start = ws[i - 2].0; } else { end = ws[i + len].1; i += 1; }
                } else {
                    cands.sort_by_key(|r| !matches!(r, Ref::Town(_))); // the town first
                }
            }
            out.push((start, end, cands));
            i += len;
        }
        out
    }

    /// True when the line names `who`, and names it first among those the name could be.
    pub fn mentions(&self, text: &str, who: Ref) -> bool {
        self.find(text).iter().any(|m| m.2.first() == Some(&who) || (matches!(who, Ref::Person(_)) && m.2.contains(&who)))
    }

    /// A run of text as runs with its names made doors. Each door's candidates are pushed onto `doors`.
    pub fn link(&self, text: &str, style: Style, doors: &mut Vec<Vec<Ref>>, out: &mut Vec<Seg>) {
        let mut at = 0;
        for (s, e, cands) in self.find(text) {
            if s > at { out.push(Seg::new(&text[at..s], style)); }
            let mut st = door_style(cands[0]);
            if style.add_modifier.contains(Modifier::BOLD) { st = st.add_modifier(Modifier::BOLD); }
            doors.push(cands);
            out.push(Seg::door(&text[s..e], st, doors.len() - 1));
            at = e;
        }
        if at < text.len() { out.push(Seg::new(&text[at..], style)); }
    }

    /// A styled line with the names in it made doors.
    pub fn link_line(&self, line: &Line<'static>, doors: &mut Vec<Vec<Ref>>) -> Vec<Seg> {
        let mut out = vec![];
        for sp in &line.spans { self.link(&sp.content, sp.style, doors, &mut out); }
        out
    }
}

// ---------------------------------------------------------------- the finder

/// Everything that can be found by name (`/`): every realm and house, every town, and every person who is alive or
/// worth a page. Gathered once when the finder opens; each keystroke only reads it.
pub struct Finder { all: Vec<(Ref, String, String)> }

/// The one fact that tells a thing from its namesakes: for a person their people, their years and their realm (and
/// the throne they hold or held); for a realm its years; for a house its people and its founding; for a town its realm.
pub fn fact(st: &State, to: Ref) -> String {
    let base = label(st, to);
    let Ref::Person(c) = to else { return base };
    match st.chars.get(c).and_then(|ch| ch.ruled) {
        Some((k, _, end)) if k < st.realms.len() => match base.strip_suffix(')') {
            Some(b) => format!("{b}; {} {})", if end.is_none() && st.realms[k].ruler == c { "rules" } else { "ruled" }, st.realms[k].name),
            None => base,
        },
        _ => base,
    }
}

impl Finder {
    pub fn build(st: &State) -> Finder {
        let mut all: Vec<(Ref, String, String)> = vec![];
        let mut put = |r: Ref, name: String| { let low = name.to_lowercase(); all.push((r, low, fact(st, r))); };
        // the standing realms before the fallen, so the one that stands heads its namesakes
        let mut ks: Vec<usize> = (0..st.realms.len()).collect();
        ks.sort_by_key(|&k| (st.realms[k].extinct, k));
        for k in ks { put(Ref::Realm(k), st.realms[k].name.clone()); }
        for h in st.houses.ids() { put(Ref::House(h), st.houses[h].name.clone()); }
        let mut ts: Vec<usize> = (0..st.towns.len()).collect();
        ts.sort_by_key(|&t| (!st.towns[t].alive, t));
        for t in ts { put(Ref::Town(t), st.towns[t].name.clone()); }
        // the living and the notable dead, the tracked and the renowned first
        let mut cs: Vec<usize> = st.chars.ids().filter(|&c| { let ch = &st.chars[c]; ch.alive || ch.ruled.is_some() || ch.hero || ch.tracked || ch.renown > 0.0 }).collect();
        cs.sort_by(|&a, &b| { let (x, y) = (&st.chars[a], &st.chars[b]); y.tracked.cmp(&x.tracked).then(y.alive.cmp(&x.alive)).then(y.renown.total_cmp(&x.renown)).then(a.cmp(&b)) });
        for c in cs { put(Ref::Person(c), crate::sheet::full_name(st, c)); }
        Finder { all }
    }

    /// What a query finds, best first, at most `max`: the whole name, then the start of the name, then the start of
    /// a word in it, then anywhere in it. Within each, realms, houses, towns, then people, as gathered.
    pub fn find(&self, query: &str, max: usize) -> (Vec<(Ref, String)>, usize) {
        let q = query.trim().to_lowercase();
        if q.is_empty() { return (vec![], 0); }
        let mut hits: Vec<(u8, usize)> = vec![];
        for (i, (_, name, _)) in self.all.iter().enumerate() {
            let Some(at) = name.find(&q) else { continue };
            let bare = name.strip_prefix("the ").unwrap_or(name);
            let rank = if name == &q || bare == q { 0 } else if at == 0 || bare.starts_with(&q) { 1 }
                       else if name.match_indices(&q).any(|(j, _)| name[..j].ends_with([' ', '-', '\''])) { 2 } else { 3 };
            hits.push((rank, i));
        }
        hits.sort();
        let total = hits.len();
        (hits.into_iter().take(max).map(|(_, i)| (self.all[i].0, self.all[i].2.clone())).collect(), total)
    }
}

// ---------------------------------------------------------------- the pages

/// A page: its lines, and for each door in them who it may lead to (a `Seg`'s link is a place in `doors`).
pub struct Page { pub of: Ref, pub title: String, pub lines: Vec<Vec<Seg>>, pub doors: Vec<Vec<Ref>> }

/// The most chronicle entries a page tells; the rest are a search away in the Chronicle tab.
const STORY: usize = 150;

enum P { T(String), Dim(String), D(Ref) }
fn t(s: impl Into<String>) -> P { P::T(s.into()) }
fn dim(s: impl Into<String>) -> P { P::Dim(s.into()) }

struct Pen<'a> { st: &'a State, names: &'a Names, lines: Vec<Vec<Seg>>, doors: Vec<Vec<Ref>> }

impl Pen<'_> {
    fn row(&mut self, parts: Vec<P>) {
        let mut line = vec![];
        for p in parts {
            match p {
                P::T(s) => line.push(Seg::plain(s)),
                P::Dim(s) => line.push(Seg::dim(s)),
                P::D(to) if exists(self.st, to) => { self.doors.push(vec![to]); line.push(Seg::door(title(self.st, to), door_style(to), self.doors.len() - 1)); }
                P::D(_) => line.push(Seg::dim("-")),
            }
        }
        self.lines.push(line);
    }
    fn text(&mut self, s: impl Into<String>) { self.lines.push(vec![Seg::plain(s)]); }
    fn head(&mut self, s: &str) {
        self.lines.push(vec![]);
        self.lines.push(vec![Seg::new(s, Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))]);
    }
    fn field(&mut self, name: &str, mut rest: Vec<P>) { rest.insert(0, dim(format!("{name:<12}"))); self.row(rest); }

    /// A line of a book (markdown) as a line of the page, with the names in it made doors.
    fn told(&mut self, markdown: &str) {
        for l in crate::kit::markdown(markdown) { let line = self.names.link_line(&l, &mut self.doors); self.lines.push(line); }
    }

    /// A mind explained under a heading: the whole of it in a sentence, then what it sees, leans to, chose and
    /// has learnt (`Explanation::lines`), and last a dim line saying what kind of mind this is.
    fn mind(&mut self, head: &str, e: &Explanation) {
        self.head(head);
        self.told(&e.summary);
        for l in e.lines() { self.told(&l); }
        self.lines.push(vec![Seg::dim(format!("What this is: {}", e.what))]);
    }

    /// The newest chronicle entries that name `who`, newest first. `needles` are plain text every such entry holds,
    /// so the whole chronicle is only searched for them and the name index reads just the lines that pass.
    fn story(&mut self, events: &[Event], who: Ref, needles: &[String], head: &str) {
        let needles: Vec<&String> = needles.iter().filter(|n| !n.is_empty()).collect();
        if needles.is_empty() { return; }
        let mut found: Vec<&Event> = vec![];
        let mut more = false;
        for e in events.iter().rev() {
            if !needles.iter().any(|n| e.text.contains(n.as_str())) { continue; }
            let text = e.text.replace("**", "");
            if !self.names.mentions(&text, who) { continue; }
            if found.len() >= STORY { more = true; break; }
            found.push(e);
        }
        if found.is_empty() { return; }
        self.head(&format!("{head} (newest first)"));
        for e in found {
            let mut line = vec![Seg::dim(format!("{:>5}  ", e.year))];
            let style = if e.major { Style::default().fg(TEXT).add_modifier(Modifier::BOLD) } else { Style::default().fg(TEXT) };
            self.names.link(&e.text.replace("**", ""), style, &mut self.doors, &mut line);
            self.lines.push(line);
        }
        if more { self.lines.push(vec![Seg::dim(format!("        ... and earlier entries: search the Chronicle tab for \"{}\"", needles[0]))]); }
    }
}

/// Build the page of `of` from the world and its chronicle; `follows` are the houses followed (a house's page says
/// whether it is one of them, and who heads it).
pub fn build(st: &State, follows: &[Follow], of: Ref, events: &[Event], names: &Names) -> Page {
    let mut pen = Pen { st, names, lines: vec![], doors: vec![] };
    if !exists(st, of) {
        pen.text("This is no longer in the world.");
        return Page { of, title: "gone".into(), lines: pen.lines, doors: pen.doors };
    }
    let name = title(st, of);
    pen.lines.push(vec![Seg::new(name.clone(), door_style(of).remove_modifier(Modifier::UNDERLINED).add_modifier(Modifier::BOLD))]);
    match of { Ref::Realm(k) => realm(&mut pen, k, events), Ref::House(h) => house(&mut pen, h, events, follows.iter().find(|f| f.house == h)), Ref::Town(tn) => town(&mut pen, tn, events), Ref::Person(c) => person(&mut pen, c, events) }
    Page { of, title: name, lines: pen.lines, doors: pen.doors }
}

fn years(from: i64, to: Option<i64>) -> String { match to { Some(e) => format!("{from} to {e}"), None => format!("{from} to now") } }

fn realm(pen: &mut Pen, k: usize, events: &[Event]) {
    let st = pen.st;
    let r = &st.realms[k];
    let towns = { let mut v = st.alive_towns_of(k); v.sort_by(|&a, &b| st.towns[b].pop.total_cmp(&st.towns[a].pop)); v };
    let pop: f64 = towns.iter().map(|&x| st.towns[x].pop).sum();
    let life = match r.ended { Some(e) => format!("Founded in year {}, ended in year {e}: it stood {} years.", r.founded_year, e - r.founded_year),
                               None if r.extinct => format!("Founded in year {}; it is no more.", r.founded_year),
                               None => format!("Founded in year {}; it has stood {} years.", r.founded_year, st.year - r.founded_year) };
    let a = if r.rank.starts_with(['a', 'e', 'i', 'o', 'u']) { "An" } else { "A" };
    pen.text(format!("{a} {} of the {}. Rule: {}; succession by {}. {life}", r.rank, PEOPLES[r.people], r.gov, r.law));
    pen.lines.push(vec![]);
    if !r.extinct {
        let since = r.reigns.last().filter(|x| x.id == r.ruler).map(|x| format!("  since year {}", x.start)).unwrap_or_default();
        pen.field("Ruler", vec![P::D(Ref::Person(r.ruler)), dim(since)]);
        if r.regent != NONE { pen.field("Regent", vec![P::D(Ref::Person(r.regent))]); }
    }
    pen.field("House", vec![P::D(Ref::House(r.house))]);
    let seat = st.capital_of(k);
    if seat != NONE { pen.field("Seat", vec![P::D(Ref::Town(seat))]); }
    if r.overlord != NONE { pen.field("Overlord", vec![P::D(Ref::Realm(r.overlord))]); }
    if r.parent != NONE { pen.field("Broke from", vec![P::D(Ref::Realm(r.parent))]); }
    if !r.extinct { pen.field("Holds", vec![t(format!("{} people in {} towns; {} gold; an army of {}", commas(pop), towns.len(), commas(r.gold), commas(r.army_power)))]); }
    if let Some(e) = st.explain(MindOf::Realm(k)) {
        pen.mind("HOW ITS RULING HOUSE LEANS THIS YEAR", &e);
        pen.row(vec![dim("The doctrine behind this, and how it has changed, is on the page of "), P::D(Ref::House(st.chars[r.ruler].house)), dim(".")]);
    }
    let wars: Vec<&world::people::War> = st.wars.iter().filter(|w| w.attacker == k || w.defender == k).collect();
    if !wars.is_empty() {
        pen.head("AT WAR");
        for w in wars {
            let (other, side) = if w.attacker == k { (w.defender, "against") } else { (w.attacker, "attacked by") };
            pen.row(vec![t(format!("  {side} ")), P::D(Ref::Realm(other)), dim(format!("  {}, since year {}, warscore {:+.0}", w.cb, w.start, if w.attacker == k { w.score } else { -w.score }))]);
        }
    }
    let allies: Vec<usize> = r.allies.iter().copied().filter(|&a| a < st.realms.len() && !st.realms[a].extinct).collect();
    if !allies.is_empty() {
        pen.head("ALLIES");
        for a in allies { pen.row(vec![t("  "), P::D(Ref::Realm(a))]); }
    }
    let vassals: Vec<usize> = (0..st.realms.len()).filter(|&o| st.realms[o].overlord == k && !st.realms[o].extinct).collect();
    if !vassals.is_empty() {
        pen.head("PAY IT TRIBUTE");
        for o in vassals { pen.row(vec![t("  "), P::D(Ref::Realm(o))]); }
    }
    if !towns.is_empty() {
        pen.head(&format!("TOWNS ({}, largest first)", towns.len()));
        for &x in towns.iter().take(12) {
            pen.row(vec![t("  "), P::D(Ref::Town(x)), dim(format!("  {} people{}", commas(st.towns[x].pop), if st.towns[x].capital { ", the seat" } else { "" }))]);
        }
        if towns.len() > 12 { pen.row(vec![dim(format!("  ... and {} more", towns.len() - 12))]); }
    }
    if !r.extinct { trade(pen, k); }
    let broke: Vec<usize> = (0..st.realms.len()).filter(|&o| st.realms[o].parent == k).collect();
    if !broke.is_empty() {
        pen.head("BROKE AWAY FROM IT");
        for o in broke { pen.row(vec![t("  "), P::D(Ref::Realm(o)), dim(format!("  in year {}", st.realms[o].founded_year))]); }
    }
    if !r.reigns.is_empty() {
        pen.head(&format!("REIGNS ({}, newest first)", r.reigns.len()));
        for x in r.reigns.iter().rev() {
            let how = x.how.as_deref().filter(|h| !h.is_empty()).map(|h| format!("  {h}")).unwrap_or_default();
            pen.row(vec![dim(format!("  {:<14}", years(x.start, x.end))), P::D(Ref::Person(x.id)), dim(how)]);
        }
    }
    pen.story(events, Ref::Realm(k), &[bare(&r.name).to_string(), r.place.clone(), bare(&r.short).to_string()], "ITS STORY");
}

fn house(pen: &mut Pen, h: usize, events: &[Event], follow: Option<&Follow>) {
    let st = pen.st;
    let x = &st.houses[h];
    pen.text(format!("A house of the {}, founded in year {}. Prestige {}; {} of its blood have ruled, {} years on thrones in all.{}",
                     PEOPLES[x.people], x.founded, commas(x.prestige), x.rulers, x.reign_years, if x.cursed { " It is cursed." } else { "" }));
    // who heads it, and whether it is followed: its head is the one tracked, and each heir after them
    let head = follow.map(|f| f.head).unwrap_or_else(|| crate::news::head_of(st, h, NONE));
    match follow {
        Some(f) => pen.lines.push(vec![Seg::new(format!("You follow this house, since year {}: its head is tracked, and each heir after them. f stops following it.", f.since), Style::default().fg(MAGENTA))]),
        None if head != NONE => pen.lines.push(vec![Seg::dim("Press f to follow this house: its head is tracked, and when they die, their heir, for as long as the line lasts.")]),
        None => {}
    }
    if !x.origin.is_empty() { pen.text(x.origin.clone()); }
    if x.merchant.0 > 0 && x.merchant.1 < st.towns.len() {
        let holds = st.trade.houses.iter().any(|e| e.0 == h);
        pen.row(vec![dim("A merchant house: it grew great in "), P::D(Ref::Town(x.merchant.1)),
                     dim(format!(" in year {}, and {}.", x.merchant.0, if holds { "holds a great market still" } else { "has lost the markets it held" }))]);
    }
    pen.lines.push(vec![]);
    if head != NONE { pen.field("Head", vec![P::D(Ref::Person(head)), dim(format!("  aged {}", st.chars[head].age(st.year)))]); }
    else { pen.field("Head", vec![dim("no one: none of its blood is left living")]); }
    pen.field("Founder", vec![P::D(Ref::Person(x.founder))]);
    if x.parent != NONE { pen.field("A branch of", vec![P::D(Ref::House(x.parent))]); }
    match st.explain(MindOf::House(h)) {
        Some(e) => {
            pen.mind("ITS MIND", &e);
            let from = x.mind.as_ref().map(|m| m.lineage).filter(|&f| f != NONE && f < st.houses.len());
            if let Some(f) = from { pen.row(vec![dim("The mind it was copied from is on the page of "), P::D(Ref::House(f)), dim(".")]); }
        }
        None => { pen.head("ITS MIND"); pen.row(vec![dim("It has none yet: a house grows a mind the first time one of its blood rules, or when it branches.")]); }
    }
    let crowns: Vec<usize> = (0..st.realms.len()).filter(|&k| st.realms[k].house == h && !st.realms[k].extinct).collect();
    if !crowns.is_empty() {
        pen.head("CROWNS IT HOLDS");
        for k in crowns { pen.row(vec![t("  "), P::D(Ref::Realm(k)), dim("  under "), P::D(Ref::Person(st.realms[k].ruler))]); }
    }
    let mut line: Vec<(i64, Option<i64>, usize, usize)> = vec![];
    for (k, r) in st.realms.iter().enumerate() {
        for g in &r.reigns { if st.chars.get(g.id).is_some_and(|c| c.house == h) { line.push((g.start, g.end, g.id, k)); } }
    }
    line.sort_by_key(|g| std::cmp::Reverse(g.0));
    if !line.is_empty() {
        pen.head(&format!("THE LINE ({} reigns, newest first)", line.len()));
        for (a, b, c, k) in line.iter().take(80) { pen.row(vec![dim(format!("  {:<14}", years(*a, *b))), P::D(Ref::Person(*c)), dim("  of "), P::D(Ref::Realm(*k))]); }
        if line.len() > 80 { pen.row(vec![dim(format!("  ... and {} earlier", line.len() - 80))]); }
    }
    let cadets: Vec<usize> = st.houses.ids().filter(|&o| st.houses[o].parent == h).collect();
    if !cadets.is_empty() {
        pen.head("BRANCHES OF IT");
        for o in cadets { pen.row(vec![t("  "), P::D(Ref::House(o)), dim(format!("  founded {}", st.houses[o].founded))]); }
    }
    let mut living: Vec<usize> = st.living.iter().copied().filter(|&c| st.chars[c].alive && st.chars[c].house == h).collect();
    living.sort_by(|&a, &b| st.chars[b].renown.total_cmp(&st.chars[a].renown));
    if !living.is_empty() {
        pen.head(&format!("LIVING MEMBERS ({}, by renown)", living.len()));
        for &c in living.iter().take(20) { pen.row(vec![t("  "), P::D(Ref::Person(c)), dim(format!("  aged {}, level {}", st.chars[c].age(st.year), st.chars[c].level))]); }
        if living.len() > 20 { pen.row(vec![dim(format!("  ... and {} more", living.len() - 20))]); }
    }
    pen.story(events, Ref::House(h), &[bare(&x.name).to_string()], "ITS STORY");
}

/// A price as the pages give it: gold for a thousand loads.
fn price(p: f64) -> String { crate::sheet::price(p) }

/// A town's market: how much passes through it, what it sells and what it lacks, and the roads and the quay it has.
fn market(pen: &mut Pen, tn: usize) {
    use world::goods::{G, GOODS};
    let st = pen.st;
    let Some(m) = st.market_of(tn) else { return };
    pen.head("MARKET");
    let busier = st.trade.markets.iter().filter(|o| o.through > m.through).count();
    if m.through > 0.0 {
        pen.text(format!("Goods worth {:.1} gold entered it this year; {} of the world's {} markets saw more.", m.through * 10.0, busier, st.trade.markets.len()));
    } else { pen.text("Nothing was bought here this year."); }
    // the gods' hand on it: its roads shut, a blight on what it makes
    let x = &st.towns[tn];
    if let Some(&(_, until)) = st.trade.closed.iter().find(|c| c.0 == tn && c.1 >= st.year) {
        pen.text(format!("The gods have shut its roads{} until year {until}.", if x.port { " and its harbour" } else { "" }));
    }
    let sea = st.sea_of_town(tn);
    for b in st.trade.blights.iter().filter(|b| b.until >= st.year && ((b.land >= 0 && b.land == x.landmass) || (b.sea >= 0 && Some(b.sea) == sea))) {
        pen.text(format!("A blight of the gods halves the {} it makes until year {}.", GOODS.get(b.good as usize).map_or("goods", |d| d.name), b.until));
    }
    let mut sells: Vec<usize> = (0..G).filter(|&g| m.sold.0[g] > 0.0).collect();
    sells.sort_by(|&a, &b| (m.sold.0[b] * m.price.0[b]).total_cmp(&(m.sold.0[a] * m.price.0[a])).then(a.cmp(&b)));
    for &g in sells.iter().take(4) {
        pen.row(vec![dim("  sells       "), t(format!("{:<15}", GOODS[g].name)), dim(format!("{} loads at {} (it is used to {})", commas(m.sold.0[g]), price(m.price.0[g]), price(m.norm.0[g])))]);
    }
    let mut lacks: Vec<usize> = (0..G).filter(|&g| m.demand.0[g] > 0.0 && m.supply.0[g] < 0.6 && m.sold.0[g] <= 0.0).collect();
    lacks.sort_by(|&a, &b| m.supply.0[a].total_cmp(&m.supply.0[b]).then(a.cmp(&b)));
    for &g in lacks.iter().take(4) {
        let from = m.from.get(g).copied().unwrap_or(NONE);
        let mut row = vec![dim("  lacks       "), t(format!("{:<15}", GOODS[g].name)), dim(format!("{:.0}% of its want met, at {} (it is used to {})", 100.0 * m.supply.0[g], price(m.price.0[g]), price(m.norm.0[g])))];
        if from != NONE { row.push(dim(", bought from ")); row.push(P::D(Ref::Town(from))); } else { row.push(dim("; none reaches it")); }
        pen.row(row);
    }
    // its links, as they stand now
    let rt = st.trade_routes();
    let Ok(me) = rt.towns.binary_search(&tn) else { return };
    let (mut roads, mut shut) = (vec![], 0);
    for l in rt.links.iter().filter(|l| l.way == world::trade::Way::Road && (l.a as usize == me || l.b as usize == me)) {
        let other = rt.towns[if l.a as usize == me { l.b } else { l.a } as usize];
        if !l.open { shut += 1; }
        if roads.len() < 8 { roads.push((other, l.open)); }
    }
    if !roads.is_empty() {
        let mut row = vec![dim("  roads to    ")];
        for (i, &(o, open)) in roads.iter().enumerate() {
            if i > 0 { row.push(dim(", ")); }
            row.push(P::D(Ref::Town(o)));
            if !open { row.push(dim(" (shut)")); }
        }
        pen.row(row);
        if shut > 0 { pen.row(vec![dim(format!("              {shut} of its roads are shut by war, siege or the gods."))]); }
    }
    // (a quay into a league's waters is the league's, and its section says so)
    let waters = rt.seas.len() - rt.leagues.len();
    for l in rt.links.iter().filter(|l| l.way == world::trade::Way::Quay && l.a as usize == me && (l.b as usize - rt.towns.len()) < waters) {
        let name = sea_name(st, rt.seas[l.b as usize - rt.towns.len()]);
        pen.row(vec![dim("  quay on     "), t(name), dim(if !l.open { " (shut)".to_string() } else if l.risk > 0.0 { format!(" ({:.0}% of what sails is lost)", 100.0 * l.risk) } else { String::new() })]);
    }
}

fn sea_name(st: &State, sea: i32) -> String {
    st.map.sea_names.iter().find(|x| x.0 as i32 == sea).map(|x| x.1.clone()).unwrap_or_else(|| "the open sea".into())
}

/// A town of a living trade league: at its seat, the league, its ports and any realm it has shut out; elsewhere, a
/// line naming the league and its seat.
fn league(pen: &mut Pen, tn: usize) {
    use world::goods::GOODS;
    let st = pen.st;
    let Some(l) = st.trade.leagues.iter().find(|l| l.ended == 0 && l.members.contains(&tn)) else { return };
    let sea = sea_name(st, l.sea);
    pen.head("LEAGUE");
    if l.seat != tn {
        pen.row(vec![dim(format!("A port of {}, whose seat is ", l.name)), P::D(Ref::Town(l.seat)), dim(".")]);
        return;
    }
    pen.text(format!("The seat of {}, sworn in year {}: {} ports of {sea} that take no toll of each other's loads and sail in convoy, so pirates and sea beasts take half as much of what they ship. Its ports sold most in {} the year it rose.",
                     l.name, l.founded, l.members.len(), GOODS.get(l.good as usize).map_or("goods", |d| d.name)));
    let mut row = vec![dim("  its ports   ")];
    for (i, &m) in l.members.iter().enumerate() {
        if i > 0 { row.push(dim(", ")); }
        row.push(P::D(Ref::Town(m)));
    }
    pen.row(row);
    if l.grudge != NONE && l.grudge_until >= st.year && l.grudge < st.realms.len() {
        pen.row(vec![dim("  shut out    "), P::D(Ref::Realm(l.grudge)), dim(format!(": no ship of the league puts in at its harbours on {sea} until year {}", l.grudge_until))]);
    }
}

/// A realm's trade: what its towns sold abroad and bought, what its crown took, and the strategic goods its seat has
/// or goes without.
fn trade(pen: &mut Pen, k: usize) {
    use world::goods::{strategic, G, GOODS};
    let st = pen.st;
    let Some(r) = st.realm_trade(k) else { return };
    pen.head("TRADE");
    pen.text(format!("Its towns sold goods worth {:.1} gold to other realms this year and bought {:.1}: a balance of {}. Tolls on what entered its towns came to {:.2}, carriage to {:.2}.",
                     r.exports, r.imports, crate::sheet::balance(r.exports - r.imports), r.customs, r.freight));
    let cap = st.capital_of(k);
    if let Some(m) = (cap != NONE).then(|| st.market_of(cap)).flatten() {
        let wanted: Vec<usize> = (0..G).filter(|&g| strategic(g) && m.demand.0[g] > 0.0 && st.trade.made.0[g] > 0.0).collect();
        let (has, lacks): (Vec<usize>, Vec<usize>) = wanted.iter().partition(|&&g| r.supplied & (1 << g) != 0);
        if !has.is_empty() { pen.field("Supplied", vec![t(has.iter().map(|&g| GOODS[g].name).collect::<Vec<_>>().join(", "))]); }
        if !lacks.is_empty() { pen.field("Lacks", vec![t(lacks.iter().map(|&g| GOODS[g].name).collect::<Vec<_>>().join(", "))]); }
    }
    let mut terms = vec![t(if st.realms[k].trade_protectionist { "a tenth on what enters (it protects its own)" } else { "three in the hundred on what enters" })];
    if st.realms[k].blockaded > st.year { terms.push(dim("; its harbours are blockaded")); }
    for l in st.trade.leagues.iter().filter(|l| l.ended == 0 && l.grudge == k && l.grudge_until >= st.year) {
        terms.push(dim(format!("; {} has shut its harbours on {} until year {}", l.name, sea_name(st, l.sea), l.grudge_until)));
    }
    // the gods' embargoes, laid by it or on it
    for (r, realm) in st.realms.iter().enumerate() {
        for m in realm.mods.iter().filter(|m| m.0 == "embargo" && m.2 >= st.year) {
            let on = m.1 as usize;
            let other = if r == k { on } else if on == k { r } else { continue };
            if other >= st.realms.len() { continue; }
            terms.extend([dim("; the gods forbid its trade with "), P::D(Ref::Realm(other)), dim(format!(" until year {}", m.2))]);
        }
    }
    pen.field("Tariff", terms);
    let lanes: Vec<&world::trade::Lane> = st.trade.lanes.iter().filter(|l| [l.from, l.to].iter().any(|&x| st.towns.get(x).is_some_and(|s| s.realm == k))).take(5).collect();
    for l in lanes {
        pen.row(vec![dim("  "), P::D(Ref::Town(l.from)), dim(" sells "), t(GOODS.get(l.good as usize).map(|d| d.name).unwrap_or("goods")), dim(" to "), P::D(Ref::Town(l.to)),
                     dim(format!("  ({} loads, {:.1} gold)", commas(l.loads), l.value))]);
    }
}

fn town(pen: &mut Pen, tn: usize, events: &[Event]) {
    let st = pen.st;
    let x = &st.towns[tn];
    let mut what = if x.alive { format!("{} people live here. Founded in year {}.", commas(x.pop), x.founded) } else { format!("It has fallen. Founded in year {}.", x.founded) };
    if x.capital { what += " It is the seat of its realm."; }
    if x.port { what += " A port."; }
    if x.walls > 0 { what += &format!(" Walls of level {}.", x.walls); }
    pen.text(what);
    pen.lines.push(vec![]);
    pen.field("Realm", vec![P::D(Ref::Realm(x.realm))]);
    pen.field("People", vec![t(PEOPLES.get(x.culture).copied().unwrap_or("mixed"))]);
    pen.field("Where", vec![t(format!("{}, {} on the map", x.pos.0, x.pos.1))]);
    let mut here: Vec<usize> = st.living.iter().copied().filter(|&c| st.chars[c].alive && st.chars[c].home == tn).collect();
    here.sort_by(|&a, &b| st.chars[b].renown.total_cmp(&st.chars[a].renown));
    if !here.is_empty() {
        pen.head(&format!("NOTABLE PEOPLE WHO LIVE HERE ({}, by renown)", here.len()));
        for &c in here.iter().take(20) { pen.row(vec![t("  "), P::D(Ref::Person(c)), dim(format!("  aged {}, level {}", st.chars[c].age(st.year), st.chars[c].level))]); }
        if here.len() > 20 { pen.row(vec![dim(format!("  ... and {} more", here.len() - 20))]); }
    }
    if x.alive { market(pen, tn); league(pen, tn); }
    pen.story(events, Ref::Town(tn), std::slice::from_ref(&x.name), "ITS STORY");
}

fn person(pen: &mut Pen, c: usize, events: &[Event]) {
    let st = pen.st;
    let ch = &st.chars[c];
    let life = if ch.alive { format!("living, aged {}", ch.age(st.year)) } else { format!("{} in year {}, aged {}", ch.cause.as_deref().unwrap_or("died"), ch.died.unwrap_or(st.year), ch.age(ch.died.unwrap_or(st.year))) };
    let follow = if ch.tracked { " You follow this life (f stops following it)." } else if ch.alive { " Press f to follow this life." } else { "" };
    pen.text(format!("One of the {}, born in year {}; {life}.{follow}", PEOPLES[ch.people], ch.born));
    pen.lines.push(vec![]);
    let at = |x: usize, make: fn(usize) -> Ref| if x == NONE { dim("-") } else { P::D(make(x)) };
    pen.field("Realm", vec![at(ch.realm, Ref::Realm)]);
    pen.field("Lives in", vec![at(ch.home, Ref::Town)]);
    pen.field("House", vec![at(ch.house, Ref::House)]);
    if let Some((k, a, b)) = ch.ruled { pen.field(if b.is_none() { "Rules" } else { "Ruled" }, vec![P::D(Ref::Realm(k)), dim(format!("  {}", years(a, b)))]); }
    pen.field("Father", vec![at(ch.father, Ref::Person)]);
    pen.field("Mother", vec![at(ch.mother, Ref::Person)]);
    pen.field("Spouse", vec![at(ch.spouse, Ref::Person)]);
    if !ch.former.is_empty() {
        let mut v = vec![];
        for (i, &f) in ch.former.iter().enumerate() { if i > 0 { v.push(dim(", ")); } v.push(P::D(Ref::Person(f))); }
        pen.field("Wed before", v);
    }
    if !ch.children.is_empty() {
        pen.head(&format!("CHILDREN ({})", ch.children.len()));
        for &kid in ch.children.iter().take(24) {
            let k = st.chars.get(kid);
            let note = k.map(|k| if k.alive { format!("  born {}", k.born) } else { format!("  {} to {}", k.born, k.died.unwrap_or(st.year)) }).unwrap_or_default();
            pen.row(vec![t("  "), P::D(Ref::Person(kid)), dim(note)]);
        }
        if ch.children.len() > 24 { pen.row(vec![dim(format!("  ... and {} more", ch.children.len() - 24))]); }
    }
    if !ch.journal.is_empty() {
        pen.head("THEIR LIFE, AS YOU FOLLOWED IT (newest first)");
        for (y, _, text) in ch.journal.iter().rev().take(STORY) {
            let mut line = vec![Seg::dim(format!("{y:>5}  "))];
            pen.names.link(&text.replace("**", ""), Style::default().fg(TEXT), &mut pen.doors, &mut line);
            pen.lines.push(line);
        }
    }
    // Only a name with a regnal number or an epithet is rare enough to search the chronicle for.
    let full = crate::sheet::full_name(st, c);
    if full != ch.name { pen.story(events, Ref::Person(c), &[match ch.regnal.as_ref().filter(|r| !r.is_empty()) { Some(r) => format!("{} {r}", ch.name), None => full }], "IN THE CHRONICLE"); }
    if let Some(e) = st.explain(MindOf::Person(c)) { pen.mind("THEIR AMBITION, AND WHY", &e); }
    if let Some(e) = st.explain(MindOf::Hero(c)) { pen.mind("WHAT THEIR GUILD WOULD HAVE THEM DO", &e); }
    pen.head("THE SHEET");
    for l in crate::kit::markdown(&crate::sheet::sheet(st, c)) { pen.lines.push(l.spans.iter().map(|s| Seg::new(s.content.to_string(), s.style)).collect()); }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Names {
        let mut n = Names::default();
        n.add("Halhaven", Ref::Town(1));
        n.places.insert("Halhaven".into());
        n.add("Halhaven", Ref::Realm(7));
        n.add("Duchy of Halhaven", Ref::Realm(7));
        n.add("haven", Ref::Town(9)); // never added: a name begins with a capital
        n.add("Haven", Ref::Town(9));
        n.add("Garald I", Ref::Person(3));
        n.add("Garald", Ref::Person(4));
        n.add("House Lynfield", Ref::House(2));
        n.add("Edbury", Ref::Town(5));
        n.places.insert("Edbury".into());
        n.add("Edbury", Ref::Realm(6));
        n
    }

    fn found(text: &str) -> Vec<(String, Vec<Ref>)> { names().find(text).into_iter().map(|(s, e, c)| (text[s..e].to_string(), c)).collect() }

    /// Whole words only: "Lynhaven" holds no door to "Haven", and a possessive still opens.
    #[test]
    fn a_name_inside_a_longer_word_is_not_a_door() {
        assert!(found("The fleet of Lynhaven sails for the havens.").is_empty());
        assert_eq!(found("Haven's walls fall."), vec![("Haven".to_string(), vec![Ref::Town(9)])]);
    }

    /// The longest name wins: "Garald I of House Lynfield" is the first Garald and his house, not any Garald.
    #[test]
    fn the_longest_name_is_the_door() {
        assert_eq!(found("Garald I of House Lynfield is crowned."), vec![("Garald I".to_string(), vec![Ref::Person(3)]), ("House Lynfield".to_string(), vec![Ref::House(2)])]);
        assert_eq!(found("Then Garald wept."), vec![("Garald".to_string(), vec![Ref::Person(4)])]);
    }

    /// A realm's title in front, or behind, makes a place the realm; a bare place offers the town first.
    #[test]
    fn a_title_makes_a_place_the_realm() {
        assert_eq!(found("the Duchy of Halhaven musters"), vec![("Duchy of Halhaven".to_string(), vec![Ref::Realm(7)])]);
        assert_eq!(found("the Chiefdom of Halhaven musters"), vec![("Chiefdom of Halhaven".to_string(), vec![Ref::Realm(7)])]);
        assert_eq!(found("the Edbury Tribe pays 7 gold"), vec![("Edbury Tribe".to_string(), vec![Ref::Realm(6)])]);
        assert_eq!(found("the Battle of Halhaven"), vec![("Halhaven".to_string(), vec![Ref::Town(1), Ref::Realm(7)])]);
        assert!(names().mentions("the Chiefdom of Halhaven musters", Ref::Realm(7)));
        assert!(!names().mentions("the Battle of Halhaven", Ref::Realm(7)));
        assert!(names().mentions("the Battle of Halhaven", Ref::Town(1)));
    }

    /// Text between doors is kept, byte for byte, when a line is made into runs.
    #[test]
    fn linking_a_line_loses_no_text() {
        let text = "In year 3, Garald I of House Lynfield took Halhaven; the Edbury Tribe fled (ÿ).";
        let (mut doors, mut out) = (vec![], vec![]);
        names().link(text, Style::default(), &mut doors, &mut out);
        assert_eq!(out.iter().map(|s| s.text.as_str()).collect::<String>(), text);
        assert_eq!(doors.len(), 4);
        assert_eq!(out.iter().filter(|s| s.link.is_some()).count(), 4);
    }

    /// What a page reads as, line by line, without its styles.
    fn text_of(p: &Page) -> Vec<String> { p.lines.iter().map(|l| l.iter().map(|s| s.text.as_str()).collect::<String>()).collect() }

    /// A mind can be followed from the pages: a house's page tells its mind, a realm's page tells how its ruling
    /// house leans this year and opens that house, and a person's page tells why they hold their ambition and, for
    /// a living hero, what their guild would have them do. What is told is what `State::explain` says.
    #[test]
    fn the_pages_tell_the_minds_behind_them() {
        let (s, i) = world::engine::seed_state(3);
        let mut st = State::new_world(120, 68, s, i);
        st.run_years(150);
        let names = Names::build(&st);
        let k = (0..st.realms.len()).find(|&k| st.explain(MindOf::Realm(k)).is_some()).expect("no realm's house has a mind");
        let h = st.chars[st.realms[k].ruler].house;

        let realm = build(&st, &[], Ref::Realm(k), &[], &names);
        let lines = text_of(&realm);
        let year = st.explain(MindOf::Realm(k)).unwrap();
        let at = lines.iter().position(|l| l == "HOW ITS RULING HOUSE LEANS THIS YEAR").expect("the realm's page does not tell its mind");
        assert_eq!(lines[at + 1], year.summary);
        assert!(lines.iter().any(|l| l.contains(&year.leans)) && lines.iter().any(|l| l.contains(&year.sees)), "{lines:#?}");
        let door = lines.iter().position(|l| l.starts_with("The doctrine behind this, and how it has changed, is on the page of ")).expect("no way from the realm to its house's mind");
        assert!(realm.lines[door].iter().any(|s| s.link.is_some_and(|d| realm.doors[d] == vec![Ref::House(h)])), "the line names the house but does not open it");

        let house = build(&st, &[], Ref::House(h), &[], &names);
        let lines = text_of(&house);
        let doctrine = st.explain(MindOf::House(h)).unwrap();
        let at = lines.iter().position(|l| l == "ITS MIND").expect("the house's page does not tell its mind");
        assert_eq!(lines[at + 1], doctrine.summary);
        for part in [&doctrine.leans, &doctrine.learnt.join(" "), &doctrine.also.join(" ")] { assert!(lines.iter().any(|l| l.contains(part.as_str())), "the house's page does not say: {part}"); }
        assert!(lines.iter().any(|l| l.starts_with("What this is: A doctrine handed down the house's line.")));
        // a house with no mind says so instead of saying nothing
        if let Some(none) = st.houses.ids().find(|&x| st.houses[x].mind.is_none()) {
            assert!(text_of(&build(&st, &[], Ref::House(none), &[], &names)).iter().any(|l| l.starts_with("It has none yet")));
        }
        // a house that took its mind from another opens that house
        if let Some(cadet) = st.houses.ids().find(|&x| st.houses[x].mind.as_ref().is_some_and(|m| m.lineage != NONE)) {
            let from = st.houses[cadet].mind.as_ref().unwrap().lineage;
            let page = build(&st, &[], Ref::House(cadet), &[], &names);
            let line = text_of(&page).iter().position(|l| l.starts_with("The mind it was copied from is on the page of ")).expect("no way to the mind it came from");
            assert!(page.lines[line].iter().any(|s| s.link.is_some_and(|d| page.doors[d] == vec![Ref::House(from)])));
        }

        let c = (0..st.chars.len()).find(|&c| st.explain(MindOf::Person(c)).is_some()).expect("no one's ambition was chosen by a mind");
        let lines = text_of(&build(&st, &[], Ref::Person(c), &[], &names));
        let why = st.explain(MindOf::Person(c)).unwrap();
        let at = lines.iter().position(|l| l == "THEIR AMBITION, AND WHY").expect("the person's page does not tell why they hold their ambition");
        assert_eq!(lines[at + 1], why.summary);
        assert!(lines.iter().any(|l| l.contains(&why.why[0])), "{lines:#?}");
        assert!(lines.iter().any(|l| l.contains(&format!("Why that ambition: {}", why.summary))), "the sheet does not carry the reason");

        let hero = (0..st.chars.len()).find(|&c| st.explain(MindOf::Hero(c)).is_some()).expect("no living hero");
        let lines = text_of(&build(&st, &[], Ref::Person(hero), &[], &names));
        let counsel = st.explain(MindOf::Hero(hero)).unwrap();
        let at = lines.iter().position(|l| l == "WHAT THEIR GUILD WOULD HAVE THEM DO").expect("the hero's page does not tell their guild's counsel");
        assert_eq!(lines[at + 1], counsel.summary);
        assert!(lines.iter().any(|l| l.contains(&counsel.leans)));
        // someone who is no hero is told nothing of a guild
        let plain = (0..st.chars.len()).find(|&c| !st.chars[c].hero).unwrap();
        assert!(!text_of(&build(&st, &[], Ref::Person(plain), &[], &names)).iter().any(|l| l == "WHAT THEIR GUILD WOULD HAVE THEM DO"));
    }
}
