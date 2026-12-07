//! Fates: when the powerful mean someone dead, how strong that someone is counts.
//!
//! A world kills people in many ways. Age, illness, childbirth, plague, storms and curses are fortune, and fortune is
//! blind to rank. The rest are deeds: a crown that executes, a faction that deposes, a watch that hangs, hunters who
//! bring an outlaw in dead, an assassin in the night, an arrow in a battle. Until rules 27 most of those deeds were a
//! single roll that never looked at whom they killed, so a sorceress of the tenth circle, who could unmake a calamity,
//! went to the block like a farmhand.
//!
//! Now every deed of killing weighs the victim's strength (`State::cr`, the combat rating every fight uses) against
//! the force sent for them, and a person who is taken has an answer (`Answer`):
//!
//! | Deed | Force | What the victim can do |
//! |---|---|---|
//! | an arrest for death (an execution, a purge, a hanging, a deposing, hunters, the gallows of a crushed rising) | `crown_force`: the realm's men under arms and its marshal | submit, flee into exile or fight (`come_for`); a deposed ruler who comes through keeps their life, not the throne |
//! | an attempt in the dark (a plotter, a regent, the Quiet Hand, a shinobi) | the killer's own strength, with surprise | nothing: they live if they are strong enough (`attempt_on`) |
//! | a death in battle, at sea or on a mission | the field itself | nothing: the strong fall less (`peril`) |
//!
//! The odds are the strength ratio squared: at a tenth of the force sent a person almost never comes through, at an
//! equal footing it is an even chance to fight free (better to flee), and at a hundred times it is near certain.
//! Ordinary people are a tenth to a fiftieth of a crown's force, so the world still hangs its outlaws and executes its
//! plotters much as before; heroes sometimes slip away; a legend walks out of the hall.
//!
//! **Answers.** A played person answers as their hand says (`Hand::stance`, set by the order "stance"). Anyone else
//! answers by temperament: the brave and the wrathful fight, the craven, the paranoid and the ambitious flee, and the
//! rest submit, as most did.
//!
//! **What follows.** One who flees goes into exile in another realm and gives up their seat at court, their duchies and
//! their lordships; a deposed ruler who flees still loses the throne. One who fights free breaks the men sent and stays,
//! and the ruler who sent them loses face. Either way the world tells it, and their own story records it.

use crate::people::NONE;
use crate::state::State;

/// How a person answers when the powerful come to kill them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer { Submit, Flee, Fight }

/// What came of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fate { Dies, Fled(usize), FoughtFree }

/// The answers, as orders name them (`Hand::stance` holds the place).
pub const ANSWERS: [&str; 3] = ["submit", "flee", "fight"];

/// How much easier it is to slip away than to fight free: fleeing doubles one's strength against the force.
const FLIGHT: f64 = 2.0;
/// How much an attempt in the dark multiplies the killer's strength: surprise, poison, a sleeping victim. At twelve a
/// hero of ordinary strength lives through an assassin's knife about one time in twenty-five and a warrior king about
/// one in seven, while a legend a hundred times the killer's strength is not touched. (At six, measured on twelve
/// paired seeds, the Quiet Hand's killings fell by a third and the vengeance wars after them with it.)
const SURPRISE: f64 = 12.0;
/// The armed retainers even the smallest crown keeps: worth about three ordinary people of the world (whose median
/// strength is near 90), so one taken alone fights free about one time in nine, and a hero of 250 about half the time.
const RETAINERS: f64 = 250.0;
/// The strength at which a death in battle or at sea becomes half as likely.
const HARDINESS: f64 = 500.0;

/// The chance of coming through when strength `mine` meets force `theirs`: the ratio squared, over one more.
pub fn odds(mine: f64, theirs: f64) -> f64 {
    if theirs <= 0.0 { return 1.0; }
    let r = (mine.max(0.0) / theirs).powi(2);
    r / (r + 1.0)
}

impl State {
    /// The force a realm sends to seize someone: the armed retainers any crown keeps, a company for every measure of
    /// its army, and its marshal at their head.
    pub fn crown_force(&self, k: usize) -> f64 {
        if k >= self.realms.len() { return RETAINERS; }
        let m = self.realms[k].council[0];
        let marshal = if m != NONE && self.chars.has(m) && self.chars[m].alive { self.cr(&self.chars[m], true) } else { 0.0 };
        RETAINERS + 40.0 * self.realms[k].army_power.max(0.0) + marshal
    }

    /// How person `c` answers when they are taken: their hand's word if they are played, their temperament if not.
    pub fn answer(&self, c: usize) -> Answer {
        if let Some(s) = self.hands.get(&c).and_then(|h| h.stance) {
            return match s { 1 => Answer::Flee, 2 => Answer::Fight, _ => Answer::Submit };
        }
        let ch = &self.chars[c];
        if ch.has_trait("brave") || ch.has_trait("wrathful") { Answer::Fight }
        else if ch.has_trait("craven") || ch.has_trait("paranoid") || ch.has_trait("ambitious") { Answer::Flee }
        else { Answer::Submit }
    }

    /// Realm `k` means to take person `c` and kill them. Their answer and their strength against the force sent decide
    /// it: they die, flee into exile, or fight free. Draws one number. The caller tells the death (and does its own
    /// reckoning) when it is `Dies`; flight and a fight won are told here.
    pub fn come_for(&mut self, c: usize, k: usize, deposed: bool) -> Fate {
        let force = self.crown_force(k);
        let mine = self.cr(&self.chars[c], true);
        let roll = self.rng.random();
        let answer = self.answer(c);
        let (who, rn) = (self.who(c), if k < self.realms.len() { self.realms[k].name.clone() } else { "the realm".into() });
        match answer {
            Answer::Submit => Fate::Dies,
            Answer::Flee if roll < odds(mine * FLIGHT, force) => {
                let to = self.exile(c, k);
                let tn = if to != NONE { self.realms[to].name.clone() } else { "the wilds".into() };
                self.say("politics", format!("{who} will not be taken: they slip the men of {rn} and flee to {tn}."), false);
                self.life(c, "lives", format!("Fled the men of {rn} sent to take them, into exile in {tn}."));
                self.hand_note(c, format!("Fled the men of {rn} into exile in {tn}."));
                Fate::Fled(to)
            }
            Answer::Fight if roll < odds(mine, force) && deposed => {
                // a throne lost is lost: one who cuts their way out keeps only their life, abroad
                let to = self.exile(c, k);
                let tn = if to != NONE { self.realms[to].name.clone() } else { "the wilds".into() };
                self.say("politics", format!("**{who} will not die for the throne.** They cut their way out through the men of {rn} and ride into exile in {tn}."), false);
                self.life(c, "lives", format!("Cut their way out through the men of {rn} and rode into exile in {tn}."));
                self.hand_note(c, format!("Cut their way out through the men of {rn} into exile in {tn}."));
                Fate::Fled(to)
            }
            Answer::Fight if roll < odds(mine, force) => {
                let r = if k < self.realms.len() { self.realms[k].ruler } else { NONE };
                self.say("politics", format!("**{who} will not be taken.** The men of {rn} sent to seize them are broken, and none dares send more."), false);
                self.life(c, "lives", format!("Broke the men of {rn} sent to take them, and stood their ground."));
                self.hand_note(c, format!("Broke the men of {rn} sent to take them."));
                if r != NONE && r != c && self.chars[r].alive {
                    if let Some(l) = self.chars[r].legitimacy.as_mut() { *l = (*l - 10.0).max(0.0); }
                    self.remember_kin(r, c, "defied my justice", -40.0);
                }
                Fate::FoughtFree
            }
            _ => Fate::Dies,
        }
    }

    /// An attempt on person `c`'s life in the dark, by someone of strength `force`. True if they live through it,
    /// which is told here; on false the caller tells the death. Draws one number.
    pub fn attempt_on(&mut self, c: usize, force: f64, by: &str) -> bool {
        let mine = self.cr(&self.chars[c], true);
        let lives = self.rng.random() < odds(mine, force * SURPRISE);
        if lives {
            let who = self.who(c);
            self.say("crime", format!("{who} lives through an attempt on their life{by}: the blow is turned."), false);
            self.life(c, "lives", format!("Lived through an attempt on their life{by}."));
            self.hand_note(c, format!("Lived through an attempt on their life{by}."));
        }
        lives
    }

    /// A chance of death in the field (`base`, for one of ordinary strength), made smaller for the strong.
    pub fn peril(&self, c: usize, base: f64) -> f64 {
        let s = self.cr(&self.chars[c], true) / HARDINESS;
        base / (1.0 + s * s)
    }

    /// Person `c` leaves realm `from` for good: their seat at its court, their duchies and lordships in it are given
    /// up, and they make a home in another realm (one of their own people if any stands). Returns where they went.
    pub fn exile(&mut self, c: usize, from: usize) -> usize {
        if from < self.realms.len() {
            for s in self.realms[from].council.iter_mut() { if *s == c { *s = NONE; } }
        }
        for dk in std::mem::take(&mut self.chars[c].duchies) {
            if let Some(d) = self.duchies.get_mut(&dk) { if d.holder == c { d.holder = NONE; } }
        }
        for t in std::mem::take(&mut self.chars[c].lordships) {
            if t < self.towns.len() && self.towns[t].lord == c { self.towns[t].lord = NONE; }
        }
        let p = self.chars[c].people;
        let mut best: Option<(bool, usize, usize)> = None;
        for k in 0..self.realms.len() {
            if k == from || !self.active(k) || self.capital_of(k) == NONE { continue; }
            let key = (self.realms[k].people == p, self.alive_towns_of(k).len(), usize::MAX - k);
            if best.is_none_or(|b| key > b) { best = Some(key); }
        }
        let to = best.map(|b| usize::MAX - b.2).unwrap_or(NONE);
        if to != NONE {
            self.chars[c].realm = to;
            self.chars[c].home = self.capital_of(to);
        } else {
            self.chars[c].home = NONE;
        }
        to
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_odds_follow_the_strength_ratio() {
        assert_eq!(odds(1.0, 0.0), 1.0);
        assert!((odds(100.0, 100.0) - 0.5).abs() < 1e-12);
        assert!(odds(10.0, 100.0) < 0.011);
        assert!(odds(121_068.0, 1_500.0) > 0.9998);
        assert!(odds(90.0, 600.0) < 0.03, "an ordinary person fights free of a crown too often");
    }
}
