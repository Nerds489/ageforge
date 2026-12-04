//! The chronicle's grammar: counts, articles, capitals, agreement with names that are plural, and a way to choose
//! between wordings of one event without drawing from the world's dice.
//!
//! Nothing here reads or changes the world. A wording is chosen from the year and the ids of who it is about, so
//! the same record always reads the same and the choice costs no random number.

/// The kinds of event the chronicle is filed under. Every `State::say` names one.
/// A kind added later goes at the end, so the counts of forgotten entries a saved world keeps by position stay true.
pub const KINDS: [&str; 17] = ["god", "war", "politics", "economy", "people", "lives", "culture", "heart", "magic", "monsters", "heroes",
                               "sea", "faith", "crime", "nature", "misc", "trade"];

/// The plural of a common noun as this chronicle uses them. Only the last word changes ("ash wolf" is "ash wolves"),
/// and a head noun with "of" after it is the one that changes ("ship of the line" is "ships of the line").
pub fn plural(one: &str) -> String {
    if let Some((head, tail)) = one.split_once(" of ") { return format!("{} of {tail}", plural(head)); }
    if let Some((first, last)) = one.rsplit_once(' ') { return format!("{first} {}", plural(last)); }
    match one {
        "man" => "men".into(), "woman" => "women".into(), "child" => "children".into(), "life" => "lives".into(),
        "wolf" => "wolves".into(), "dwarf" => "dwarves".into(), "elf" => "elves".into(),
        "deer" | "elk" | "aurochs" | "ibex" | "sheep" | "fish" => one.to_string(),
        _ if one.ends_with("wolf") => format!("{}wolves", &one[..one.len() - 4]),
        _ if one.ends_with('y') && !one.ends_with("ay") && !one.ends_with("ey") && !one.ends_with("oy") => format!("{}ies", &one[..one.len() - 1]),
        _ if one.ends_with('s') || one.ends_with('x') || one.ends_with("ch") || one.ends_with("sh") => format!("{one}es"),
        _ => format!("{one}s"),
    }
}

/// "1st", "2nd", "3rd", "4th", "11th", "22nd".
pub fn ordinal(n: i64) -> String {
    let s = match (n % 10, n % 100) { (_, 11..=13) => "th", (1, _) => "st", (2, _) => "nd", (3, _) => "rd", _ => "th" };
    format!("{n}{s}")
}

/// "1 town", "3 towns", "1,204 men": a count with its noun in the right number.
pub fn count(n: i64, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{} {}", thousands(n), plural(one)) }
}

/// The same with the number spelt out up to twelve, for prose: "one town", "three towns", "14 towns".
pub fn count_words(n: i64, one: &str) -> String {
    const W: [&str; 13] = ["no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];
    if (0..=12).contains(&n) { format!("{} {}", W[n as usize], if n == 1 { one.to_string() } else { plural(one) }) } else { count(n, one) }
}

fn thousands(n: i64) -> String {
    let s = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) { out.push(','); }
        out.push(ch);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// "a" or "an" for the word that follows, by its sound: an eagle, an honest man, a unicorn, a one-eyed king.
pub fn article(word: &str) -> &'static str {
    let w = word.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let an = if w.starts_with("hour") || w.starts_with("heir") || w.starts_with("honest") || w.starts_with("honour") { true }
        else if w.starts_with("uni") || w.starts_with("use") || w.starts_with("usu") || w.starts_with("eu") || w.starts_with("one") || w.starts_with("once") { false }
        else { matches!(w.chars().next(), Some('a' | 'e' | 'i' | 'o' | 'u')) };
    if an { "an" } else { "a" }
}

/// The word with its article: "an eagle", "a wolf".
pub fn a(word: &str) -> String { format!("{} {word}", article(word)) }

/// The first letter in upper case, the rest untouched.
pub fn cap(s: &str) -> String {
    let mut c = s.chars();
    match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => String::new() }
}

/// An entry as a sentence: its first letter is a capital, whether it opens plainly or in bold, and so is the first
/// letter after a bold headline ("**The realm frays.** The Horde of ..."). Names carry their own lower-case article
/// ("the Kingdom of Belholm"), so every entry that opens with one passes through here.
pub fn sentence(text: String) -> String {
    let mut out = String::with_capacity(text.len());
    let lead = if text.starts_with("**") { 2 } else { 0 };
    out.push_str(&text[..lead]);
    out.push_str(&cap(&text[lead..]));
    if lead == 2 {
        // the sentence that follows the headline, when the headline ends in a full stop
        if let Some(i) = out[2..].find("** ").map(|i| i + 2) {
            if out[..i].ends_with('.') || out[..i].ends_with('!') {
                let rest = cap(&out[i + 3..]);
                out.truncate(i + 3);
                out.push_str(&rest);
            }
        }
    }
    out
}

/// True for a name that is grammatically plural: "the Doldun Clans", "the Old Songs", "the Blood Spirits",
/// "the Ancestor Halls", "the Windward Eyries", "the Orcs of Gornar", "the Humans".
pub fn is_plural_name(name: &str) -> bool {
    let head = name.split(" of ").next().unwrap_or(name);
    let last = head.rsplit(' ').next().unwrap_or(head);
    matches!(last, "Clans" | "Songs" | "Spirits" | "Halls" | "Eyries" | "Humans" | "Elves" | "Dwarves" | "Orcs" | "Brethren" | "Wardens" | "Isles")
}

/// The verb form that agrees with a name: `agree("the Doldun Clans", "throws", "throw")` is "throw".
pub fn agree<'a>(name: &str, singular: &'a str, plural: &'a str) -> &'a str {
    if is_plural_name(name) { plural } else { singular }
}

/// The possessive of a name: "Gunrid's", "the Doldun Clans'".
pub fn poss(name: &str) -> String {
    if name.ends_with('s') { format!("{name}'") } else { format!("{name}'s") }
}

/// "a", "a and b", "a, b and c".
pub fn list(items: &[String]) -> String {
    match items.len() {
        0 => String::new(),
        1 => items[0].clone(),
        n => format!("{} and {}", items[..n - 1].join(", "), items[n - 1]),
    }
}

/// A place name in title case with its small words left small: "the straits of normar" is "the Straits of Normar".
pub fn title_case(s: &str) -> String {
    s.split(' ').enumerate().map(|(i, w)| if i > 0 && matches!(w, "of" | "the" | "and" | "in" | "on") { w.to_string() } else { cap(w) }).collect::<Vec<_>>().join(" ")
}

/// Which of `n` wordings to use for an event of this year about these two ids (people, realms, towns: whatever
/// the event is about). A fixed mix of its arguments, so it never draws from the world's random stream and the
/// same record always reads the same.
pub fn pick(year: i64, a: usize, b: usize, n: usize) -> usize {
    if n <= 1 { return 0; }
    let mut x = (year as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (a as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ (b as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 30; x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27; x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x % n as u64) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_agree() {
        assert_eq!(count(1, "town"), "1 town");
        assert_eq!(count(0, "town"), "0 towns");
        assert_eq!(count(2086, "man"), "2,086 men");
        assert_eq!(count(1, "man"), "1 man");
        assert_eq!(count(3, "colony"), "3 colonies");
        assert_eq!(count_words(1, "year"), "one year");
        assert_eq!(count_words(12, "year"), "twelve years");
        assert_eq!(count_words(13, "year"), "13 years");
        for (one, many) in [("ash wolf", "ash wolves"), ("red deer", "red deer"), ("aurochs", "aurochs"), ("phoenix", "phoenixes"), ("ibex", "ibex"),
                            ("ship of the line", "ships of the line"), ("cog", "cogs"), ("wyvern", "wyverns"), ("giant elk", "giant elk")] {
            assert_eq!(plural(one), many);
        }
        for (n, s) in [(1, "1st"), (2, "2nd"), (3, "3rd"), (4, "4th"), (11, "11th"), (12, "12th"), (13, "13th"), (21, "21st"), (102, "102nd")] { assert_eq!(ordinal(n), s); }
    }

    #[test]
    fn articles_follow_the_sound() {
        for (w, want) in [("eagle", "an"), ("orc", "an"), ("isle", "an"), ("independence", "an"), ("Arcane College", "an"), ("alchemist", "an"),
                          ("wolf", "a"), ("unicorn", "a"), ("usurper", "a"), ("one-eyed king", "a"), ("heir", "an"), ("Human", "a"), ("epic", "an")] {
            assert_eq!(article(w), want, "{w}");
        }
        assert_eq!(a("enchanter"), "an enchanter");
    }

    #[test]
    fn entries_open_with_a_capital() {
        assert_eq!(sentence("the Doldun Clans throw back".into()), "The Doldun Clans throw back");
        assert_eq!(sentence("**the Halton Tribe is no more.** Its last town has fallen.".into()), "**The Halton Tribe is no more.** Its last town has fallen.");
        assert_eq!(sentence("**The realm frays.** the Horde of Gornar has grown".into()), "**The realm frays.** The Horde of Gornar has grown");
        assert_eq!(sentence("**the Ninefold Mist Clan is first** now: the richest".into()), "**The Ninefold Mist Clan is first** now: the richest");
        assert_eq!(sentence("King Osard I died of old age, aged 71.".into()), "King Osard I died of old age, aged 71.");
        assert_eq!(sentence(String::new()), "");
    }

    #[test]
    fn plural_names_take_plural_verbs() {
        assert!(is_plural_name("the Doldun Clans"));
        assert!(is_plural_name("the Old Songs"));
        assert!(is_plural_name("the Orcs of Gornar"));
        assert!(!is_plural_name("the Chiefdom of Clans"));
        assert!(!is_plural_name("the Kin of Erilind"));
        assert_eq!(agree("the Doldun Clans", "throws", "throw"), "throw");
        assert_eq!(agree("the Kingdom of Belholm", "throws", "throw"), "throws");
        assert_eq!(poss("the Doldun Clans"), "the Doldun Clans'");
        assert_eq!(poss("Gunrid"), "Gunrid's");
    }

    #[test]
    fn lists_and_titles() {
        assert_eq!(list(&["a".into()]), "a");
        assert_eq!(list(&["a".into(), "b".into(), "c".into()]), "a, b and c");
        assert_eq!(title_case("the straits of normar"), "The Straits of Normar");
        assert_eq!(title_case("gulf of nordun"), "Gulf of Nordun");
    }

    #[test]
    fn a_wording_is_a_function_of_its_event() {
        assert_eq!(pick(120, 7, 9, 4), pick(120, 7, 9, 4));
        assert_eq!(pick(5, 1, 2, 1), 0);
        let mut seen = [0u32; 4];
        for y in 0..400 { seen[pick(y, 3, 11, 4)] += 1; }
        assert!(seen.iter().all(|&n| n > 60), "{seen:?}");
    }
}
