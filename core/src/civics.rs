//! Civilisation (civics.py): research by era, traditions, the trend of the times and each person's views on how
//! to be ruled, laws and agendas, the treasury with its levy, garrisons and regiments, rank decisions, government
//! reforms, confederations of tribes, reform movements and wars, and culture events.
//! (Merchants and priests as reform candidates join with professions, slice 5; sagas of heroes with slice 6.)

use crate::people::*;
use crate::state::State;
use crate::tables::*;

const RANKS: [&str; 5] = ["tribe", "chiefdom", "duchy", "kingdom", "empire"];

// Reform (rules 26, Design A): pressure gathers from grievance against a tyrant, money taken without consent,
// defeat and the burghers' anger, and fades by a twentieth a year (a half-life of about a reign); the great act
// when it reaches `REFORM_AT`, one year in five, and what they ask for is the rule that fits them best, a charter
// of liberties as a rule and a new form of rule only where it fits clearly better.
/// What reform pressure keeps of itself each year.
const REFORM_KEEP: f64 = 0.95;
/// The pressure at which the great move (was 3), in one year of `1 / REFORM_ROLL`.
pub const REFORM_AT: f64 = 4.0;
const REFORM_ROLL: f64 = 0.2;
/// Grievance: each point of the ruler's tyranny past `GRIEVANCE_FROM` adds this much a year.
const GRIEVANCE: f64 = 0.02;
const GRIEVANCE_FROM: f64 = 20.0;
/// A forced loan or a default, each.
pub const REFORM_FISCAL: f64 = 1.0;
/// A crisis surtax step.
pub const REFORM_SURTAX: f64 = 0.3;
/// A war lost (`war.rs` `end_war`).
pub const REFORM_WAR_LOST: f64 = 1.0;
/// A town lost to the enemy, burnt or taken (the losses `Realm.lost` counts).
pub const REFORM_TOWN_LOST: f64 = 0.3;
/// The burghers' anger: their mood below nought, per 20 points, weighed by their share against `BURGHERS_FULL`.
const REFORM_BURGHERS: f64 = 0.5;
const BURGHERS_FULL: f64 = 0.10;
/// How much the great weigh in choosing a reform (a merchant: the realm's burgher share against `BURGHERS_FULL`).
const GREAT_DUKE: f64 = 3.0;
const GREAT_LORD: f64 = 2.0;
const GREAT_PRIEST: f64 = 1.0;
/// A theocracy is asked for only where priests are this share of the great's weight.
const PRIESTS_SHARE: f64 = 0.2;
/// A new form of rule must fit the great better than the old by this much.
const REFORM_MARGIN: f64 = 0.05;
/// A charter is asked of a ruler this tyrannical, or of a crown above its first law.
const CHARTER_TYRANNY: f64 = 25.0;
/// Years before another charter, by reform or by a liberty faction.
pub const CHARTER_COOLDOWN: i64 = 30;
/// Years after a change of government before another new form may be asked for (charters may).
pub const NEW_RULE_SETTLE: i64 = 50;
/// A ruler who lost this many towns this reign gives way without a war.
const REFORM_YIELD_LOST: u32 = 3;

fn gov_ix(g: &str) -> usize { GOVS.iter().position(|x| *x == g).unwrap_or(0) }
fn gov_static(g: &str) -> &'static str { GOVS[gov_ix(g)] }

impl State {
    pub fn walls_cap(&self, k: usize) -> u32 {
        let cu = &self.cultures[self.realms[k].people];
        (cu.best("walls_cap", 1.0) + cu.traditions.iter().map(|&t| TRADITIONS[t].1.iter().filter(|x| x.0 == "walls").map(|x| x.1).sum::<f64>()).sum::<f64>()) as u32
    }

    fn research_year(&mut self) {
        let y = self.year;
        let mut pts = [0.0; 4];
        let mut lead = [NONE; 4];
        for k in 0..self.realms.len() {
            if !self.active(k) { continue; }
            let r = self.realms[k].ruler;
            let n = self.alive_towns_of(k).len();
            let (lore, mage) = (self.realms[k].council[4], self.realms[k].council[3]);
            let mut p = (n as f64).sqrt() + self.chars[r].attr(4, y) / 3.0
                + if lore != NONE { self.chars[lore].attr(5, y) / 4.0 } else { 0.0 }
                + if mage != NONE { self.tier(&self.chars[mage]).max(0) as f64 } else { 0.0 };
            if self.realms[k].agenda == "learning" { p *= 1.4; }
            let pe = self.realms[k].people;
            pts[pe] += p;
            if lead[pe] == NONE || n > self.alive_towns_of(lead[pe]).len() { lead[pe] = k; }
        }
        // what a people's natural philosophy has worked out feeds its learning (works.rs)
        for (pe, p) in pts.iter_mut().enumerate() { *p += self.science_points(pe); }
        let eras: Vec<usize> = self.cultures.iter().map(|c| c.era).collect();
        for ci in 0..4 {
            let cu = &self.cultures[ci];
            let mult = 1.0 + cu.total("research") + if cu.golden > y { 0.5 } else { 0.0 } - if cu.dark > y { 0.4 } else { 0.0 };
            let diffusion = 1.0 + 0.15 * eras.iter().filter(|&&e| e > cu.era).count() as f64;
            let cu = &mut self.cultures[ci];
            cu.progress += pts[ci] * mult * diffusion * 0.25;
            cu.culture_points += pts[ci] * 0.05;
            if cu.focus.is_none_or(|f| cu.innovations.contains(INNOVATIONS[f].name)) {
                let open: Vec<usize> = (0..INNOVATIONS.len()).filter(|&i| INNOVATIONS[i].era <= cu.era && !cu.innovations.contains(INNOVATIONS[i].name)).collect();
                if open.is_empty() { continue; }
                let agenda = if lead[ci] != NONE { self.realms[lead[ci]].agenda } else { "unity" };
                let want = match agenda { "conquest" => "military", "learning" | "faith" => "cultural", _ => "civic" };
                let pref: Vec<usize> = open.iter().copied().filter(|&i| INNOVATIONS[i].cat == want).collect();
                let pick = if pref.is_empty() { &open } else { &pref };
                let f = pick[self.rng.integers(0, pick.len() as i64) as usize];
                self.cultures[ci].focus = Some(f);
            }
            let cu = &mut self.cultures[ci];
            let f = cu.focus.unwrap();
            let cost = ERA_COST[INNOVATIONS[f].era];
            if cu.progress >= cost {
                cu.progress -= cost;
                let name = INNOVATIONS[f].name;
                cu.innovations.insert(name);
                cu.learned.push((name, y));
                cu.history.push((y, format!("discovers {name}")));
                cu.focus = None;
                let row: Vec<&str> = INNOVATIONS.iter().filter(|i| i.era == cu.era).map(|i| i.name).collect();
                let mut new_era = false;
                if cu.era < ERAS.len() - 1 && row.iter().filter(|n| cu.innovations.contains(*n)).count() as f64 >= 0.7 * row.len() as f64 {
                    cu.era += 1;
                    cu.history.push((y, format!("enters the {} era", ERAS[cu.era])));
                    cu.trend[4] -= 0.1;
                    new_era = true;
                }
                let era = cu.era;
                self.say("culture", format!("The {} learn {name}.", PEOPLES[ci]), true);
                if new_era { self.say("culture", format!("**A new era.** The {} enter the {} age.", PEOPLES[ci], ERAS[era]), false); }
            }
            let cu = &self.cultures[ci];
            if cu.culture_points >= 60.0 * (cu.traditions.len() + 1) as f64 && cu.traditions.len() < 5 {
                let avail: Vec<usize> = (0..TRADITIONS.len()).filter(|t| !cu.traditions.contains(t)).collect();
                let t = avail[self.rng.integers(0, avail.len() as i64) as usize];
                let cu = &mut self.cultures[ci];
                cu.culture_points = 0.0;
                cu.traditions.push(t);
                for a in 0..5 { cu.trend[a] += TRADITIONS[t].2[a]; }
                cu.history.push((y, format!("adopts the tradition {}", TRADITIONS[t].0)));
                self.say("culture", format!("The {} take up a new tradition: {}.", PEOPLES[ci], TRADITIONS[t].0), true);
            }
        }
    }

    /// What a person thinks governance should be: their culture's trend, their nature, their trade.
    pub fn views(&mut self, c: usize) -> [f64; 5] {
        if self.chars[c].view_noise.is_none() {
            let n = [0; 5].map(|_| self.rng.normal(0.0, 0.2));
            self.chars[c].view_noise = Some(n);
        }
        let cc = &self.chars[c];
        let mut v = self.cultures[cc.people].trend;
        let p = |t: &str| cc.has_trait(t) as u8 as f64;
        v[0] += 0.3 * p("ambitious") + 0.2 * p("cruel") - 0.3 * p("kind") - 0.2 * p("trusting");
        v[2] += 0.4 * p("zealous") - 0.4 * p("cynical");
        v[3] += 0.3 * p("greedy") - 0.2 * p("generous");
        v[4] += 0.2 * p("content") - 0.3 * p("ambitious") - 0.1 * p("diligent");
        v[1] += if cc.house != NONE && self.houses[cc.house].rulers > 0 { 0.3 } else { -0.1 };
        match cc.profession {
            Some("merchant") => { v[3] += 0.6; v[1] -= 0.4; }
            Some("priest") => v[2] += 0.6,
            _ => if cc.hero { v[4] -= 0.2 },
        }
        let n = cc.view_noise.unwrap();
        for a in 0..5 { v[a] = (v[a] + n[a]).clamp(-1.0, 1.0); }
        v
    }

    /// -1 (hates how they are ruled) to +1 (exactly as it should be).
    pub fn agreement(&mut self, c: usize, k: usize) -> f64 {
        let v = self.views(c);
        let mut g = GOV_VIEWS[gov_ix(self.realms[k].gov)];
        g[0] += 0.15 * (self.realms[k].crown_law as f64 - 1.0);
        1.0 - (0..5).map(|a| (v[a] - g[a]).abs()).sum::<f64>() / 5.0
    }

    fn trends_year(&mut self) {
        for ci in 0..4 {
            let ks: Vec<usize> = (0..self.realms.len()).filter(|&k| self.active(k) && self.realms[k].people == ci).collect();
            if ks.is_empty() { continue; }
            let tyr = ks.iter().map(|&k| self.chars[self.realms[k].ruler].tyranny).sum::<f64>() / ks.len() as f64;
            let wars = ks.iter().filter(|&&k| self.war[k].iter().any(|&w| w)).count() as f64 / ks.len() as f64;
            let merch = self.living.iter().map(|&i| &self.chars[i]).filter(|c| c.alive && c.people == ci && c.profession == Some("merchant")).count() as f64 / ks.len() as f64;
            let cu = &mut self.cultures[ci];
            cu.trend[0] += 0.006 * (wars - 0.4) - 0.003 * (tyr - 20.0) / 10.0;
            cu.trend[3] += 0.004 * (merch - 1.5);
            cu.trend[2] -= 0.002;               // (a calamity on their lands turns them to faith: slice 6)
            for a in 0..5 {
                cu.trend[a] += 0.04 * (CULTURE_VIEWS[ci][a] - cu.trend[a]);
                cu.trend[a] = cu.trend[a].clamp(-1.0, 1.0);
            }
        }
    }

    /// Taxes in, field armies fed, levy and garrisons, regiments kept, disbanded and raised (civics.armies_year).
    fn treasury_year(&mut self) {
        for k in 0..self.realms.len() {
            if !self.active(k) { continue; }
            let cu = &self.cultures[self.realms[k].people];
            let (wealth, levy_b, garrison_b) = (cu.total("wealth"), cu.total("levy"), cu.total("garrison"));
            let avail_all: Vec<&'static str> = INNOVATIONS.iter().filter(|i| cu.innovations.contains(i.name)).flat_map(|i| i.maa.iter().copied()).collect();
            let towns = self.alive_towns_of(k);
            let base: f64 = towns.iter().map(|&t| self.towns[t].income).sum();
            let year = self.year;
            let walls_cap = self.walls_cap(k);
            let at_war = self.war[k].iter().any(|&w| w);
            let pop: f64 = towns.iter().map(|&t| self.towns[t].pop).sum();
            let realm = &mut self.realms[k];
            let tax = match realm.gov { "tribal" => 0.015, "clan" => 0.025, "feudal" => 0.03, "republic" => 0.05, "theocracy" => 0.035, _ => 0.05 };
            realm.tax_now = (0.12 + (tax - 0.03) * 4.0 + 0.05 * (realm.crown_law as f64 - 1.0)) * if realm.tax_relief > year { 0.6 } else { 1.0 };
            let taxes = base * realm.tax_now * (1.0 - realm.corruption) * (1.0 + wealth) * (realm.tax_mult + realm.surtax) * realm.collect;
            realm.gold += taxes;
            self.books.push((k, "taxes", taxes, String::new(), NONE));
            // (hosts in the field are fed from here once warfare is ported)
            let levy = match realm.gov { "tribal" => 0.12, "clan" => 0.1, "feudal" => 0.08, "republic" => 0.05, "theocracy" => 0.07, _ => 0.06 };
            realm.levy = pop * (levy + levy_b) * crate::war::MUSTER;
            realm.garrison_bonus = garrison_b;
            let upkeep: f64 = realm.maa.iter().map(|&(m, n)| MAA[m].2 * n as f64).sum::<f64>() * 8.0;
            realm.gold -= upkeep;
            self.books.push((k, "army upkeep", -upkeep, String::new(), NONE));
            while realm.gold < -2.0 * (10.0f64).max(base * realm.tax_now) && !realm.maa.is_empty() {
                let j = (0..realm.maa.len()).max_by(|&a, &b| MAA[realm.maa[a].0].2.total_cmp(&MAA[realm.maa[b].0].2)).unwrap();
                realm.maa[j].1 -= 1;
                realm.gold += MAA[realm.maa[j].0].2 * 8.0;
                if realm.maa[j].1 == 0 { realm.maa.remove(j); }
            }
            // mounts and crystals from the realm's own land or its seat's market (rules 12)
            let has = |name: &str| realm.has_resource(name);
            let people = realm.people;
            let mut avail: Vec<&str> = avail_all.iter().map(|&m| if m == "culture" { CULTURE_UNIT[people] } else { m })
                .filter(|&m| (!CAVALRY.contains(&m) || has("horses") || has("war beasts")) && (m != "War Mages" || has("mana crystals"))
                        && (m != "Pack Riders" || has("war beasts") || has("horses"))).collect();
            let mage = realm.council[3];
            if avail.contains(&"War Mages") && (mage == NONE || self.tier(&self.chars[mage]) < 3) { avail.retain(|&m| m != "War Mages"); }
            let realm = &self.realms[k];
            let kept: f64 = realm.maa.iter().map(|&(m, n)| MAA[m].2 * n as f64).sum();
            let need = at_war || realm.agenda == "conquest" || realm.expansionist;
            if !avail.is_empty() && realm.gold > 120.0 + 4.0 * kept && (need || self.rng.random() < 0.2) {
                let mut best = (f64::MIN, 0usize);
                for &m in &avail {
                    let j = MAA.iter().position(|x| x.0 == m).unwrap();
                    let s = MAA[j].1 / MAA[j].2 + self.rng.random() * 0.3;
                    if s > best.0 { best = (s, j); }
                }
                let realm = &mut self.realms[k];
                match realm.maa.iter_mut().find(|x| x.0 == best.1) { Some(x) => x.1 += 1, None => realm.maa.push((best.1, 1)) }
                realm.gold -= MAA[best.1].2 * 40.0;
                self.books.push((k, "regiments", -MAA[best.1].2 * 40.0, format!("raises a regiment of {}", MAA[best.1].0), NONE));
            }
            let realm = &mut self.realms[k];
            let maa_power: f64 = realm.maa.iter().map(|&(m, n)| MAA[m].1 * n as f64 * crate::war::REGIMENT).sum();
            realm.army_power = realm.levy + maa_power;
            realm.battle_mult *= 1.0 + (maa_power / realm.levy.max(1.0)).min(2.0);
            let gb = realm.garrison_bonus;
            for &t in &towns {
                let s = &mut self.towns[t];
                s.walls = s.walls.min(walls_cap);
                s.garrison = s.pop * (0.02 + gb) * (1.0 + 0.2 * s.walls as f64);
            }
        }
    }

    fn laws_year(&mut self) {
        let y = self.year;
        for k in 0..self.realms.len() {
            if !self.active(k) { continue; }
            let r = self.realms[k].ruler;
            let ci = self.realms[k].people;
            if self.realms[k].agenda_for != r {
                self.realms[k].agenda_for = r;
                let rc = &self.chars[r];
                let p = |t: &str| rc.has_trait(t) as u8 as f64;
                let eth = ETHOS[ci];
                let w = [("conquest", 1.0 + 2.0 * p("ambitious") + 2.0 * p("wrathful") + (eth == "Bellicose") as u8 as f64),
                         ("building", 1.0 + 2.0 * p("diligent") + (eth == "Stoic") as u8 as f64),
                         ("faith", 1.0 + 3.0 * p("zealous") + (eth == "Spiritual") as u8 as f64),
                         ("learning", 1.0 + rc.attr(4, y) / 5.0),
                         ("trade", 1.0 + 2.0 * p("greedy") + (eth == "Courtly") as u8 as f64),
                         ("unity", 1.0 + 2.0 * p("kind") + 2.0 * p("calm"))];
                let (zealous, greedy) = (rc.has_trait("zealous"), rc.has_trait("greedy"));
                let ws: Vec<f64> = w.iter().map(|x| x.1).collect();
                let agenda = w[self.rng.weighted(&ws)].0;
                let realm = &mut self.realms[k];
                realm.agenda = agenda;
                realm.expansionist = agenda == "conquest";
                realm.tolerant = !zealous;
                realm.trade_protectionist = greedy && agenda != "trade";
            }
            let cap = self.cultures[ci].best("crown", 1.0) as u32;
            let v = self.views(r);
            if self.realms[k].crown_law < cap && self.chars[r].legitimacy.unwrap_or(0.0) >= 60.0 && v[0] > 0.2 && self.rng.random() < 0.05 {
                self.realms[k].crown_law += 1;
                let text = format!("{} raises the crown's authority in {} (level {}).", self.who(r), self.realms[k].name, self.realms[k].crown_law);
                self.say("politics", text, true);
                self.tyrant_act(r, crate::governance::ACT_CROWN_LAW, "raising the crown over the great");
            }
            let realm = &mut self.realms[k];
            realm.aggr *= if realm.expansionist { 1.4 } else { 0.8 };
            match realm.agenda {
                "building" => { for t in self.alive_towns_of(k).into_iter().take(5) { self.towns[t].wealth += 3.0; } }
                "trade" => { for t in self.alive_towns_of(k) { if self.towns[t].port { self.towns[t].wealth += 2.0; } } }
                _ => {}
            }
        }
    }

    pub fn change_gov(&mut self, k: usize, gov: &str, why: &str) {
        let old = self.realms[k].gov;
        let gov = gov_static(gov);
        self.realms[k].gov = gov;
        // a new order settles before another is sought (rules 26)
        let settle = self.year + NEW_RULE_SETTLE;
        self.realms[k].set_cooldown("new rule", settle);
        match gov { "clan" => self.realms[k].law = "seniority", "feudal" => self.realms[k].law = "primogeniture",
                    "republic" | "theocracy" | "administrative" => self.realms[k].law = "elective", _ => {} }
        let place = if self.realms[k].place.is_empty() { self.realms[k].short.clone() } else { self.realms[k].place.clone() };
        if gov == "republic" || gov == "theocracy" {
            self.realms[k].name = crate::titles::style_for(self.realms[k].people, gov, self.realms[k].rank, &place);
        }
        let tail = if gov == "republic" || gov == "theocracy" { format!(", and the realm is {} now", self.realms[k].name) } else { String::new() };
        self.say("politics", format!("**A new order.** {why}: {old} rule gives way to {gov} rule{tail}."), false);
    }

    fn decisions_year(&mut self) {
        let mut held = vec![0u32; self.realms.len()];
        for kd in self.ktitles.values() { if kd.ctrl != NONE { held[kd.ctrl] += 1; } }
        let mut duch = vec![0u32; self.realms.len()];
        for d in self.duchies.values() { if d.ctrl != NONE { duch[d.ctrl] += 1; } }
        let y = self.year;
        for k in 0..self.realms.len() {
            if !self.active(k) { continue; }
            let r = self.realms[k].ruler;
            let ci = self.realms[k].people;
            let era = self.cultures[ci].era;
            let n = self.alive_towns_of(k).len();
            let cap = self.capital_of(k);
            let place = if !self.realms[k].place.is_empty() { self.realms[k].place.clone() } else if cap != NONE { self.towns[cap].name.clone() } else { self.realms[k].short.clone() };
            let rank = RANKS.iter().position(|x| *x == self.realms[k].rank).unwrap_or(2);
            let fem = self.chars[r].female;
            // the ruler's new title, named in the line where it changes (rules 22); a republic or a see keeps its own
            let now = crate::titles::ruler_title(ci, self.realms[k].gov, self.realms[k].rank, fem);
            let then = |rank: &str| { let t = crate::titles::ruler_title(ci, self.realms[k].gov, rank, fem); if t == now { None } else { Some(t) } };
            let want: Option<(&'static str, String, f64)> =
                if rank == 0 && n >= 5 { Some(("chiefdom", match then("chiefdom") { Some(t) => format!("unites the clans around {place} and is hailed {t}"), None => format!("unites the clans around {place}") }, 0.0)) }
                else if rank == 1 && duch[k] >= 2 && n >= 12 && era >= 1 { Some(("duchy", match then("duchy") { Some(t) => format!("takes the title of {t}"), None => "raises the realm to a duchy".into() }, 80.0)) }
                else if rank == 2 && held[k] >= 1 && era >= 1 && n >= 25 { Some(("kingdom", match then("kingdom") { Some(t) => format!("is crowned and anointed {t}"), None => "is crowned and anointed".into() }, 200.0)) }
                else if rank == 3 && held[k] >= 3 && era >= 2 && n >= 70 { Some(("empire", match then("empire") { Some(t) => format!("proclaims an empire and takes the title of {t}"), None => "proclaims an empire".into() }, 500.0)) }
                else { None };
            if let Some((new, what, cost)) = want {
                if self.realms[k].gold >= cost && self.rng.random() < 0.3 {
                    self.realms[k].gold -= cost;
                    self.books.push((k, "decisions", -cost, what.clone(), NONE));
                    let old = self.realms[k].name.clone();
                    // named by the title they held before the rise: the line tells the new one
                    let who = self.who(r);
                    self.realms[k].rank = new;
                    self.realms[k].place = place.clone();
                    self.realms[k].name = crate::titles::style_for(ci, self.realms[k].gov, new, &place);
                    let b = if new == "kingdom" || new == "empire" { "**" } else { "" };
                    let text = format!("{b}{who} {what}: {old} {} {}.{b}", crate::prose::agree(&old, "becomes", "become"), self.realms[k].name);
                    self.say("politics", text, new == "chiefdom");
                    self.chars[r].renown += 50.0 * (RANKS.iter().position(|x| *x == new).unwrap() + 1) as f64;
                }
            }
            let g = self.realms[k].gov;
            let rank = RANKS.iter().position(|x| *x == self.realms[k].rank).unwrap_or(2);
            let mut nxt = None;
            if g == "tribal" && self.cultures[ci].has("feudal") && rank >= 2 {
                nxt = Some(if ci == 2 || ci == 3 { "clan" } else { "feudal" });
            } else if (g == "feudal" || g == "clan") && self.cultures[ci].has("admin") && self.chars[r].attr(2, y) >= 10.0 && self.rng.random() < 0.3 {
                nxt = Some("administrative");
            }
            if let Some(nx) = nxt {
                if self.rng.random() < 0.1 {
                    let why = format!("{} reforms the rule of {}", self.who(r), self.realms[k].name);
                    self.change_gov(k, nx, &why);
                }
            }
            self.confederate(k, r);
        }
    }

    /// Tribes of one people at peace, bound by marriage or friendship, may join under the stronger chief.
    fn confederate(&mut self, k: usize, r: usize) {
        if !matches!(self.realms[k].rank, "tribe" | "chiefdom") || self.rng.random() > 0.05 { return; }
        let mine = self.alive_towns_of(k).len();
        for o in 0..self.realms.len() {
            if o == k || self.realms[o].extinct || self.realms[o].people != self.realms[k].people || !matches!(self.realms[o].rank, "tribe" | "chiefdom") { continue; }
            if self.war[k][o] || self.realms[o].ruler == NONE { continue; }
            let theirs = self.alive_towns_of(o).len();
            if theirs >= mine || (self.relation[k][o] < 20.0 && !self.realms[k].allies.contains(&o)) { continue; }
            let orul = self.realms[o].ruler;
            if self.chars[orul].has_trait("ambitious") && self.rng.random() < 0.7 { continue; }
            if self.realms[k].people == 3 && (self.relation[k][o] < 60.0 || self.rng.random() > 0.2) { continue; }
            let oname = self.realms[o].name.clone();
            let orn = self.chars[orul].name.clone();
            self.absorb(k, o);
            let text = format!("The chief of {oname}, {orn}, swears to {}; the two peoples are one now under {}.", self.who(r), self.realms[k].name);
            self.say("politics", text, false);
            return;
        }
    }

    /// The realm's burghers: their share of its people, and their mood weighed by how many they are in each town.
    pub fn burghers_of(&self, k: usize) -> (f64, f64) {
        let (mut pop, mut bur, mut mood) = (0.0, 0.0, 0.0);
        for t in self.alive_towns_of(k) {
            let s = &self.towns[t];
            pop += s.pop;
            bur += s.pop * s.burghers;
            mood += s.pop * s.burghers * s.mood_b;
        }
        (if pop > 0.0 { bur / pop } else { 0.0 }, if bur > 0.0 { mood / bur } else { 0.0 })
    }

    /// The tyranny the great hold against a ruler: none against the dead or the undead (a lich's 100 is what it is).
    fn grievance_of(&self, r: usize) -> f64 {
        if r == NONE || !self.chars[r].alive || self.chars[r].undead { 0.0 } else { self.chars[r].tyranny }
    }

    /// What the great would have instead (rules 26, Design A): the form of rule that best fits their views, each
    /// weighed by their standing (a duke 3, a lord or councillor 2, a merchant by the realm's burgher share against
    /// a tenth, a priest 1), views pushed by the ruler's tyranny against authority, and against the ruling line for
    /// houses that never ruled. A new form must fit better by `REFORM_MARGIN`, and may come only `NEW_RULE_SETTLE`
    /// years after the last change of government; failing one, a charter if the ruler is a tyrant or the crown sits
    /// above its first law, and the last charter is `CHARTER_COOLDOWN` years past; failing that, nothing.
    fn reform_target(&self, k: usize, great: &[usize], views: &[[f64; 5]], tyr: f64, burghers: f64) -> Option<&'static str> {
        let y = self.year;
        let realm = &self.realms[k];
        let mut now = GOV_VIEWS[gov_ix(realm.gov)];
        now[0] += 0.15 * (realm.crown_law as f64 - 1.0);
        let forms = [now, GOV_VIEWS[gov_ix("republic")], GOV_VIEWS[gov_ix("theocracy")]];
        let (mut fit, mut weight, mut priests) = ([0.0; 3], 0.0, 0.0);
        for (&c, v) in great.iter().zip(views) {
            let cc = &self.chars[c];
            let w = if !cc.duchies.is_empty() { GREAT_DUKE } else if !cc.lordships.is_empty() || realm.council.contains(&c) { GREAT_LORD }
                    else if cc.profession == Some("merchant") { burghers / BURGHERS_FULL } else { priests += GREAT_PRIEST; GREAT_PRIEST };
            weight += w;
            let mut u = *v;
            u[0] = (u[0] - 0.01 * tyr).clamp(-1.0, 1.0);
            if cc.house == NONE || self.houses[cc.house].rulers == 0 { u[1] = (u[1] - 0.005 * tyr).clamp(-1.0, 1.0); }
            for (f, g) in fit.iter_mut().zip(&forms) { *f += w * (1.0 - (0..5).map(|a| (u[a] - g[a]).abs()).sum::<f64>() / 5.0); }
        }
        if weight <= 0.0 { return None; }
        let fit = fit.map(|f| f / weight);
        let cu = &self.cultures[realm.people];
        let settled = y >= realm.cooldown("new rule");
        let towns = self.alive_towns_of(k);
        let ports = towns.iter().filter(|&&t| self.towns[t].port).count() as f64 / towns.len().max(1) as f64;
        let mut best: Option<(&'static str, f64)> = None;
        if settled && cu.has("republic") && realm.gov != "republic" && matches!(realm.rank, "duchy" | "kingdom") && (ports >= 0.3 || burghers >= BURGHERS_FULL) {
            best = Some(("republic", fit[1]));
        }
        if settled && cu.has("theocracy") && realm.gov != "theocracy" && priests / weight >= PRIESTS_SHARE && best.is_none_or(|b| fit[2] > b.1) {
            best = Some(("theocracy", fit[2]));
        }
        if let Some((form, f)) = best { if f > fit[0] + REFORM_MARGIN { return Some(form); } }
        if (tyr >= CHARTER_TYRANNY || realm.crown_law > 1) && y >= realm.cooldown("charter") { return Some("charter"); }
        None
    }

    fn reform_year(&mut self) {
        let y = self.year;
        for k in 0..self.realms.len() {
            if !self.active(k) { continue; }
            let r = self.realms[k].ruler;
            let council = self.realms[k].council;
            let great: Vec<usize> = self.living.iter().map(|&i| &self.chars[i]).filter(|c| c.alive && c.realm == k && c.adult(y)
                && (!c.duchies.is_empty() || !c.lordships.is_empty() || matches!(c.profession, Some("merchant") | Some("priest")) || council.contains(&c.id)))
                .map(|c| c.id).collect();
            if great.len() < 3 { continue; }
            let mut agree = 0.0;
            let mut views = Vec::with_capacity(great.len());
            for &c in &great {
                agree += self.agreement(c, k);
                views.push(self.views(c));
            }
            agree /= great.len() as f64;
            self.realms[k].agreement = agree;
            // the year's pressure (rules 26): grievance against a tyrant, the burghers' anger, and for a realm past
            // tribal custom how far the great are from the rule they live under; money taken, wars and towns lost
            // were added where they happened (`REFORM_FISCAL` and the rest)
            let tyr = self.grievance_of(r);
            let (burghers, mood_b) = self.burghers_of(k);
            let tribal = self.realms[k].gov == "tribal";
            let input = GRIEVANCE * (tyr - GRIEVANCE_FROM).max(0.0) + REFORM_BURGHERS * (burghers / BURGHERS_FULL) * (-mood_b).max(0.0) / 20.0
                + if tribal { 0.0 } else { 0.5 * (0.45 - agree) };
            self.realms[k].reform = (REFORM_KEEP * self.realms[k].reform + input).max(0.0);
            // tribal custom has no charter to grant and no new form to take
            if tribal || self.realms[k].reform < REFORM_AT || self.rng.random() > REFORM_ROLL { continue; }
            let Some(target) = self.reform_target(k, &great, &views, tyr, burghers) else { self.realms[k].reform *= 0.5; continue };
            self.realms[k].reform = 0.0;
            let want = if target == "charter" { "a charter of liberties".to_string() } else { format!("{target} rule") };
            let lost = self.realms[k].lost;
            let rc = &self.chars[r];
            let legit = rc.legitimacy.unwrap_or(50.0);
            // a ruler beaten abroad gives way at home as one too weak or too gentle to fight does
            let yields = legit < 40.0 || rc.has_trait("content") || rc.has_trait("kind") || lost >= REFORM_YIELD_LOST;
            if !yields {
                let chance = (0.35 + 0.3 * (1.0 - legit / 100.0) + 0.03 * lost.min(10) as f64).min(0.8);
                let win = self.rng.random() < chance;
                for t in self.alive_towns_of(k) { let f = 1.0 - self.rng.uniform(0.02, 0.08); self.towns[t].pop *= f; }
                let how = if !win { "crushes them" } else if target == "charter" { "is beaten" } else { "falls" };
                let text = format!("**A reform war.** The great of {} rise for {want}; {} {how}.", self.realms[k].name, self.who(r));
                self.say("politics", text, false);
                if !win { self.add_tyranny(r, 5.0, "crushing the reformers"); continue; }
                if target == "charter" { self.grant_charter(k, r, "is made to bind the crown"); continue; }
                let cands: Vec<usize> = self.pool_of(k).into_iter().filter(|&c| c != r).collect();
                if self.come_for(r, k, true) == crate::fates::Fate::Dies { self.kill_by(r, "was overthrown by the reformers".into(), true, NONE); }
                self.end_reign(k, "overthrown by reformers");
                let why = format!("The reformers of {} remake the realm", self.realms[k].name);
                self.change_gov(k, target, &why);
                if !cands.is_empty() {
                    let mut best = (f64::MIN, NONE);
                    for c in cands { let s = self.claim_of(c); if s > best.0 { best = (s, c); } }
                    self.crown(k, best.1, "raised up when the line failed");
                }
                continue;
            }
            if target == "charter" {
                let how = format!("yields to the reformers of {} and binds the crown", self.realms[k].name);
                self.grant_charter(k, r, &how);
            } else {
                let why = format!("{} yields to the reformers of {}", self.who(r), self.realms[k].name);
                self.change_gov(k, target, &why);
            }
        }
    }

    fn culture_events(&mut self) {
        let y = self.year;
        for ci in 0..4 {
            let ks: Vec<usize> = (0..self.realms.len()).filter(|&k| self.active(k) && self.realms[k].people == ci).collect();
            if ks.is_empty() { continue; }
            let roll = self.rng.random();
            let k = *ks.iter().max_by_key(|&&k| self.alive_towns_of(k).len()).unwrap();
            let cap = self.capital_of(k);
            if cap == NONE { continue; }
            let at_war = self.war[k].iter().any(|&w| w);
            let cname = self.towns[cap].name.clone();
            if roll < 0.006 && self.cultures[ci].golden < y && !at_war {
                self.cultures[ci].golden = y + self.rng.integers(20, 50);
                self.cultures[ci].history.push((y, "a golden age begins".into()));
                self.say("culture", format!("**A golden age.** The {} flourish: songs, scholars and new ideas pour out of {cname}.", PEOPLES[ci]), false);
            } else if roll < 0.010 && self.cultures[ci].dark < y && (at_war || y - self.last_plague < 5) {
                self.cultures[ci].dark = y + self.rng.integers(15, 40);
                self.cultures[ci].history.push((y, "a dark age begins".into()));
                self.say("culture", format!("**A dark age.** War and pestilence close the schools of the {}; much is forgotten.", PEOPLES[ci]), false);
            } else if roll < 0.016 && self.realms[k].gold > 300.0 {
                let name = GREAT_WORKS[self.rng.integers(0, GREAT_WORKS.len() as i64) as usize].replace("{}", &cname);
                if !self.realms[k].great_works.contains(&name) {
                    self.realms[k].gold -= 300.0;
                    self.books.push((k, "great works", -300.0, format!("builds {name}"), NONE));
                    self.realms[k].great_works.push(name.clone());
                    self.towns[cap].wealth += 100.0;
                    let r = self.realms[k].ruler;
                    let l = self.chars[r].legitimacy.unwrap_or(50.0);
                    self.chars[r].legitimacy = Some((l + 10.0).min(100.0));
                    let text = format!("**A great work.** {} completes {name}.", self.who(r));
                    self.say("culture", text, false);
                }
            } else if roll < 0.022 {
                // (the saga of a great hero: slice 6)
            } else if roll < 0.026 {
                let d = if self.rng.random() < 0.5 { -0.2 } else { 0.2 };
                self.cultures[ci].trend[4] += d;
                let what = if self.cultures[ci].trend[4] < 0.0 { "a movement of new thinkers" } else { "a return to the old ways" };
                self.cultures[ci].history.push((y, what.into()));
                self.say("culture", format!("Among the {}, {what} takes hold.", PEOPLES[ci]), true);
            }
        }
    }

    pub fn civics_year(&mut self) {
        self.research_year();
        self.trends_year();
        self.laws_year();
        self.treasury_year();
        self.decisions_year();
        self.reform_year();
        self.culture_events();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(seed: u64, years: i64) -> State {
        let (s, i) = crate::engine::seed_state(seed);
        let mut st = State::new_world(240, 135, s, i);
        st.run_years(years);
        st
    }

    /// The great of a realm, as `reform_year` counts them.
    fn great_of(st: &State, k: usize) -> Vec<usize> {
        let (y, council) = (st.year, st.realms[k].council);
        st.living.iter().map(|&i| &st.chars[i]).filter(|c| c.alive && c.realm == k && c.adult(y)
            && (!c.duchies.is_empty() || !c.lordships.is_empty() || matches!(c.profession, Some("merchant") | Some("priest")) || council.contains(&c.id)))
            .map(|c| c.id).collect()
    }

    /// A world and a standing realm with a living grown ruler and at least three of the great, searched over seeds.
    fn realm_with_great() -> (State, usize) {
        (1..=12).find_map(|seed| {
            let st = world(seed, 60);
            let y = st.year;
            let k = (0..st.realms.len()).find(|&k| st.active(k) && great_of(&st, k).len() >= 4 && {
                let r = &st.chars[st.realms[k].ruler];
                r.alive && !r.undead && r.adult(y)
            })?;
            Some((st, k))
        }).expect("a realm with four of the great in twelve worlds")
    }

    fn set_traits(st: &mut State, c: usize, add: &[&str], drop: &[&str]) {
        let ix = |t: &str| PERSONALITY.iter().position(|p| *p == t).unwrap();
        st.chars[c].personality.retain(|p| !drop.iter().chain(add).any(|t| ix(t) == *p));
        for t in add { st.chars[c].personality.push(ix(t)); }
    }

    /// Run the great's year until this realm's great act (pressure held at 10 before each year): the log since.
    fn until_they_act(st: &mut State, k: usize) -> Vec<String> {
        let n0 = st.log.len();
        for _ in 0..200 {
            st.realms[k].reform = 10.0;
            st.reform_year();
            if st.realms[k].reform == 0.0 { return st.log[n0..].iter().map(|e| e.2.clone()).collect(); }
        }
        panic!("the great of {} never acted in 200 years at pressure 10", st.realms[k].name);
    }

    /// The best fit: priests who think as a theocracy should be ruled ask for one, unless the realm changed its rule
    /// within 50 years; a new form must fit better by 0.05; failing a new form, a charter if the crown sits above its
    /// first law or the ruler is a tyrant, and not again within 30 years of the last; merchants ask for a republic
    /// only where the gate is open.
    #[test]
    fn reform_target_best_fit() {
        let (mut st, k) = realm_with_great();
        let y = st.year;
        let council = st.realms[k].council;
        let plain: Vec<usize> = st.living.iter().copied().filter(|&c| st.chars[c].alive && st.chars[c].duchies.is_empty()
            && st.chars[c].lordships.is_empty() && !council.contains(&c)).take(4).collect();
        assert_eq!(plain.len(), 4);
        // of the ruling house, so a tyrant's weight on the views falls only on their view of authority: the margins
        // below are worked for that (a great of no ruling house also leans from hereditary rule, by half as much, and
        // which of the two the world's first four plain people were used to decide this test)
        let rh = st.chars[st.realms[k].ruler].house;
        assert_ne!(rh, NONE, "the realm's ruler has no house");
        for &c in &plain { st.chars[c].profession = Some("priest"); st.chars[c].house = rh; }
        let pe = st.realms[k].people;
        for flag in ["theocracy", "republic"] {
            let name = INNOVATIONS.iter().find(|i| i.flags.contains(&flag)).unwrap().name;
            st.cultures[pe].innovations.insert(name);
        }
        st.realms[k].gov = "feudal";
        st.realms[k].rank = "kingdom";
        st.realms[k].crown_law = 1;
        st.realms[k].ultimatum_cooldown.clear();
        let feudal = GOV_VIEWS[gov_ix("feudal")];
        let theo = GOV_VIEWS[gov_ix("theocracy")];
        let between = |t: f64| [0, 1, 2, 3, 4].map(|a| feudal[a] + t * (theo[a] - feudal[a]));
        let ask = |st: &State, v: [f64; 5], tyr: f64| st.reform_target(k, &plain, &vec![v; plain.len()], tyr, 0.06);
        assert_eq!(ask(&st, theo, 0.0), Some("theocracy"));
        // on the line from feudal to theocracy views the theocracy's lead is 0.44 (2t - 1): 0.035 at t = 0.54, 0.088 at 0.6
        assert_eq!(ask(&st, between(0.6), 0.0), Some("theocracy"));
        assert_eq!(ask(&st, between(0.54), 0.0), None, "inside the margin, and no cause for a charter");
        assert_eq!(ask(&st, between(0.54), 30.0), Some("charter"), "inside the margin, a tyrant: a charter");
        st.realms[k].set_cooldown("new rule", y + 10);
        assert_eq!(ask(&st, theo, 0.0), None, "a realm that changed its rule lately takes no new one");
        st.realms[k].crown_law = 2;
        assert_eq!(ask(&st, theo, 0.0), Some("charter"));
        st.realms[k].set_cooldown("charter", y + 1);
        assert_eq!(ask(&st, theo, 0.0), None, "a charter was granted within 30 years");
        st.realms[k].ultimatum_cooldown.clear();
        // merchants of republican views: a republic where Guild Charters, the rank and ports or burghers allow it
        for &c in &plain { st.chars[c].profession = Some("merchant"); }
        let rep = GOV_VIEWS[gov_ix("republic")];
        let merchants = |st: &State, burghers: f64| st.reform_target(k, &plain, &vec![rep; plain.len()], 0.0, burghers);
        let ports = { let t = st.alive_towns_of(k); t.iter().filter(|&&t| st.towns[t].port).count() as f64 / t.len().max(1) as f64 };
        assert_eq!(merchants(&st, 0.12), Some("republic"));
        assert_eq!(merchants(&st, 0.06), if ports >= 0.3 { Some("republic") } else { Some("charter") });
        st.realms[k].rank = "chiefdom";
        assert_eq!(merchants(&st, 0.12), Some("charter"), "a chiefdom is no republic");
    }

    /// A realm under pressure whose ruler gives way takes its best fit, here a charter: the crown comes down a law,
    /// the ruler 35 of tyranny, and the chronicle tells it; a liberty faction then waits out the same cooldown.
    #[test]
    fn a_realm_under_pressure_reforms_to_its_best_fit() {
        let (mut st, k) = realm_with_great();
        let r = st.realms[k].ruler;
        st.realms[k].gov = "feudal";
        st.realms[k].crown_law = 2;
        st.realms[k].ultimatum_cooldown.clear();
        st.realms[k].set_cooldown("new rule", st.year + 1000);
        set_traits(&mut st, r, &["kind"], &["content"]);
        st.chars[r].tyranny = 60.0;
        let told = until_they_act(&mut st, k);
        let charter: Vec<&String> = told.iter().filter(|t| t.contains("a charter of liberties for the great of")).collect();
        assert_eq!(charter.len(), 1, "{told:?}");
        assert!(charter[0].contains("yields to the reformers"), "{}", charter[0]);
        assert!(!told.iter().any(|t| t.contains("**A reform war.**") && t.contains(&st.realms[k].name)));
        assert_eq!(st.realms[k].crown_law, 1);
        assert_eq!(st.chars[r].tyranny, 25.0);
        assert!(st.realms[k].cooldown("charter") >= st.year + CHARTER_COOLDOWN);
        assert_eq!(st.realms[k].gov, "feudal");
    }

    /// Tribal custom grants no charter and takes no new form, whatever the pressure and however tyrannical the chief.
    #[test]
    fn a_tribal_realm_takes_no_charter() {
        let (mut st, k) = realm_with_great();
        let r = st.realms[k].ruler;
        st.realms[k].gov = "tribal";
        st.realms[k].crown_law = 3;
        st.chars[r].tyranny = 80.0;
        let n0 = st.log.len();
        for _ in 0..60 {
            st.realms[k].reform = 10.0;
            st.reform_year();
            assert!(st.realms[k].reform > 9.0, "a tribal realm's pressure was spent: {}", st.realms[k].reform);
        }
        let name = st.realms[k].name.clone();
        assert!(!st.log[n0..].iter().any(|e| e.2.contains(&name) && (e.2.contains("charter") || e.2.contains("reform war") || e.2.contains("new order"))));
        assert_eq!((st.realms[k].crown_law, st.realms[k].gov), (3, "tribal"));
    }

    /// A ruler who will not yield (no gentle temper, legitimacy high, no towns lost) fights the reformers; beaten, they
    /// grant the charter and keep the throne; winning, they gain 5 of tyranny.
    #[test]
    fn a_reform_can_bring_a_reform_war() {
        let (mut st, k) = realm_with_great();
        let r = st.realms[k].ruler;
        st.realms[k].gov = "feudal";
        st.realms[k].crown_law = 2;
        st.realms[k].lost = 0;
        st.realms[k].ultimatum_cooldown.clear();
        st.realms[k].set_cooldown("new rule", st.year + 1000);
        set_traits(&mut st, r, &[], &["kind", "content"]);
        st.chars[r].legitimacy = Some(80.0);
        st.chars[r].tyranny = 50.0;
        let pop0: f64 = st.alive_towns_of(k).iter().map(|&t| st.towns[t].pop).sum();
        let told = until_they_act(&mut st, k);
        let name = st.realms[k].name.clone();
        let war: Vec<&String> = told.iter().filter(|t| t.contains("**A reform war.**") && t.contains(&name)).collect();
        assert_eq!(war.len(), 1, "{told:?}");
        assert!(war[0].contains("rise for a charter of liberties"), "{}", war[0]);
        let pop1: f64 = st.alive_towns_of(k).iter().map(|&t| st.towns[t].pop).sum();
        assert!(pop1 < pop0);
        assert_eq!(st.realms[k].ruler, r, "a charter war never costs the ruler the throne");
        if war[0].contains("is beaten") {
            assert!(told.iter().any(|t| t.contains("is made to bind the crown: a charter of liberties")));
            assert_eq!(st.realms[k].crown_law, 1);
        } else {
            assert!(war[0].contains("crushes them"));
            assert_eq!(st.realms[k].crown_law, 2);
        }
    }

    /// The year's inputs: a tyrant past 20 adds 0.02 a point, tribal realms take no misfit, and pressure keeps 95%.
    #[test]
    fn pressure_keeps_and_gathers() {
        let (mut st, k) = realm_with_great();
        let r = st.realms[k].ruler;
        st.realms[k].gov = "tribal";
        st.realms[k].reform = 2.0;
        st.chars[r].tyranny = 60.0;
        let (b, mood) = st.burghers_of(k);
        st.reform_year();
        let burghers = 0.5 * (b / 0.10) * (-mood).max(0.0) / 20.0;
        assert!((st.realms[k].reform - (0.95 * 2.0 + 0.02 * 40.0 + burghers)).abs() < 1e-9, "{}", st.realms[k].reform);
    }
}
