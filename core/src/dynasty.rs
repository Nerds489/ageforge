//! The year at court (dynasty.py): deaths and births, marriages and alliances, regencies, plots, and succession
//! by each realm's law, with epithets for the reigns that end and wars for contested thrones.
//! (Heroes join the pools with slice 6; partition of tribal lands with titles, slice 4.)

use crate::people::*;
use crate::state::State;
use crate::tables::*;

/// How much less likely each child already born, by any husband, makes the next (`births`). 0.92 since rules 13, when
/// more marriages were cut short by a death and none was made again; remarriage (rules 23) left children per married
/// woman inside rules 20's spread at 0.92, and 0.9 put it below (`PORT.md`).
pub const PARITY: f64 = 0.92;
/// A widower's yearly odds of wedding again against one never wed, while no older than a woman's fertile years; they
/// fall to nought at four fifths of the lifespan. Widowers remarried more often and sooner than widows (Schofield and
/// Wrigley 1981): as readily as the never wed, here.
pub const WIDOWER: f64 = 1.0;
/// A widow's, while no older than the middle of her fertile years; they fall to nought at their end.
pub const WIDOW: f64 = 0.6;
/// What each living child not yet grown leaves of a widow's odds (a widower's children do not cut his).
pub const WIDOW_CHILD: f64 = 0.8;
/// Whole years from the death before a widower may wed again, and a widow (a year of mourning, then the year's turn).
pub const WIDOWER_MOURNS: i64 = 1;
pub const WIDOW_MOURNS: i64 = 2;

impl State {
    /// A person dies (world.kill): legacy passes to the children, the realm hears of a ruler's death.
    pub fn kill(&mut self, cid: usize, cause: String) {
        self.kill_by(cid, cause, false, NONE);
    }

    pub fn kill_by(&mut self, cid: usize, cause: String, quiet: bool, by: usize) {
        if !self.chars[cid].alive { return; }
        let y = self.year;
        let c = &mut self.chars[cid];
        c.alive = false;
        c.died = Some(y);
        c.cause = Some(cause.clone());
        // deeds done after the children were born still reach them (lineage.pass_legacy_on_death)
        let legacy = self.chars[cid].legacy.clone();
        for kid in self.chars[cid].children.clone() {
            if !self.chars[kid].alive { continue; }
            for &(kind, pts) in &legacy {
                let kl = &mut self.chars[kid].legacy;
                match kl.iter_mut().find(|x| x.0 == kind) { Some(x) => if pts * 0.5 > x.1 { x.1 = pts * 0.5 }, None => kl.push((kind, pts * 0.5)) }
            }
        }
        let why = cause.clone();
        self.life(cid, "lives", format!("Dies, aged {}: {why}.", self.chars[cid].age(y)));
        let sp = self.chars[cid].spouse;
        if sp != NONE && self.chars[sp].alive { let n = self.chars[cid].name.clone(); self.life(sp, "heart", format!("Their spouse, {n}, {why}.")); }
        self.on_parent_death(cid, by);
        self.heart_on_death(cid, by);
        if self.chars[cid].hero { let p = self.chars[cid].people; self.hero_guilds[p].deaths_total += 1; }
        let kh = if by != NONE { self.chars[by].house } else { NONE };
        self.legends_on_death(cid, &cause, kh);
        let heir = self.heir_of(cid);
        self.pass_beast(cid, heir);
        self.leave_heirloom(cid);
        self.inherit(cid, None);
        let k = self.chars[cid].realm;
        if k < self.realms.len() && self.realms[k].ruler == cid && !self.chars[cid].hero && !quiet {
            // the cause is the record's own word (calibration reads it); the reign is told with it
            let (who, age) = (self.who(cid), self.chars[cid].age(y));
            let reign = self.chars[cid].ruled.map(|r| y - r.1).unwrap_or(0);
            let text = if reign <= 0 { format!("{who} {cause}, aged {age}, within a year of the crowning.") } else {
                let yrs = crate::prose::count(reign, "year");
                match crate::prose::pick(y, cid, k, 3) {
                    0 => format!("{who} {cause}, aged {age}, after {yrs} on the throne."),
                    1 => format!("After a reign of {yrs}, {who} {cause}, aged {age}."),
                    _ => format!("{who} {cause}, aged {age}; the reign had lasted {yrs}."),
                }
            };
            self.say("lives", text, false);
        }
        // an ambition not yet reached dies with its holder, and the people's mind learns from that too (otherwise
        // it would hear only from those who lived long enough to be judged late in life)
        if !self.chars[cid].ambition.is_empty() && self.chars[cid].ambition_met.is_none() { self.judge_ambition(cid, false); }
    }

    /// A year's chance of death, calibrated on the medieval elite and scaled to a lifespan.
    fn mortality(&self, c: &Character, a: i64) -> f64 {
        let h = a as f64 * 75.0 / c.life.max(1.0);
        let mut q = if h < 5.0 { 0.045 } else if h < 15.0 { 0.011 } else { 0.008 + 0.004 * (0.085 * (h - 30.0)).exp() };
        q *= 1.0 + (5.0 - c.health).max(0.0) / 3.0;
        let k = &self.realms[c.realm.min(self.realms.len() - 1)];
        if k.physician && c.house != NONE && c.house == k.house { q *= 0.7; }
        q
    }

    pub fn dynasty_year(&mut self) {
        let y = self.year;
        let t_mort = std::time::Instant::now();
        let living: Vec<usize> = self.living.iter().copied().filter(|&i| self.chars[i].alive).collect();
        for cid in living {
            let c = &self.chars[cid];
            let a = c.age(y);
            if !c.latent.is_empty() && c.adult(y) && a < 2 * ADULT[c.people] as i64 + 20 && self.rng.random() < 0.004 {
                self.awaken(cid, "in the prime of life");
            }
            let c = &self.chars[cid];
            if c.undead { continue; }
            if a as f64 > c.life * 1.3 {
                self.kill(cid, "died of old age".into());
            } else if self.rng.random() < self.mortality(c, a) {
                let frac = a as f64 / c.life.max(1.0);
                let why = if a < 1 { "died in infancy" } else if !c.adult(y) { "died in childhood" } else if frac < 0.75 { "died of illness" } else { "died of old age" };
                self.kill(cid, why.into());
            }
        }
        self.sub_tick("dynasty: deaths", t_mort);
        let t = std::time::Instant::now(); self.births(); self.sub_tick("dynasty: births", t);
        let (mut t_succ, mut t_plot, mut t_marry, mut t_court) = (0.0, 0.0, 0.0, 0.0);
        for k in 0..self.realms.len() {
            if self.realms[k].extinct { continue; }
            let t = std::time::Instant::now();
            let r = self.realms[k].ruler;
            if r == NONE || !self.chars[r].alive {
                let how = if r != NONE { self.chars[r].cause.clone().unwrap_or_default() } else { "the throne lay empty".into() };
                self.succeed(k, &how);
                if self.realms[k].extinct || self.realms[k].ruler == NONE { continue; }
            }
            t_succ += t.elapsed().as_secs_f64();
            let t = std::time::Instant::now();
            self.regency(k);
            // a regent who takes the throne from the cradle may already wear another crown: the two realms are then
            // one (`unite_crowns`), and this one is no more and has no ruler to plot against
            if self.realms[k].extinct || self.realms[k].ruler == NONE { continue; }
            self.plots(k);
            t_plot += t.elapsed().as_secs_f64();
            let r = self.realms[k].ruler;
            if r != NONE && !self.chars[r].alive {
                let how = self.chars[r].cause.clone().unwrap_or_default();
                self.succeed(k, &how);
            }
            // the same after a plot: the plotter crowned may rule elsewhere, or the line may have ended
            if self.realms[k].extinct || self.realms[k].ruler == NONE { continue; }
            let t = std::time::Instant::now();
            self.marriages(k);
            self.princes_errant(k);
            t_marry += t.elapsed().as_secs_f64();
            let t = std::time::Instant::now();
            for c in self.court(k) {
                if !self.chars[c].hero {
                    let xp = if self.chars[c].age(y) < ADULT[self.realms[k].people] as i64 + 20 { 40.0 } else { 8.0 };
                    self.gain_xp(c, xp);
                }
            }
            t_court += t.elapsed().as_secs_f64();
            let h = self.realms[k].house;
            if h != NONE { self.houses[h].prestige += 1.0; self.houses[h].reign_years += 1; }
        }
        for (n, v) in [("dynasty: succession", t_succ), ("dynasty: regency and plots", t_plot), ("dynasty: marriages", t_marry), ("dynasty: court xp", t_court)] {
            match self.phase_times.iter_mut().find(|x| x.0 == n) { Some(x) => x.1 += v, None => self.phase_times.push((n, v)) }
        }
        let t = std::time::Instant::now(); self.councils(); self.council_effects(); self.sub_tick("dynasty: councils", t);
    }

    /// Brave or ambitious young courtiers, neither the ruler nor the heir, leave the court to become heroes
    /// (dynasty.princes_errant).
    fn princes_errant(&mut self, k: usize) {
        let y = self.year;
        let r = self.realms[k].ruler;
        if r == NONE { return; }
        let heir = self.chars[r].children.iter().copied().min_by_key(|&i| self.chars[i].born).unwrap_or(NONE);
        let mut n = self.living.iter().filter(|&&i| self.chars[i].alive && self.chars[i].hero && self.chars[i].realm == k).count();
        let adult = ADULT[self.realms[k].people] as i64;
        for c in self.court(k) {
            let cc = &self.chars[c];
            if c == r || c == heir || cc.hero || !cc.adult(y) || cc.age(y) > adult + 25 || !(cc.has_trait("brave") || cc.has_trait("ambitious")) { continue; }
            if n < crate::heroes::HERO_CAP + 2 && self.rng.random() < 0.03 {
                self.chars[c].home = NONE;
                let why = format!("leaves the court of {} to seek glory", self.realms[k].name);
                self.start_hero(c, Some(why));
                n += 1;
            }
        }
    }

    /// A power gene carried unseen wakes (lineage.awaken).
    pub fn awaken(&mut self, cid: usize, why: &str) {
        let mut lat = self.chars[cid].latent.clone();
        if lat.is_empty() { return; }
        lat.sort_by_key(|&g| GENETIC[g]);
        let g = lat[self.rng.integers(0, lat.len() as i64) as usize];
        let fx = GENETIC_FX[g];
        let before_tier = self.tier(&self.chars[cid]);
        let c = &mut self.chars[cid];
        c.latent.retain(|&x| x != g);
        c.genetic.push(g);
        for i in 0..6 { c.attrs[i] += fx[i]; }
        c.prowess += fx[6];
        c.talent = (c.talent + fx[7]).min(10.0);
        c.life *= fx[8];
        let what = POWER_GENES.iter().find(|p| p.0 == GENETIC[g]).map(|p| p.1).unwrap_or("");
        let text = format!("**The {} wakes in {}** {why}. It {what}.", GENETIC[g].replace("blood", " blood"), self.who(cid));
        self.say("magic", text, false);
        self.tier_rose(cid, before_tier);
    }

    fn births(&mut self) {
        let y = self.year;
        let mothers: Vec<usize> = self.living.iter().copied().filter(|&i| {
            let c = &self.chars[i];
            c.alive && c.female && c.spouse != NONE && !c.undead
        }).collect();
        for m in mothers {
            let dad = self.chars[m].spouse;
            if !self.chars[dad].alive { continue; }
            let (mum, d) = (&self.chars[m], &self.chars[dad]);
            let a = mum.age(y);
            let (adult, end) = (ADULT[mum.people] as i64, FERTILE_END[mum.people] as i64);
            if a < adult || a > end { continue; }
            let mut fec = if mum.has(gene("fecund")) || d.has(gene("fecund")) { 1.6 } else { 1.0 };
            if d.house == NONE && mum.house == NONE {
                if mum.children.len() >= 5 { continue; }
                fec *= 0.85;
            }
            let older = if a as f64 > adult as f64 + (end - adult) as f64 * 0.7 { 0.5 } else { 1.0 };
            // each child, by any husband, makes the next less likely (`PARITY`)
            let p = FERTILITY[mum.people] * fec * older * PARITY.powi(mum.children.len() as i32);
            if self.rng.random() >= p { continue; }
            let hs: Vec<(f64, usize)> = [dad, m].iter().filter(|&&p| self.chars[p].house != NONE)
                .map(|&p| (self.houses[self.chars[p].house].prestige, self.chars[p].house)).collect();
            let house = hs.iter().max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))).map(|x| x.1).unwrap_or(NONE);
            let pid = if house != NONE && self.chars[dad].house == house { self.chars[dad].realm } else { self.chars[m].realm };
            let kid = self.make_character(pid, y, None, dad, m, house);
            self.assign_origin(kid);
            let (kn, ks) = (self.chars[kid].name.clone(), if self.chars[kid].female { "daughter" } else { "son" });
            self.life(dad, "heart", format!("A {ks}, {kn}, is born."));
            self.life(m, "heart", format!("A {ks}, {kn}, is born."));
            self.heart_on_birth(kid);
            self.born_speaker(kid);
            self.legends_on_birth(kid);
            if !self.chars[m].undead && self.rng.random() < 0.012 { self.kill(m, "died in childbirth".into()); }
            if self.rng.random() < 0.27 { self.kill(kid, "died in infancy".into()); }
            if pid < self.realms.len() {
                let r = self.realms[pid].ruler;
                if r != NONE && (dad == r || m == r) {
                    let rare: Vec<&str> = self.chars[kid].genetic.iter().map(|&g| GENETIC[g])
                        .filter(|g| ["dragonblood", "starblood", "genius", "spellborn"].contains(g)).collect();
                    if !rare.is_empty() {
                        let (kn, parent, gift) = (self.chars[kid].name.clone(), self.who(r), rare.join(", "));
                        let text = match crate::prose::pick(y, kid, r, 3) {
                            0 => format!("A child, {kn}, is born to {parent}; the midwives speak of {gift}."),
                            1 => format!("{parent} has a child, {kn}: {gift}, by the midwives' telling."),
                            _ => format!("{kn}, born this year to {parent}, is marked from the cradle: {gift}, the midwives say."),
                        };
                        self.say("lives", text, false);
                    }
                }
            }
        }
    }

    /// The ruler and those close to the throne: the ones the crown marries off.
    pub fn court(&self, k: usize) -> Vec<usize> {
        let r = self.realms[k].ruler;
        if r == NONE { return vec![]; }
        let rc = &self.chars[r];
        let mut ids = vec![r];
        ids.extend(&rc.children);
        for &kid in &rc.children { ids.extend(&self.chars[kid].children); }
        for p in [rc.father, rc.mother] { if p != NONE { ids.extend(&self.chars[p].children); } }
        ids.sort();
        ids.dedup();
        ids.into_iter().filter(|&i| self.chars[i].alive).collect()
    }

    pub fn adults_of(&self, k: usize, house: usize) -> Vec<usize> {
        let y = self.year;
        self.living.iter().map(|&i| &self.chars[i]).filter(|c| c.alive && c.realm == k && c.adult(y) && (house == NONE || c.house == house)).map(|c| c.id).collect()
    }

    fn find_match(&mut self, c: usize, pool: &[usize]) -> usize {
        let y = self.year;
        let mut best = NONE;
        let mut best_r = f64::MIN;
        // what the house weighs in a match (minds::MATCH_FEATURES): renown alone until its mind drifts otherwise
        let ch = self.chars[c].house;
        let mw = self.houses.get(ch).and_then(|h| h.mind.as_ref()).map(|m| m.matches).unwrap_or(crate::minds::MATCH_START);
        for &o in pool {
            let (oc, cc) = (&self.chars[o], &self.chars[c]);
            // never wed and of an age to, or widowed (`wed_odds` holds the widowed to their own ages)
            let free = if oc.spouse == NONE { oc.age(y) <= FERTILE_END[oc.people] as i64 } else { !self.chars[oc.spouse].alive };
            if !(oc.alive && free && oc.female != cc.female && oc.adult(y) && !oc.undead && o != c && oc.house != cc.house) || self.close_kin(c, o) { continue; }
            // a widow or widower is sought only as readily as they would wed again of their own accord
            if oc.spouse != NONE {
                let w = self.wed_odds(o);
                if w <= 0.0 || self.rng.random() >= w { continue; }
            }
            let oc = &self.chars[o];
            let prestige = if oc.house != NONE { self.houses[oc.house].prestige / 10.0 } else { 0.0 };
            let youth = (FERTILE_END[oc.people] as i64 - oc.age(y)) as f64 * 20.0;
            let base = mw[0] * oc.renown + mw[1] * prestige + mw[2] * self.opinion(c, o) * 10.0 + mw[3] * youth;
            let score = base + self.rng.random();
            if best == NONE || score > best_r { best = o; best_r = base.max(score); }
        }
        best
    }

    /// Too near in blood or by marriage to wed: parent and child, brother and sister (by either parent), and a
    /// step-parent and step-child (the child of a spouse, living or dead).
    pub fn close_kin(&self, a: usize, b: usize) -> bool {
        let (x, z) = (&self.chars[a], &self.chars[b]);
        let parent_of = |c: &Character, p: usize| p != NONE && (c.father == p || c.mother == p);
        let wed_to = |c: &Character, p: usize| p != NONE && (c.spouse == p || c.former.contains(&p));
        parent_of(x, b) || parent_of(z, a) || [x.father, x.mother].iter().any(|&p| parent_of(z, p))
            || [z.father, z.mother].iter().any(|&p| wed_to(x, p)) || [x.father, x.mother].iter().any(|&p| wed_to(z, p))
    }

    /// How readily someone weds this year, against one never wed (1): nought while their spouse lives; a widow or
    /// widower after mourning, by sex, age and young children (`WIDOWER`, `WIDOW`, `WIDOW_CHILD`); nought past the
    /// age. A reigning widow or widower with no living child of their people weds as readily as one never wed: the
    /// crown needs an heir. Ages scale with each people's years. Reading it draws nothing.
    pub fn wed_odds(&self, c: usize) -> f64 {
        let cc = &self.chars[c];
        if cc.spouse == NONE { return 1.0; }
        let sp = &self.chars[cc.spouse];
        if sp.alive { return 0.0; }
        let y = self.year;
        let p = cc.people;
        let (a, adult, end) = (cc.age(y) as f64, ADULT[p], FERTILE_END[p]);
        let (mourn, odds) = if cc.female {
            // full to the middle of her fertile years, nought at their end; less for each child still to raise
            let prime = adult + 0.5 * (end - adult);
            let young = cc.children.iter().filter(|&&k| self.chars[k].alive && !self.chars[k].adult(y)).count();
            (WIDOW_MOURNS, WIDOW * ((end - a) / (end - prime)).clamp(0.0, 1.0) * WIDOW_CHILD.powi(young as i32))
        } else {
            // full to the end of a woman's fertile years, nought at four fifths of the lifespan
            let late = 0.8 * LIFESPAN[p];
            (WIDOWER_MOURNS, WIDOWER * ((late - a) / (late - end)).clamp(0.0, 1.0))
        };
        if y - sp.died.unwrap_or(y) < mourn || odds <= 0.0 { return 0.0; }
        if cc.ruled.is_some_and(|r| r.2.is_none()) && !cc.children.iter().any(|&k| self.chars[k].alive && self.chars[k].people == p) { return 1.0; }
        odds
    }

    /// Two people wed: a spouse either had who is dead goes to their `former`, so the record keeps every marriage.
    pub fn wed(&mut self, a: usize, b: usize) {
        for (x, z) in [(a, b), (b, a)] {
            let old = self.chars[x].spouse;
            if old != NONE && old != z && !self.chars[old].alive { self.chars[x].former.push(old); }
            self.chars[x].spouse = z;
        }
    }

    fn marry(&mut self, a: usize, b: usize) {
        let y = self.year;
        // who is widowed, and for how long, before the marriage moves the dead to `former`
        let widowed = |st: &State, x: usize| { let s = st.chars[x].spouse; if s != NONE && !st.chars[s].alive { Some(y - st.chars[s].died.unwrap_or(y)) } else { None } };
        let (wa, wb) = (widowed(self, a), widowed(self, b));
        self.wed(a, b);
        let (an, bn) = (self.who(a), self.who(b));
        let again = |w: Option<i64>| if w.is_some() { "Marries again: " } else { "Marries " };
        self.life(a, "heart", format!("{}{bn}.", again(wa)));
        self.life(b, "heart", format!("{}{an}.", again(wb)));
        if wa.is_some() || wb.is_some() {
            let rules = |x: usize| self.chars[x].ruled.is_some_and(|r| r.2.is_none());
            let minor = !(rules(a) || rules(b));
            let text = match (wa, wb) {
                (Some(_), Some(_)) => format!("**Marries again.** {an} and {bn}, both widowed, are wed."),
                (Some(n), None) | (None, Some(n)) => {
                    let (w, o) = if wa.is_some() { (&an, &bn) } else { (&bn, &an) };
                    let (sex, yrs) = (if self.chars[if wa.is_some() { a } else { b }].female { "a widow" } else { "a widower" }, crate::prose::count(n, "year"));
                    match crate::prose::pick(y, a, b, 2) {
                        0 => format!("**Marries again.** {w}, {sex} of {yrs}, weds {o}."),
                        _ => format!("**Marries again.** After {yrs} as {sex}, {w} weds {o}."),
                    }
                }
                (None, None) => unreachable!(),
            };
            self.say("heart", text, minor);
        }
        self.heart_on_marriage(a, b);
    }

    fn marriages(&mut self, k: usize) {
        let y = self.year;
        for c in self.court(k) {
            let cc = &self.chars[c];
            if !cc.adult(y) || cc.undead || (cc.spouse == NONE && cc.age(y) > FERTILE_END[cc.people] as i64) { continue; }
            // the widowed at their own odds (`wed_odds`), with the same one draw as the never wed
            let w = self.wed_odds(c);
            if w <= 0.0 || self.rng.random() > 0.45 * w { continue; }
            let r = self.rng.random();
            if r < 0.15 {
                let others: Vec<usize> = (0..self.realms.len()).filter(|&o| o != k && !self.realms[o].extinct && self.relation[k][o] > -30.0).collect();
                if !others.is_empty() {
                    let o = others[self.rng.integers(0, others.len() as i64) as usize];
                    let pool = self.court(o);
                    let mate = self.find_match(c, &pool);
                    if mate != NONE {
                        self.marry(c, mate);
                        let text = format!("**Alliance.** {} of {} weds {} of {}.", self.who(c), self.realms[k].name, self.who(mate), self.realms[o].name);
                        self.say("politics", text, false);
                        self.relation[k][o] += 25.0;
                        self.relation[o][k] += 25.0;
                        continue;
                    }
                }
            }
            // (r < 0.40: a renowned hero of the realm, with slice 6)
            let house = self.realms[k].house;
            let nobles: Vec<usize> = self.adults_of(k, NONE).into_iter()
                .filter(|&o| self.chars[o].house != NONE && self.chars[o].house != house && !self.chars[o].hero).collect();
            let mut mate = self.find_match(c, &nobles);
            if mate == NONE {
                let d = self.rng.integers(-5, 6);
                let cc = &self.chars[c];
                // a widower takes a bride about eight years younger than he, and young enough to bear
                let born = if !cc.female && cc.spouse != NONE {
                    let (adult, end) = (ADULT[cc.people] as i64, FERTILE_END[cc.people] as i64);
                    y - ((cc.age(y) - 8).min(end - 8) + d).max(adult)
                } else { cc.born + d };
                let female = !self.chars[c].female;
                mate = self.make_character(k, born, Some(female), NONE, NONE, NONE);
                self.new_house(mate, None);
                self.gain_xp(mate, 500.0);
            }
            self.marry(c, mate);
        }
    }

    fn regency(&mut self, k: usize) {
        let y = self.year;
        let r = self.realms[k].ruler;
        if self.chars[r].adult(y) {
            if self.realms[k].regent != NONE {
                let text = format!("{} comes of age and takes the rule of {} into their own hands.", self.who(r), self.realms[k].name);
                self.say("politics", text, false);
                self.realms[k].regent = NONE;
            }
            return;
        }
        let mut reg = self.realms[k].regent;
        if reg == NONE || !self.chars[reg].alive {
            let cands: Vec<usize> = self.adults_of(k, NONE).into_iter().filter(|&c| c != r).collect();
            if cands.is_empty() { return; }
            let house = self.realms[k].house;
            reg = *cands.iter().max_by(|&&a, &&b| {
                let s = |c: usize| self.chars[c].attr(2, y) + self.chars[c].attr(0, y) + if self.chars[c].house == house { 5.0 } else { 0.0 };
                s(a).total_cmp(&s(b))
            }).unwrap();
            self.realms[k].regent = reg;
            let text = format!("{} is a child; {} rules {} as regent.", self.who(r), self.who(reg), self.realms[k].name);
            self.say("politics", text, false);
        }
        let rc = &self.chars[reg];
        if rc.has_trait("ambitious") && (rc.has_trait("cruel") || rc.has_trait("deceitful")) && self.rng.random() < 0.04 {
            let rf = self.cr(&self.chars[reg], true);
            if self.attempt_on(r, rf, "") { return; }
            let text = format!("The child-ruler {} dies in the night. No one asks the regent, {}, any questions.", self.who(r), self.who(reg));
            self.say("politics", text, false);
            self.kill_by(r, "died in mysterious circumstances".into(), false, reg);
            self.end_reign(k, "died in mysterious circumstances");
            self.realms[k].regent = NONE;
            self.crown(k, reg, "seizing the throne from the cradle");
        }
    }

    fn plots(&mut self, k: usize) {
        let y = self.year;
        let r = self.realms[k].ruler;
        let spy = self.realms[k].council[2];
        let mut guard = if spy != NONE { self.chars[spy].attr(3, y) } else { 0.0 } + if self.chars[r].has_trait("paranoid") { 3.0 } else { 0.0 };
        if self.chars[r].undead { guard += 10.0; }
        let (house, regent) = (self.realms[k].house, self.realms[k].regent);
        let plotters: Vec<usize> = self.adults_of(k, NONE).into_iter().filter(|&c| {
            let cc = &self.chars[c];
            let vend = cc.vendettas.iter().any(|v| v.0 == r);
            // a played person plots only when their hand says so (`agency`), whatever their nature
            let willing = match self.hands.get(&c) { Some(h) => h.plot, None => cc.has_trait("ambitious") || vend || self.opinion(c, r) < 0.0 };
            c != r && (cc.house == house || cc.renown > 150.0 || c == regent) && willing
        }).collect();
        for p in plotters {
            // about one ruler in a hundred is murdered each year (Eisner 2011, European monarchs 600-1800), most by
            // kin and the great of their own court: ambition, a grudge or plain dislike is motive enough, and the
            // least of them has some chance
            let chance = (0.015 * (self.chars[p].attr(3, y) - 0.6 * guard - 2.0).max(1.0)).min(0.08) * self.ambition_bias(p, "plot");
            if self.rng.random() < chance {
                // the blow may be turned: a ruler strong enough outlives the knife (`fates`)
                let pf = self.cr(&self.chars[p], true);
                let by = format!(", and the court whispers the name of {}", self.chars[p].name);
                if self.attempt_on(r, pf, &by) { self.remember_kin(r, p, "tried to murder me", -80.0); continue; }
                let text = format!("{} is murdered. The court whispers the name of {}.", self.who(r), self.who(p));
                self.say("crime", text, false);
                self.remember_kin(r, p, "murdered my kin", -80.0);
                self.kill_by(r, "was murdered".into(), true, p);
                return;
            }
            // a spymaster may plot like anyone, but does not uncover their own plot (until rules 28 one could, and was
            // then put to death for it, or spared on a hook)
            if spy != NONE && spy != p && self.rng.random() < 0.002 * self.chars[spy].attr(3, y) {
                let text = format!("{}, spymaster of {}, uncovers a plot by {}.", self.who(spy), self.realms[k].name, self.who(p));
                self.say("politics", text, false);
                let rc = &self.chars[r];
                let spare = if rc.has_trait("cruel") { 0.1 } else if rc.has_trait("compassionate") || rc.has_trait("forgiving") { 0.85 } else { 0.45 };
                if self.rng.random() < spare {
                    self.gain_hook(r, p, "strong", ", sparing a plotter's life in exchange for their loyalty");
                    continue;
                }
                // the crown sends for them; they answer as they will, and their strength counts (`fates`)
                if self.come_for(p, k, false) != crate::fates::Fate::Dies { continue; }
                let text = format!("{} is put to death.", self.who(p));
                self.say("politics", text, false);
                self.remember_kin(p, r, "executed my kin", -60.0);
                self.reluct(r, "execute", "an execution");
                let text = format!("was executed for plotting against {} {}", self.chars[r].name, self.chars[r].regnal.clone().unwrap_or_default());
                self.kill_by(p, text, true, r);
                self.add_tyranny(r, crate::governance::ACT_EXECUTION, "the executions");
            }
        }
        // (assassins sent by realms at war join with warfare, slice 4)
    }

    pub fn claim_of(&mut self, c: usize) -> f64 { self.claim_score(c) }
    pub fn civil_war_of(&mut self, k: usize, a: usize, b: usize) -> usize { self.civil_war(k, a, b) }
    pub fn pool_of(&self, k: usize) -> Vec<usize> { self.pool(k) }

    fn claim_score(&mut self, c: usize) -> f64 {
        let y = self.year;
        let cc = &self.chars[c];
        let hp = if cc.house != NONE { self.houses[cc.house].prestige / 100.0 } else { 0.0 };
        let blood = if self.realms[cc.realm].house != NONE && cc.house == self.realms[cc.realm].house { 8.0 } else { 0.0 };
        cc.attr(4, y) + cc.attr(0, y) + 0.5 * cc.attr(1, y) + cc.level as f64 / 6.0 + (cc.renown / 80.0).min(10.0) + hp + blood
            + self.rng.normal(0.0, 3.0)
    }

    fn might_score(&mut self, c: usize) -> f64 {
        let cc = &self.chars[c];
        self.cr(cc, false) / 40.0 + cc.attr(1, self.year) + cc.prowess / 2.0 + self.rng.normal(0.0, 4.0)
    }

    fn pool(&self, k: usize) -> Vec<usize> {
        let house = self.realms[k].house;
        let mut out: Vec<usize> = if house != NONE { self.adults_of(k, house) } else { vec![] };
        let mut nobles: Vec<usize> = self.adults_of(k, NONE).into_iter()
            .filter(|&c| self.chars[c].house != NONE && self.chars[c].house != house && !self.chars[c].hero).collect();
        nobles.sort_by(|&a, &b| self.houses[self.chars[b].house].prestige.total_cmp(&self.houses[self.chars[a].house].prestige));
        for c in nobles.into_iter().take(4) { if !out.contains(&c) { out.push(c); } }
        out
    }

    fn primo_heir(&self, old: usize) -> usize {
        let f = self.chars[old].people;
        fn line(st: &State, c: usize, skip: usize, f: usize) -> usize {
            let mut kids = st.chars[c].children.clone();
            kids.sort_by_key(|&k| st.chars[k].born);
            for kid in kids {
                if kid == skip { continue; }
                if st.chars[kid].alive && st.chars[kid].people == f { return kid; }
                let got = line(st, kid, skip, f);
                if got != NONE { return got; }
            }
            NONE
        }
        let mut heir = line(self, old, NONE, f);
        let (mut up, mut skip) = (old, old);
        for _ in 0..4 {
            if heir != NONE { break; }
            let mut parent = self.chars[up].father;
            if parent == NONE || (self.chars[old].house != NONE && self.chars[parent].house != self.chars[old].house) {
                parent = self.chars[up].mother;
            }
            if parent == NONE { break; }
            heir = line(self, parent, skip, f);
            up = parent;
            skip = parent;
        }
        heir
    }

    pub fn end_reign(&mut self, k: usize, how: &str) {
        let y = self.year;
        let c = self.realms[k].ruler;
        if c == NONE { return; }
        let start = self.realms[k].reigns.last().map(|r| r.start).unwrap_or(y);
        let yrs = y - start;
        if let Some((rk, s, _)) = self.chars[c].ruled { self.chars[c].ruled = Some((rk, s, Some(y))); }
        let cc = &self.chars[c];
        if cc.epithet.is_none() {
            let (taken, lost) = (self.realms[k].taken, self.realms[k].lost);
            let p = |t: &str| cc.has_trait(t);
            let ep = if cc.undead { Some("the Undying") } else if cc.tyranny >= 60.0 { Some("the Tyrant") }
                else if cc.legitimacy.is_some_and(|l| l < 25.0) && yrs > 3 { Some("the Corrupt") }
                else if yrs <= 1 { Some("the Brief") }
                else if taken >= 5 && taken > lost { Some("the Conqueror") }
                else if lost >= 6 { Some("the Ruinous") }
                else if how == "murdered" && yrs < 6 { Some("the Unlucky") }
                else if p("cruel") && yrs > 10 { Some("the Cruel") }
                else if cc.renown >= 400.0 { Some("the Great") }
                else if yrs as f64 >= LIFESPAN[self.realms[k].people] * 0.5 { Some("the Long-Reigning") }
                else if p("kind") && yrs > 15 { Some("the Good") }
                else if cc.attr(4, y) >= 14.0 { Some("the Wise") }
                else if p("wrathful") { Some("the Wrathful") }
                else if p("paranoid") { Some("the Suspicious") }
                else if p("greedy") { Some("the Grasping") }
                else if p("generous") { Some("the Bountiful") }
                else { None };
            self.chars[c].epithet = ep.map(String::from);
        }
        let (ep, leg, tyr) = (self.chars[c].epithet.clone(), self.chars[c].legitimacy, self.chars[c].tyranny);
        if let Some(r) = self.realms[k].reigns.last_mut() {
            r.end = Some(y);
            r.how = Some(how.to_string());
            r.epithet = ep;
            r.legit = leg;
            r.tyranny = tyr;
        }
        self.realms[k].ruler = NONE;
    }

    pub fn succeed(&mut self, k: usize, how: &str) {
        let old = self.realms[k].ruler;
        if old != NONE { self.end_reign(k, how); }
        let (mut heir, mut rival, mut reason) = (NONE, NONE, String::new());
        let law = self.realms[k].law;
        let house = self.realms[k].house;
        if law == "primogeniture" && old != NONE {
            heir = self.primo_heir(old);
            reason = "by right of birth".into();
        } else if law == "seniority" && house != NONE {
            let elders = self.adults_of(k, house);
            if let Some(&e) = elders.iter().min_by_key(|&&c| self.chars[c].born) {
                heir = e;
                reason = format!("as eldest of {}", self.houses[house].name);
            }
        } else if law == "strongest" {
            let cands = self.pool(k);
            if !cands.is_empty() {
                let mut scored: Vec<(f64, usize)> = cands.iter().map(|&c| (self.might_score(c), c)).collect();
                scored.sort_by(|a, b| b.0.total_cmp(&a.0));
                heir = scored[0].1;
                reason = "by strength of arm".into();
                if scored.len() > 1 && scored[1].0 > 0.85 * scored[0].0 && self.chars[scored[1].1].has_trait("ambitious") { rival = scored[1].1; }
            }
        }
        if heir == NONE {
            let cands = self.pool(k);
            if !cands.is_empty() {
                let mut best = (f64::MIN, NONE);
                for c in cands { let s = self.claim_score(c); if s > best.0 { best = (s, c); } }
                heir = best.1;
                reason = if law == "elective" { "chosen by the great of the realm".into() } else { "raised up when the line failed".into() };
            }
        }
        if heir == NONE {
            let born = self.year - ADULT[self.realms[k].people] as i64 - self.rng.integers(0, 20);
            heir = self.make_character(k, born, None, NONE, NONE, NONE);
            self.gain_xp(heir, 800.0);
            reason = "a nobody raised up out of the ruin of the realm".into();
        }
        if rival == NONE {
            let others: Vec<usize> = self.pool(k).into_iter().filter(|&c| c != heir && self.chars[c].has_trait("ambitious")
                && (self.chars[c].renown >= 300.0 || self.chars[c].house == house)).collect();
            if !others.is_empty() && self.rng.random() < 0.25 {
                let mut best = (f64::MIN, NONE);
                for c in others { let s = self.claim_score(c); if s > best.0 { best = (s, c); } }
                rival = best.1;
            }
        }
        if rival != NONE {
            heir = self.civil_war(k, heir, rival);
            reason = "after a war for the throne".into();
        }
        self.crown(k, heir, &reason);
        if old != NONE { self.partition(k, old, heir); }
    }

    fn civil_war(&mut self, k: usize, a: usize, b: usize) -> usize {
        let yrs = self.rng.integers(1, 7);
        let sa = (self.claim_score(a) + self.might_score(a)) * self.rng.uniform(0.6, 1.4);
        let sb = (self.claim_score(b) + self.might_score(b)) * self.rng.uniform(0.6, 1.4);
        let (win, lose) = if sa >= sb { (a, b) } else { (b, a) };
        for t in self.alive_towns_of(k) {
            let f = 1.0 - self.rng.uniform(0.05, 0.15);
            self.towns[t].pop *= f;
            self.towns[t].wealth *= 0.8;
        }
        self.realms[k].civil_wars += 1;
        let slain = self.rng.random() < self.peril(lose, 0.6);
        let fate = if slain { "is slain" } else { "flees into exile" };
        let text = format!("**Succession war.** {} and {} both claim {}. After {yrs} year{} of war {} holds the throne, and {} {fate}.",
                           self.who(a), self.who(b), self.realms[k].name, if yrs > 1 { "s" } else { "" }, self.who(win), self.chars[lose].name);
        self.say("politics", text, false);
        if slain {
            let why = format!("was slain in the war for the throne of {}", self.realms[k].name);
            self.kill_by(lose, why, false, win);
        } else {
            self.chars[lose].home = NONE;   // (takes up the sword in exile as a hero, slice 6)
        }
        win
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(seed: u64, years: i64, w: usize, h: usize) -> State {
        let (s, i) = crate::engine::seed_state(seed);
        let mut st = State::new_world(w, h, s, i);
        st.run_years(years);
        st
    }

    /// Living people of the world's courts (or of the whole world), married to a living spouse who rules nothing, whom `pick` takes: their
    /// spouses die now. Returns (the widowed, the dead spouse).
    fn widow(st: &mut State, pick: impl Fn(&Character, i64) -> bool, from_courts: bool) -> Vec<(usize, usize)> {
        let y = st.year;
        let mut who: Vec<usize> = if from_courts { (0..st.realms.len()).filter(|&k| !st.realms[k].extinct).flat_map(|k| st.court(k)).collect() }
                                  else { st.living.clone() };
        who.sort();
        who.dedup();
        let mut out = vec![];
        for c in who {
            let cc = &st.chars[c];
            let sp = cc.spouse;
            if !cc.alive || cc.undead || sp == NONE || !st.chars[sp].alive || st.chars[sp].undead || st.chars[sp].ruled.is_some() || !pick(cc, y) { continue; }
            if out.iter().any(|&(a, b)| a == sp || b == c || b == sp) { continue; }
            st.kill(sp, "died of illness".into());
            out.push((c, sp));
        }
        out
    }

    /// A widow and a widower of an age to wed again do so within a dozen years, most of them; a widow waits out a
    /// year of mourning first; and the chronicle tells each remarriage.
    #[test]
    fn the_widowed_of_an_age_marry_again_within_a_span() {
        let mut st = world(2, 80, 240, 135);
        // a widow to the middle of her fertile years, a widower to their end, as each people counts years
        let young = |c: &Character, y: i64| {
            let (adult, end) = (ADULT[c.people], FERTILE_END[c.people]);
            (c.age(y) as f64) < if c.female { adult + 0.4 * (end - adult) } else { end - 4.0 }
        };
        let widowed = widow(&mut st, young, true);
        assert!(widowed.len() >= 6, "only {} of the courts could be widowed", widowed.len());
        let start = st.year;
        let dead_of = |c: usize| widowed.iter().find(|w| w.0 == c).unwrap().1;
        st.run_years(1);
        for &(c, _) in &widowed {
            if st.chars[c].female { assert!(!st.chars[c].former.contains(&dead_of(c)), "{} wed again within her year of mourning", st.chars[c].name); }
        }
        st.run_years(11);
        let (mut again, mut alive) = (0, 0);
        for &(c, dead) in &widowed {
            let cc = &st.chars[c];
            if cc.former.contains(&dead) {
                again += 1;
                // the record keeps the first marriage, and the chronicle tells the second, naming the widowed
                assert!(cc.spouse != dead && cc.spouse != NONE);
                let name = &cc.name;
                assert!(st.log.iter().any(|e| e.0 > start && e.2.contains("**Marries again.**") && e.2.contains(name.as_str())),
                        "{name} wed again and the chronicle does not tell it");
            }
            if cc.alive || cc.former.contains(&dead) { alive += 1; }
        }
        eprintln!("{again} of {alive} ({} widowed)", widowed.len());
        assert!(2 * again >= alive, "{again} of {alive} widowed of an age to wed again did so in twelve years");
    }

    /// No widow past her fertile years, and no widower past four fifths of his lifespan, weds again.
    #[test]
    fn the_widowed_past_the_age_do_not_marry_again() {
        let mut st = world(3, 120, 240, 135);
        let old = |c: &Character, y: i64| if c.female { c.age(y) as f64 > FERTILE_END[c.people] } else { c.age(y) as f64 >= 0.8 * LIFESPAN[c.people] };
        let widowed = widow(&mut st, old, false);
        assert!(widowed.len() >= 3, "only {} could be widowed", widowed.len());
        eprintln!("{} widowed past the age", widowed.len());
        st.run_years(15);
        for &(c, dead) in &widowed {
            assert!(!st.chars[c].former.contains(&dead) && st.chars[c].spouse == dead, "{}, widowed past the age, wed again", st.chars[c].name);
        }
    }

    /// A widowed ruler's children by the second marriage come after those of the first, the elder, under
    /// primogeniture; a step-mother is too near to wed her step-son; the house is the birth rule's.
    #[test]
    fn the_children_of_a_second_marriage_inherit_after_the_first() {
        // a young human king; any line he already has dies, so the son below is his eldest
        let king = |st: &State| (0..st.realms.len()).find(|&k| {
            let (r, y) = (st.realms[k].ruler, st.year);
            !st.realms[k].extinct && r != NONE && st.chars[r].people == 0 && !st.chars[r].female && !st.chars[r].undead
                && st.chars[r].adult(y) && st.chars[r].age(y) <= 38
        });
        let (mut st, k) = (1..=8).map(|seed| world(seed, 40, 120, 68)).find_map(|st| king(&st).map(|k| (st, k))).expect("a young human king");
        let y = st.year;
        let r = st.realms[k].ruler;
        let mut line = st.chars[r].children.clone();
        while let Some(d) = line.pop() {
            line.extend(st.chars[d].children.clone());
            if st.chars[d].alive { st.kill(d, "died of illness".into()); }
        }
        st.realms[k].law = "primogeniture";
        let house = st.chars[r].house;
        // his first wife bears a son, and dies
        let w1 = st.make_character(k, y - st.chars[r].age(y) + 2, Some(true), NONE, NONE, NONE);
        st.new_house(w1, None);
        let old = st.chars[r].spouse;
        if old != NONE && st.chars[old].alive { st.kill(old, "died of illness".into()); }
        st.wed(r, w1);
        let a = st.make_character(k, y - 3, Some(false), r, w1, house);
        st.kill(w1, "died in childbirth".into());
        // the court marries him again, and his second wife bears him a living child
        let mut w2 = NONE;
        for _ in 0..40 {
            st.year += 1;
            st.marriages(k);
            if st.chars[r].spouse != w1 { w2 = st.chars[r].spouse; break; }
        }
        assert!(w2 != NONE, "a widowed king with a son was not wed again in forty years");
        assert_eq!(st.chars[r].former.last(), Some(&w1));
        assert!(st.close_kin(a, w2) && st.close_kin(w2, a), "a step-mother could wed her step-son");
        let mut b = NONE;
        for _ in 0..40 {
            st.year += 1;
            st.births();
            if let Some(&kid) = st.chars[w2].children.iter().find(|&&kid| st.chars[kid].alive && st.chars[kid].father == r) { b = kid; break; }
            if !st.chars[w2].alive || !st.chars[r].alive || !st.chars[a].alive { break; }
        }
        assert!(b != NONE, "the second marriage bore no living child");
        let (hr, hw) = (st.chars[r].house, st.chars[w2].house);
        assert!(st.chars[b].house == hr || st.chars[b].house == hw);
        assert_eq!(st.chars[b].mother, w2);
        assert_eq!(st.primo_heir(r), a, "the first marriage's son is the elder, and the heir");
        assert_eq!(st.heir_of(r), a);
        st.kill(a, "died of illness".into());
        assert_eq!(st.primo_heir(r), b, "with the elder gone, the second marriage's child inherits");
        assert_eq!(st.heir_of(r), b);
    }
}
