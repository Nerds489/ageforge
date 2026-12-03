"""Every event the world records, sorted into categories for browsing; and the ledger of money moving."""
import re

CATEGORIES = ["god", "war", "politics", "economy", "people", "lives", "culture", "heart", "magic", "monsters", "heroes",
              "sea", "faith", "crime", "nature", "misc"]
RULES = [
    ("god", r"\*\*god\b|\bby the gods' hand\b|\bdivine\b"),
    ("politics", r"\bis crowned\b|\btakes the crown\b|\(legitimacy \d+\)|\ba new dynasty\b|\bnew seat\b|\bsuccession war\b|\bswears fealty\b|\*\*a new realm\.\*\*|\bregents?\b|"
                 r"\bhook on\b|\bguildmaster\b|\bby grant of the crown\b"),
    ("heroes", r"\bthe quest:|\bquest\b|\bto seek glory\b|\bfor whoever rids\b|\bfor the head of\b|\ba great bounty\b|\bis called .* now\b|\bnew name for\b|\bhas earned a name\b"),
    ("crime", r"\bheists?\b|\bquiet hand\b|\bassassins?\b|\bbount(?:y|ies)\b|\bhanged\b|\bthieves\b|\bshinobi\b|\bneedle-mark\b|\bblack feather\b|\bdead or alive\b|\bhidden clans?\b|\bspy\b"),
    ("sea", r"\bpirates?\b|\bcolon(?:y|ies)\b|\bsights |\bcharts |\bnaval\b|\bfleets?\b|\bprivateers?\b|\bmutiny\b|\bthe battle of the (?:sea|gulf|straits|deeps|shallows|open sea)\b|"
            r"\bkraken\b|\bserpents?\b|\bleviathan\b|\bhavens?\b|\bcaptain of\b"),
    ("people", r"\*\*a rising\.\*\*|\bthe rising\b|\bcommune\b|\bpestilence\b|\bburns out\b|\bplague\b|\bsickness\b|\bfever\b|\bcough\b|\bflux\b|\bpox\b|\bwasting\b|\bmigrat\w*|"
               r"\bfound (?-i:[A-Z])|\bthe founding of\b"),
    ("war", r"\*\*war\.\*\*|\bbattle of\b|\bsiege\b|\bhost of\b|\bwhite peace\b|\bwins? (?:its|their)\b|\bthrows? back\b|\bwarscore\b|\bmusters\b|\bdeclares? war\b|\bjoins? the fight\b|"
            r"peace\.\*\*|\bvengeance for\b|\bwalks between the armies\b|\bwar of\b.*\bagainst\b|\bkneels or dies\b"),
    ("nature", r"\bextinction\b|\bnew breed\b|\balpha of\b|\bspecies\b|\bcold age\b|\bwarm age\b|\bwinters\b|\bblight\b|\bblack rye\b|\ba star falls\b|\bdrought\b|\bfloods?\b|\btames?\b|\bdies of age\b"),
    ("economy", r"\bfamine\b|\bharvest\b|\bbankrupt\w*|\bbuys |\bforges\b|\bgreat work\b|\bmarkets?\b|\btreasury\b|\bbuilds .* \(level \d+\)|\bgo unpaid\b|\bgranaries\b|\bforced loan\b|\bgold\b"),
    ("heart", r"\blove\b|\blovers?\b|\bmarry\b|\bmarrie[ds]\b|\bscandal\b|\bswears vengeance\b|\bvengeance on\b|\bgrief\b|\bgoes mad\b|\bcracks under\b|\bfriends\b|\brivals\b|\baffair\b|\ba child is born\b"),
    ("magic", r"\btier\b|\brites?\b|\bspells?\b|\bblood wakes\b|\bcurses?\b|\blegendary forging\b|returns\*\*|\bseals\b|\bcasts down\b|\bconcord\b|\blich\b|\bthe fall\.|"
              r"\b(?:tide|stone|flame|sky|element)-(?:speech|speaker)\b|\bfour tongues\b|\bsworn against\b|\benchantment\b|\bit is whispered\b"),
    ("monsters", r"\bdragons?\b|\btrolls?\b|\bwraiths?\b|\bdemons?\b|\bcalamity\b|\bclutch\b|\bwyrms?\b|\bbeasts?\b|\bsinks back\b|\bmoved into the ruins\b"),
    ("heroes", r"\bslays\b|\bdelves?\b|\bthe delver\b|\bbottom of\b|\bfloors?\b|\bhero(?:es)?\b|\boath-scar\b|\bartifacts?\b|\brelics?\b|\bdungeons?\b|\bmasters |\blevel\b"),
    ("faith", r"\bfaith\b|\bproclaims\b|\bprophet\b|\breligion\b|\bholy war\b|\btemple\b|\bheresy\b|\bholy book\b|\bscripture\b"),
    ("culture", r" learn |\btradition\b|\blifestyle\b|\bgolden age\b|\bdark age\b|\bnew era\b|\bsaga\b|\bthinkers\b|\bold ways\b|\bmasterwork\b|\bmonument\b|\bfinishes .* \(|\bpull down\b|"
                r"\bbrings .* out of\b|\bthe songs of\b|\borders .* raised\b|\ba legacy of\b"),
    ("lives", r"\bdied of\b|\bdied in\b|\bis born\b|\bborn this year\b|\bhas a child\b|\bmidwives\b|\bcomes of age\b|\baged \d+|\bas they always meant to\b|\btakes up the trade\b"),
    ("politics", r"\bcrowns?\b|\bdynasty\b|\bfaction\b|\bultimatum\b|\bnew realm\b|\bdukes?\b|\bduchess\b|\bcouncil\b|\bsuccession\b|\bthrone\b|\b(?:is|are) no more\b|"
                 r"\bcadet branch\b|\bnobility\b|\broyal court\b|\bempire\b|\bunites\b|\btributary\b|\bnew order\b|\breforms?\b|\bcharter\b|\btyrant\b|\bpurge\b|\brises\b|"
                 r"\bchiefdom\b|\brealm\b|\bkingdom\b|\balliance\b|\babdicat\w*|\bdeposed\b|\busurp\w*|\bsteward\b|\boffice of\b"),
]
COMPILED = [(c, re.compile(p, re.I)) for c, p in RULES]


def classify(text):
    for cat, rx in COMPILED:
        if rx.search(text):
            return cat
    return "misc"


def record(realm, text, minor, cat=None):
    if not hasattr(realm, "event_log"):
        realm.event_log = []
    cat = cat or classify(text)
    realm.event_log.append((realm.year, cat, not minor, text))
    # tracked characters keep a journal of everything that names them
    for cid in getattr(realm, "tracked", ()):
        c = realm.chars.get(cid)
        if c is not None and c.name in text and (c.full_name() in text or c.name + " " in text):
            journal(realm, c, text, cat)


def journal(realm, c, text, cat="misc"):
    if not getattr(c, "tracked", False):
        return
    if not hasattr(c, "journal"):
        c.journal = []
    if c.journal and c.journal[-1][0] == realm.year and c.journal[-1][2] == text:
        return
    c.journal.append((realm.year, cat, text))


# ---------------------------------------------------------------- the ledger
LEDGER_CATS = ["taxes", "tribute in", "loot", "indemnity in", "tribute out", "indemnity out", "army upkeep",
               "regiments", "field armies", "muster", "court", "interest", "decisions", "great works", "default"]


def book(realm, kid, cat, amount, note=None, who=None):
    """Money moving into (+) or out of (-) a realm's treasury, kept by year; notable movements kept by name."""
    if kid is None or amount == 0:
        return
    if not hasattr(realm, "ledger"):
        realm.ledger, realm.tx = {}, []
    row = realm.ledger.setdefault((realm.year, kid), {})
    row[cat] = row.get(cat, 0.0) + amount
    if note is not None or abs(amount) >= 1000:
        realm.tx.append((realm.year, kid, cat, float(amount), note or "", who))
        if len(realm.tx) > 20000:
            del realm.tx[:5000]


def private(realm, who, cat, amount, note):
    """A transaction between people rather than crowns: a sale, a bounty, a prize."""
    if not hasattr(realm, "ledger"):
        realm.ledger, realm.tx = {}, []
    realm.tx.append((realm.year, getattr(who, "realm", None), cat, float(amount), note, getattr(who, "id", None)))
    if len(realm.tx) > 20000:
        del realm.tx[:5000]
