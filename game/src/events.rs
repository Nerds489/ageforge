//! The chronicle's kinds of event, for filtering. Every entry is told with its kind (`State::say`), and that is what the game
//! files it under; the rules here are the fallback for text that arrives without one, and the mirror of `realm_of_ages/events.py`.
//! Each word is matched whole: "haven" is not found in Halhaven, nor "gold" in Goldhoarder, nor "spell" in spellborn.

use regex::Regex;
use std::sync::OnceLock;

/// The chronicle's own kinds (`prose::KINDS`). "trade", the markets' lines, is told by the Rust engine only, so no rule
/// below files a line under it and `realm_of_ages/events.py` does not list it.
pub const CATEGORIES: [&str; 17] = ["god", "war", "politics", "economy", "people", "lives", "culture", "heart", "magic", "monsters", "heroes",
                                     "sea", "faith", "crime", "nature", "misc", "trade"];

const RULES: [(&str, &str); 17] = [
    ("god", r"\*\*god\b|\bby the gods' hand\b|\bdivine\b"),
    ("politics", concat!(r"\bis crowned\b|\btakes the crown\b|\(legitimacy \d+\)|\ba new dynasty\b|\bnew seat\b|\bsuccession war\b|\bswears fealty\b|\*\*a new realm\.\*\*|\bregents?\b|",
        r"\bhook on\b|\bguildmaster\b|\bby grant of the crown\b")),
    ("heroes", r"\bthe quest:|\bquest\b|\bto seek glory\b|\bfor whoever rids\b|\bfor the head of\b|\ba great bounty\b|\bis called .* now\b|\bnew name for\b|\bhas earned a name\b"),
    ("crime", r"\bheists?\b|\bquiet hand\b|\bassassins?\b|\bbount(?:y|ies)\b|\bhanged\b|\bthieves\b|\bshinobi\b|\bneedle-mark\b|\bblack feather\b|\bdead or alive\b|\bhidden clans?\b|\bspy\b"),
    ("sea", concat!(r"\bpirates?\b|\bcolon(?:y|ies)\b|\bsights |\bcharts |\bnaval\b|\bfleets?\b|\bprivateers?\b|\bmutiny\b|\bthe battle of the (?:sea|gulf|straits|deeps|shallows|open sea)\b|",
        r"\bkraken\b|\bserpents?\b|\bleviathan\b|\bhavens?\b|\bcaptain of\b")),
    ("people", concat!(r"\*\*a rising\.\*\*|\bthe rising\b|\bcommune\b|\bpestilence\b|\bburns out\b|\bplague\b|\bsickness\b|\bfever\b|\bcough\b|\bflux\b|\bpox\b|\bwasting\b|\bmigrat\w*|",
        r"\bfound (?-i:[A-Z])|\bthe founding of\b")),
    ("war", concat!(r"\*\*war\.\*\*|\bbattle of\b|\bsiege\b|\bhost of\b|\bwhite peace\b|\bwins? (?:its|their)\b|\bthrows? back\b|\bwarscore\b|\bmusters\b|\bdeclares? war\b|\bjoins? the fight\b|",
        r"peace\.\*\*|\bvengeance for\b|\bwalks between the armies\b|\bwar of\b.*\bagainst\b|\bkneels or dies\b")),
    ("nature", r"\bextinction\b|\bnew breed\b|\balpha of\b|\bspecies\b|\bcold age\b|\bwarm age\b|\bwinters\b|\bblight\b|\bblack rye\b|\ba star falls\b|\bdrought\b|\bfloods?\b|\btames?\b|\bdies of age\b"),
    ("economy", r"\bfamine\b|\bharvest\b|\bbankrupt\w*|\bbuys |\bforges\b|\bgreat work\b|\bmarkets?\b|\btreasury\b|\bbuilds .* \(level \d+\)|\bgo unpaid\b|\bgranaries\b|\bforced loan\b|\bgold\b"),
    ("heart", r"\blove\b|\blovers?\b|\bmarry\b|\bmarrie[ds]\b|\bscandal\b|\bswears vengeance\b|\bvengeance on\b|\bgrief\b|\bgoes mad\b|\bcracks under\b|\bfriends\b|\brivals\b|\baffair\b|\ba child is born\b"),
    ("magic", concat!(r"\btier\b|\brites?\b|\bspells?\b|\bblood wakes\b|\bcurses?\b|\blegendary forging\b|returns\*\*|\bseals\b|\bcasts down\b|\bconcord\b|\blich\b|\bthe fall\.|",
        r"\b(?:tide|stone|flame|sky|element)-(?:speech|speaker)\b|\bfour tongues\b|\bsworn against\b|\benchantment\b|\bit is whispered\b")),
    ("monsters", r"\bdragons?\b|\btrolls?\b|\bwraiths?\b|\bdemons?\b|\bcalamity\b|\bclutch\b|\bwyrms?\b|\bbeasts?\b|\bsinks back\b|\bmoved into the ruins\b"),
    ("heroes", r"\bslays\b|\bdelves?\b|\bthe delver\b|\bbottom of\b|\bfloors?\b|\bhero(?:es)?\b|\boath-scar\b|\bartifacts?\b|\brelics?\b|\bdungeons?\b|\bmasters |\blevel\b"),
    ("faith", r"\bfaith\b|\bproclaims\b|\bprophet\b|\breligion\b|\bholy war\b|\btemple\b|\bheresy\b|\bholy book\b|\bscripture\b"),
    ("culture", concat!(r" learn |\btradition\b|\blifestyle\b|\bgolden age\b|\bdark age\b|\bnew era\b|\bsaga\b|\bthinkers\b|\bold ways\b|\bmasterwork\b|\bmonument\b|\bfinishes .* \(|\bpull down\b|",
        r"\bbrings .* out of\b|\bthe songs of\b|\borders .* raised\b|\ba legacy of\b")),
    ("lives", r"\bdied of\b|\bdied in\b|\bis born\b|\bborn this year\b|\bhas a child\b|\bmidwives\b|\bcomes of age\b|\baged \d+|\bas they always meant to\b|\btakes up the trade\b"),
    ("politics", concat!(r"\bcrowns?\b|\bdynasty\b|\bfaction\b|\bultimatum\b|\bnew realm\b|\bdukes?\b|\bduchess\b|\bcouncil\b|\bsuccession\b|\bthrone\b|\b(?:is|are) no more\b|",
        r"\bcadet branch\b|\bnobility\b|\broyal court\b|\bempire\b|\bunites\b|\btributary\b|\bnew order\b|\breforms?\b|\bcharter\b|\btyrant\b|\bpurge\b|\brises\b|",
        r"\bchiefdom\b|\brealm\b|\bkingdom\b|\balliance\b|\babdicat\w*|\bdeposed\b|\busurp\w*|\bsteward\b|\boffice of\b")),
];

fn compiled() -> &'static Vec<(&'static str, Regex)> {
    static C: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    C.get_or_init(|| RULES.iter().map(|(c, p)| (*c, Regex::new(&format!("(?i){p}")).expect("rule"))).collect())
}

pub fn classify(text: &str) -> &'static str {
    compiled().iter().find(|(_, rx)| rx.is_match(text)).map(|(c, _)| *c).unwrap_or("misc")
}
