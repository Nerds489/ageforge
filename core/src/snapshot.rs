//! A world written whole, and read back exactly: every field of `State`, the two generators included, so a world
//! opened from its snapshot and run on is the world that was never closed, bit for bit.
//!
//! A world's record (its seed and every run of years and act of the gods) can always grow it again, but only by
//! growing all of it, and only under the rules that grew it. A snapshot is the world as it stood: reading it takes
//! no years, and it is still the same world under a later build's rules, which then grow its future.
//!
//! The format is this crate's own, with no dependency. Each type writes its fields in the order `snap_structs!`
//! lists them, and reads them back into a struct literal, so a field added to a struct and not to its list does
//! not compile. Numbers are written exactly (floats as their bits), lengths and ids as variable-length integers,
//! and a `&'static str` as its text, found again on reading (`intern`), so no table index of the build is trusted.
//!
//! **Changing the layout.** `SNAPSHOT_FORMAT` names the layout, as `RULES_VERSION` names the rules, and
//! `tests/snapshot.rs` holds the fingerprint of the lists for it. When a struct gains a field: raise
//! `SNAPSHOT_FORMAT`, and list the field as `name (since N = default)`, where N is the new format and `default` is
//! what a world saved before it should hold. Older snapshots (down to `MIN_FORMAT`) then still open. A field that
//! is not part of the world (a timer) is listed as `name [skip value]`: never written, and `value` on reading.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Mutex;

use crate::grid::Grid;
use crate::state::State;

/// The layout a snapshot is written in. Raise it with every change to the lists at the foot of this file.
pub const SNAPSHOT_FORMAT: u32 = 16;
/// The oldest layout this build still reads.
pub const MIN_FORMAT: u32 = 1;

const MAGIC: &[u8; 8] = b"AGEFSNAP";

/// A snapshot that ends early or holds a value no world could: where it was found is in the reader.
pub struct Bad;

/// What a snapshot says of itself before the world in it is read.
#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    pub format: u32,
    /// `layout_hash()` of the build that wrote it.
    pub layout: u64,
    /// The rules the world had last grown under when it was written.
    pub rules: i64,
    pub year: i64,
    /// The caller's own note, kept word for word (the game keeps there which world and how much of its record this is).
    pub tag: String,
}

pub struct Reader<'a> {
    b: &'a [u8],
    at: usize,
    /// The format of the snapshot being read, for fields added since.
    pub format: u32,
}

impl<'a> Reader<'a> {
    /// A reader over bytes written in `format`, for a value written on its own (the tests of a hand-written `Snap`).
    pub fn over(b: &'a [u8], format: u32) -> Reader<'a> { Reader { b, at: 0, format } }
    #[inline]
    fn take(&mut self, n: usize) -> Result<&'a [u8], Bad> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.b.len()).ok_or(Bad)?;
        let s = &self.b[self.at..end];
        self.at = end;
        Ok(s)
    }
    #[inline]
    fn byte(&mut self) -> Result<u8, Bad> {
        let x = *self.b.get(self.at).ok_or(Bad)?;
        self.at += 1;
        Ok(x)
    }
    #[inline]
    fn varint(&mut self) -> Result<u64, Bad> {
        let (mut x, mut shift) = (0u64, 0u32);
        loop {
            let b = self.byte()?;
            if shift == 63 && b > 1 { return Err(Bad); }
            x |= ((b & 0x7f) as u64) << shift;
            if b & 0x80 == 0 { return Ok(x); }
            shift += 7;
            if shift > 63 { return Err(Bad); }
        }
    }
    /// A length: never more than the bytes left could hold, so a damaged length cannot ask for the earth.
    #[inline]
    fn len(&mut self) -> Result<usize, Bad> {
        let n = self.varint()?;
        if n > (self.b.len() - self.at) as u64 { return Err(Bad); }
        Ok(n as usize)
    }
}

#[inline]
fn put_varint(w: &mut Vec<u8>, mut x: u64) {
    while x >= 0x80 { w.push(x as u8 | 0x80); x >>= 7; }
    w.push(x as u8);
}

/// Written into a snapshot and read back out of one, exactly.
pub trait Snap: Sized {
    fn put(&self, w: &mut Vec<u8>);
    fn get(r: &mut Reader) -> Result<Self, Bad>;
}

impl Snap for bool {
    fn put(&self, w: &mut Vec<u8>) { w.push(*self as u8); }
    fn get(r: &mut Reader) -> Result<Self, Bad> { match r.byte()? { 0 => Ok(false), 1 => Ok(true), _ => Err(Bad) } }
}
impl Snap for u8 {
    fn put(&self, w: &mut Vec<u8>) { w.push(*self); }
    fn get(r: &mut Reader) -> Result<Self, Bad> { r.byte() }
}
impl Snap for u32 {
    fn put(&self, w: &mut Vec<u8>) { put_varint(w, *self as u64); }
    fn get(r: &mut Reader) -> Result<Self, Bad> { u32::try_from(r.varint()?).map_err(|_| Bad) }
}
impl Snap for u64 {
    fn put(&self, w: &mut Vec<u8>) { put_varint(w, *self); }
    fn get(r: &mut Reader) -> Result<Self, Bad> { r.varint() }
}
/// An id or a count. `NONE` (the largest) is the commonest id of all, so every value is written one higher, and
/// `NONE` wraps round to a single zero byte.
impl Snap for usize {
    fn put(&self, w: &mut Vec<u8>) { put_varint(w, (*self as u64).wrapping_add(1)); }
    fn get(r: &mut Reader) -> Result<Self, Bad> { Ok(r.varint()?.wrapping_sub(1) as usize) }
}
impl Snap for u128 {
    fn put(&self, w: &mut Vec<u8>) { w.extend_from_slice(&self.to_le_bytes()); }
    fn get(r: &mut Reader) -> Result<Self, Bad> { Ok(u128::from_le_bytes(r.take(16)?.try_into().map_err(|_| Bad)?)) }
}
/// Signed numbers fold their sign into the lowest bit, so small ones of either sign are short.
impl Snap for i64 {
    fn put(&self, w: &mut Vec<u8>) { put_varint(w, ((*self << 1) ^ (*self >> 63)) as u64); }
    fn get(r: &mut Reader) -> Result<Self, Bad> { let x = r.varint()?; Ok((x >> 1) as i64 ^ -((x & 1) as i64)) }
}
impl Snap for i32 {
    fn put(&self, w: &mut Vec<u8>) { (*self as i64).put(w); }
    fn get(r: &mut Reader) -> Result<Self, Bad> { i32::try_from(i64::get(r)?).map_err(|_| Bad) }
}
impl Snap for i16 {
    fn put(&self, w: &mut Vec<u8>) { (*self as i64).put(w); }
    fn get(r: &mut Reader) -> Result<Self, Bad> { i16::try_from(i64::get(r)?).map_err(|_| Bad) }
}
impl Snap for i8 {
    fn put(&self, w: &mut Vec<u8>) { w.push(*self as u8); }
    fn get(r: &mut Reader) -> Result<Self, Bad> { Ok(r.byte()? as i8) }
}
/// A float is its bits: NaN payloads and the sign of zero come back as they went.
impl Snap for f64 {
    fn put(&self, w: &mut Vec<u8>) { w.extend_from_slice(&self.to_bits().to_le_bytes()); }
    fn get(r: &mut Reader) -> Result<Self, Bad> { Ok(f64::from_bits(u64::from_le_bytes(r.take(8)?.try_into().map_err(|_| Bad)?))) }
}
impl Snap for char {
    fn put(&self, w: &mut Vec<u8>) { (*self as u32).put(w); }
    fn get(r: &mut Reader) -> Result<Self, Bad> { char::from_u32(u32::get(r)?).ok_or(Bad) }
}
impl Snap for String {
    fn put(&self, w: &mut Vec<u8>) { put_varint(w, self.len() as u64); w.extend_from_slice(self.as_bytes()); }
    fn get(r: &mut Reader) -> Result<Self, Bad> { let n = r.len()?; std::str::from_utf8(r.take(n)?).map(str::to_owned).map_err(|_| Bad) }
}

/// The longest text and the most different texts a snapshot may ask to be kept for the life of the program. The
/// engine's own are a few hundred short words (kinds, ranks, causes); only a damaged file would ask for more.
const INTERN_LEN: usize = 200;
const INTERN_MAX: usize = 20_000;

/// The one `&'static str` for a text: the first time a text is seen it is kept for the life of the program, and
/// every later reading of the same text gets that one back. The engine compares these by their words, never by
/// their address, so a text read from a snapshot stands for the literal that was written.
fn intern(s: &str) -> Result<&'static str, Bad> {
    static SEEN: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(x) = seen.get(s) { return Ok(x); }
    if s.len() > INTERN_LEN || seen.len() >= INTERN_MAX { return Err(Bad); }
    let x: &'static str = Box::leak(s.to_owned().into_boxed_str());
    seen.insert(x);
    Ok(x)
}

impl Snap for &'static str {
    fn put(&self, w: &mut Vec<u8>) { put_varint(w, self.len() as u64); w.extend_from_slice(self.as_bytes()); }
    fn get(r: &mut Reader) -> Result<Self, Bad> { let n = r.len()?; intern(std::str::from_utf8(r.take(n)?).map_err(|_| Bad)?) }
}

impl<T: Snap> Snap for Option<T> {
    fn put(&self, w: &mut Vec<u8>) { match self { None => w.push(0), Some(x) => { w.push(1); x.put(w); } } }
    fn get(r: &mut Reader) -> Result<Self, Bad> { match r.byte()? { 0 => Ok(None), 1 => Ok(Some(T::get(r)?)), _ => Err(Bad) } }
}
impl<T: Snap> Snap for Box<T> {
    fn put(&self, w: &mut Vec<u8>) { (**self).put(w); }
    fn get(r: &mut Reader) -> Result<Self, Bad> { Ok(Box::new(T::get(r)?)) }
}
impl<T: Snap> Snap for Vec<T> {
    fn put(&self, w: &mut Vec<u8>) { put_varint(w, self.len() as u64); for x in self { x.put(w); } }
    fn get(r: &mut Reader) -> Result<Self, Bad> {
        let n = r.len()?;
        let mut v = Vec::with_capacity(n);
        for _ in 0..n { v.push(T::get(r)?); }
        Ok(v)
    }
}
impl<T: Snap, const N: usize> Snap for [T; N] {
    fn put(&self, w: &mut Vec<u8>) { for x in self { x.put(w); } }
    fn get(r: &mut Reader) -> Result<Self, Bad> {
        let mut v = Vec::with_capacity(N);
        for _ in 0..N { v.push(T::get(r)?); }
        v.try_into().map_err(|_| Bad)
    }
}
impl<T: Snap> Snap for Grid<T> {
    fn put(&self, w: &mut Vec<u8>) { self.h.put(w); self.w.put(w); self.v.put(w); }
    fn get(r: &mut Reader) -> Result<Self, Bad> {
        let (h, w, v) = (usize::get(r)?, usize::get(r)?, Vec::<T>::get(r)?);
        if h.checked_mul(w) != Some(v.len()) { return Err(Bad); }
        Ok(Grid { h, w, v })
    }
}
/// The hashed collections keep no order of their own, so they are written in the order of their keys: one world
/// is one sequence of bytes, whatever order the program's hasher happened to give.
impl<T: Snap + Ord + std::hash::Hash> Snap for HashSet<T> {
    fn put(&self, w: &mut Vec<u8>) {
        let mut all: Vec<&T> = self.iter().collect();
        all.sort();
        put_varint(w, all.len() as u64);
        for x in all { x.put(w); }
    }
    fn get(r: &mut Reader) -> Result<Self, Bad> {
        let n = r.len()?;
        let mut s = HashSet::with_capacity(n);
        for _ in 0..n { s.insert(T::get(r)?); }
        Ok(s)
    }
}
impl<K: Snap + Ord + std::hash::Hash, V: Snap> Snap for HashMap<K, V> {
    fn put(&self, w: &mut Vec<u8>) {
        let mut all: Vec<(&K, &V)> = self.iter().collect();
        all.sort_by(|a, b| a.0.cmp(b.0));
        put_varint(w, all.len() as u64);
        for (k, v) in all { k.put(w); v.put(w); }
    }
    fn get(r: &mut Reader) -> Result<Self, Bad> {
        let n = r.len()?;
        let mut m = HashMap::with_capacity(n);
        for _ in 0..n { let k = K::get(r)?; m.insert(k, V::get(r)?); }
        Ok(m)
    }
}
impl<K: Snap + Ord, V: Snap> Snap for BTreeMap<K, V> {
    fn put(&self, w: &mut Vec<u8>) { put_varint(w, self.len() as u64); for (k, v) in self { k.put(w); v.put(w); } }
    fn get(r: &mut Reader) -> Result<Self, Bad> {
        let n = r.len()?;
        let mut m = BTreeMap::new();
        for _ in 0..n { let k = K::get(r)?; m.insert(k, V::get(r)?); }
        Ok(m)
    }
}

macro_rules! snap_tuples { ($( ( $($t:ident $i:tt),+ ) )*) => { $(
    impl<$($t: Snap),+> Snap for ($($t,)+) {
        fn put(&self, w: &mut Vec<u8>) { $( self.$i.put(w); )+ }
        fn get(r: &mut Reader) -> Result<Self, Bad> { Ok(( $( $t::get(r)?, )+ )) }
    }
)* } }
snap_tuples! { (A 0, B 1) (A 0, B 1, C 2) (A 0, B 1, C 2, D 3) (A 0, B 1, C 2, D 3, E 4) (A 0, B 1, C 2, D 3, E 4, F 5)
               (A 0, B 1, C 2, D 3, E 4, F 5, G 6) (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7) }

macro_rules! snap_put {
    ($me:expr, $w:ident, $f:ident) => { $me.$f.put($w); };
    ($me:expr, $w:ident, $f:ident, skip $s:expr) => {};
}
macro_rules! snap_get {
    ($r:ident) => { Snap::get($r)? };
    ($r:ident, since $v:literal, $d:expr) => { if $r.format >= $v { Snap::get($r)? } else { $d } };
    ($r:ident, skip $s:expr) => { $s };
}
/// The fields of every struct a world is made of, in the order they are written. Reading builds each struct from a
/// literal, so the compiler refuses a list that has fallen behind its struct.
macro_rules! snap_structs {
    ($( $t:path { $( $f:ident $( (since $v:literal = $d:expr) )? $( [skip $s:expr] )? ),* $(,)? } )*) => {
        $(
            impl Snap for $t {
                fn put(&self, w: &mut Vec<u8>) { $( snap_put!(self, w, $f $(, skip $s)?); )* }
                fn get(r: &mut Reader) -> Result<Self, Bad> { Ok(Self { $( $f: snap_get!(r $(, since $v, $d)? $(, skip $s)?), )* }) }
            }
        )*
        /// The lists as written above, as one text: its hash names the layout (`layout_hash`).
        pub const LAYOUT: &str = stringify!($( $t { $( $f $( (since $v) )? ),* } )*);
    };
}

/// A hash of a run of bytes, eight at a time. It guards a snapshot against damage (a torn write, a flipped bit), not
/// against anyone: a save is the player's own file.
pub fn checksum(b: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ b.len() as u64;
    let (words, rest) = b.as_chunks::<8>();
    for c in words {
        h = (h ^ u64::from_le_bytes(*c)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h ^= h >> 32;
    }
    for &x in rest { h = (h ^ x as u64).wrapping_mul(0x100_0000_01b3); }
    h ^ (h >> 29)
}

/// The fingerprint of the layout this build writes: `tests/snapshot.rs` holds it beside `SNAPSHOT_FORMAT`, so a
/// list changed without a new format number fails there.
pub fn layout_hash() -> u64 { checksum(&spaceless(LAYOUT)) }

/// A text without its spaces: how the compiler spaces `stringify!` is its own business and may change between
/// compilers, and the layout must not change with it.
fn spaceless(s: &str) -> Vec<u8> { s.bytes().filter(|b| !b.is_ascii_whitespace()).collect() }

fn read_header<'a>(bytes: &'a [u8]) -> Result<(Header, Reader<'a>), String> {
    if bytes.len() < 16 || &bytes[..8] != MAGIC { return Err("it is not a snapshot of a world".into()); }
    let sum = u64::from_le_bytes(bytes[8..16].try_into().map_err(|_| "it is cut short")?);
    if checksum(&bytes[16..]) != sum { return Err("it is damaged (its checksum does not match)".into()); }
    let mut r = Reader { b: bytes, at: 16, format: 0 };
    let head = (|| -> Result<Header, Bad> {
        Ok(Header { format: u32::get(&mut r)?, layout: u64::get(&mut r)?, rules: i64::get(&mut r)?, year: i64::get(&mut r)?, tag: String::get(&mut r)? })
    })().map_err(|_| "its heading cannot be read".to_string())?;
    r.format = head.format;
    Ok((head, r))
}

/// What a snapshot says of itself, without reading the world in it. Its checksum is verified.
pub fn peek(bytes: &[u8]) -> Result<Header, String> { read_header(bytes).map(|x| x.0) }

impl State {
    /// The world as bytes: everything in it, exactly. `tag` is the caller's own note, returned by `from_snapshot`.
    /// One world gives one sequence of bytes, so two worlds are the same world exactly when their snapshots (under
    /// the same tag) are equal.
    pub fn to_snapshot(&self, tag: &str) -> Vec<u8> {
        let mut w: Vec<u8> = Vec::with_capacity(1 << 20);
        w.extend_from_slice(MAGIC);
        w.extend_from_slice(&[0; 8]);
        SNAPSHOT_FORMAT.put(&mut w);
        layout_hash().put(&mut w);
        crate::RULES_VERSION.put(&mut w);
        self.year.put(&mut w);
        tag.to_string().put(&mut w);
        self.put(&mut w);
        let sum = checksum(&w[16..]);
        w[8..16].copy_from_slice(&sum.to_le_bytes());
        w
    }

    /// The world a snapshot holds, and the snapshot's heading. Refused, with the reason, when the bytes are not a
    /// snapshot, are damaged, or are in a layout this build cannot read. The world is as it was written: nothing is
    /// replayed, nothing is drawn, and nothing is judged. A world the engine grew opens again whatever state the
    /// rules left it in (`check_invariants` is for the rules, not for the reader); the checksum is what guards the
    /// file, and it guards against damage, not against a file made to mislead.
    pub fn from_snapshot(bytes: &[u8]) -> Result<(State, Header), String> {
        let (head, mut r) = read_header(bytes)?;
        if head.format > SNAPSHOT_FORMAT { return Err(format!("it is in layout {}, newer than this build reads ({SNAPSHOT_FORMAT})", head.format)); }
        if head.format < MIN_FORMAT { return Err(format!("it is in layout {}, older than this build reads ({MIN_FORMAT})", head.format)); }
        if head.format == SNAPSHOT_FORMAT && head.layout != layout_hash() {
            return Err(format!("it names layout {} but was written with other lists than this build's", head.format));
        }
        let mut st = State::get(&mut r).map_err(|_| format!("it cannot be read as a world (it fails near byte {} of {})", r.at, bytes.len()))?;
        st.beasts = st.monsters.ids().filter(|&m| st.monsters[m].alive).collect();
        if r.at != bytes.len() { return Err(format!("it holds {} bytes more than a world", bytes.len() - r.at)); }
        if st.year != head.year { return Err(format!("its heading says year {} and its world year {}", head.year, st.year)); }
        Ok((st, head))
    }
}

snap_structs! {
    crate::state::State {
        year, rng, map, res_grid, chars, houses, towns, realms, ruins, used_names, blocked, owner, relation,
        war, truce, duchies, ktitles, breakaways, wars, war_since, weariness, armies, next_army, war_log,
        battles_fought, battle_sides, sieges_won, people_peak, recent_decl, avenge_goal, items, monsters,
        guilds_soc, eco, town_dist, pop_log, sovereign_line, calamity_log, last_cal, gates, gate_history, dungeon_log,
        slain, god_harvest, hero_guilds, acted, people_tier, world_tier, tier_events, rites, hall, myths,
        curses, cycles, materials, watch, corrupted, scar (since 4 = Grid::new(0, 0, -1)), books, ledger, tx, phase_times [skip vec![]], beasts [skip vec![]], ruin_squares [skip vec![]], living,
        deep_sea, works, monument_works, tribes, concord, concord_next, concord_waiting_child, concord_line,
        clans, clan_rivalry, clan_war, clan_truce, first_clan, havens, pirates, pirate_king, pirate_kings,
        piracy, sea_terror, naval_battles, dragon_riders, merges, religions, item_names, greatest,
        stats_defaults, stats_forced, mined, bankruptcies, risings, epidemics, last_pandemic, last_plague, log,
        log_kind, climate, blight, cultures, famines, migrants, grain_moved, mind_rng, policy, ambition_minds,
        doctrine_turns, founded_by, realm_towns, realm_towns_partial, trade (since 3 = Default::default()),
        memory_years (since 4 = crate::memory::HORIZON), forgotten (since 4 = Default::default()),
        named (since 5 = Default::default()), fed_famines (since 8 = [0, 0]), coin_books (since 12 = [0.0; 3]),
        hands (since 13 = Default::default()), store_books (since 15 = [[0.0; 4]; 2]), scratch [skip Default::default()]
    }
    crate::memory::Named { chars, towns, realms }
    crate::memory::Forgotten {
        people, things, entries, minor, kinds, records
    }
    crate::climate::Climate {
        eh, ew, lat, temp, rain, land, cold_sens, dry_sens, wet_sens, flood_sens, plains, desert, trend, osc,
        volc, volc_hemi, tn, pn, dry_run, wet_run, age, pattern, t, p, harvest, eruptions, history
    }
    crate::ecology::Species {
        name, troph, suit, r, size, mythic, prey, tame, danger, extinct, origin, peak
    }
    crate::ecology::Ecology {
        eh, ew, biome, mana, species, pop, alphas, region_names, events
    }
    crate::geography::Land {
        id, name, size, kind, center, found_by
    }
    crate::geography::Map {
        h, w, terrain, mana, landmass, lands, coast, sea_dist, sea_of, sea_names
    }
    crate::heroes::HeroGuild {
        people, net, decisions, lessons, surprise, branch_val, heroes_total, deaths_total, acts, hunts,
        hunt_wins, slain
    }
    crate::legends::Curse {
        kind, source, since, lifted, pos, radius, land, house, item, cycle
    }
    crate::legends::Cycle {
        id, villain, title, landmass, born, power, period, next_return, relic, blade, hero, seer, state,
        monster, ruler, ruler_power, dark_center, dark_radius, ages, kept_at, old_name
    }
    crate::legends::Material {
        kind, name, land, year, cycle, used
    }
    crate::mind::Mlp {
        sizes, w
    }
    crate::agency::Hand {
        seat, since, deed, policy, ambition_set, log, stance (since 16 = None), plot (since 16 = false)
    }
    crate::minds::HouseMind {
        policy, council, matches, generation, lineage, born, history, reigns
    }
    crate::minds::AmbitionMind {
        lin, deep, seed, baseline, chosen, met, unmet
    }
    crate::monsters::Gates {
        open, start, end, lord, lord_name, opener, count
    }
    crate::trade::Market {
        town, stock, price, demand, norm, supply, sold, bought, from, through, told, sales (since 6 = 0.0), purchases (since 6 = 0.0),
        shipped (since 6 = 0.0), way (since 9 = vec![]), by_sea (since 9 = 0), far (since 9 = u32::MAX), busy (since 10 = 0.0),
        top (since 10 = 0), tolls (since 12 = 0.0), short (since 12 = 0.0), coin (since 12 = 0.0)
    }
    crate::trade::League {
        name, founded, ended, seat, members, sea, good, grudge, grudge_until, walled
    }
    crate::trade::SeaMarket {
        sea, price
    }
    crate::trade::Lane {
        from, to, good, links, sea, loads, value, toll, lost, way (since 9 = vec![])
    }
    crate::trade::RealmTrade {
        realm, sold, bought, exports, imports, customs, freight, supplied, partners (since 6 = 0),
        top (since 11 = [crate::people::NONE; crate::trade::LOT_PARTNERS])
    }
    crate::trade::Lot {
        kind, from, to, what, gold, told
    }
    crate::trade::Blight {
        good, land, sea, until
    }
    crate::trade::Trade {
        markets, seas, lanes, realms, world, want, made, used, moved, spoiled, lost, dropped, value, hist, links, closed,
        dearths (since 9 = vec![]), houses (since 10 = vec![]), leagues (since 10 = vec![]), blights (since 11 = vec![]),
        lots (since 11 = vec![]), given (since 11 = Default::default()), gift (since 11 = Default::default()),
        asleep [skip false], quiet [skip false], chart [skip None], lie [skip Default::default()], work [skip Default::default()]
    }
    crate::people::Character {
        id, name, people, realm, female, born, house, father, mother, spouse, children, genetic, latent,
        personality, attrs, prowess, talent, life, classes, level, xp, hp, renown, branch, capstones,
        attributes, skills, legacy, legitimacy, tyranny, regnal, ruled, gift, religion, hero, undead, built,
        disgraced_until, titles, memories, deeds, perks, skill_progress, battle_arts, lost_art, custom, concord,
        health, epithet, duchies, op_bias, view_noise, profession, lordships, happy, relations, rival_ruler,
        hooks, rival, stress, loves, loved_by, vendettas, grief, coping, pet, orientation, affair, items, fame,
        bounty, jailed_until, education, ls_xp, perk_list, practice, tutored, trained_in, marks, clan, element,
        last_deed, rite_ready, peak_cr, seal, merit, party, pending, kills, beyond_ready, posted, beast, merged,
        tongues, high_art, tribe, last_peace, ki, currents, sarts, srank, missions, pirate, ship, haven, infamy,
        marque, resume, guilds, guild_rank, extra, alive, died, cause, home, gold, origin, origin_story,
        birthplace, ambition, ambition_met, ambition_judged, ambition_seen, orphan, orphaned_by, tracked,
        journal, in_trust, former (since 14 = vec![])
    }
    crate::people::House {
        id, name, people, founder, founded, prestige, rulers, track, legacy, origin, cursed, reign_years, mind,
        parent, merchant (since 10 = (0, crate::people::NONE))
    }
    crate::people::Town {
        id, name, realm, culture, pos, pop, wealth, walls, alive, founded, capital, landmass, port, cells,
        magic, soil, granary, food, food_prod, famine, hunger_dead, lord_mod, res_food, res_wealth, jobs,
        jobless, farm_fill, labour_short, skill, arcane, labour_value, income, housing, crowded, stock, cls,
        poverty, econ_mood, bld, relief, coin, garrison, trade_gain, real_income, bullion, burghers, mood_p,
        mood_b, rising, rallied, immune, sick_now, crime, duchy, faith, lord, occupied_by, trade, guard, threat,
        raided, raided_by, raided_year, game, curse_mult, colony, metropole, land_value, seat_grain (since 2 = 0.0), land_food (since 2 = 0.0), fell (since 4 = 0), fed (since 8 = 0.0),
        merchant_grain (since 15 = 0.0)
    }
    crate::people::Epidemic {
        name, start, fatality, spread, great, deaths, at_risk, wave, first, again, towns, front, end
    }
    crate::people::Realm {
        id, people, name, short, rank, gov, law, color, ruler, house, regnal, reigns, place, extinct,
        growth_mult, tax_now, gold, crown_law, tolerant, expansionist, agenda, agenda_for, maa, army_power,
        garrison_bonus, aggr, reform, agreement, great_works, held, home_land, known, overlord, vassal_limit,
        domain_limit, over_vassals, domain_penalty, last_stand, security, realm_tier, fear_until, corrupt_seats,
        done, great, tax_relief, regent, taken, lost, civil_wars, physician, parent, founded_year, ended,
        battle_mult, warships, ship_tier, allies, factions, faction_since, ultimatum_cooldown, council,
        council_for, econ_distress, corruption, collect, tax_mult, surtax, levy, income, real_gdp, credit,
        defaults, rate, money, trade_val, trade_net, partners, trade_protectionist, last_forced, last_default,
        mint_skill, sector_boost, econ_prev_gdp, goods, market, treasury, soulstones, dragonbone, potions, arms,
        made, court, court_mod, bodyguard, faith, persecuting, mods, parts, scrolls, scroll_power, top_scroll,
        bound_share, trade_shock, dragons, merchants, blockaded, colonies, discoveries, supplied (since 7 = 0), public_grain (since 15 = 0.0)
    }
    crate::people::Court {
        since, grandeur, amen, pos, kind, events
    }
    crate::people::Culture {
        people, era, innovations, learned, progress, focus, traditions, culture_points, trend, golden, dark,
        history
    }
    crate::people::Duchy {
        name, holder, kt, since, land, ctrl
    }
    crate::people::KTitle {
        name, ctrl
    }
    crate::people::War {
        attacker, defender, cb, goal_duchy, subjugate, freedom, claimant, start, score, avenge
    }
    crate::people::Army {
        id, realm, pos, men, quality, commander, morale, siege, rebel, rebel_of, home, name, why, done
    }
    crate::people::Item {
        name, rarity, year, origin, special, note, bonus, desc, enchants, kind, maker, enchanter, value,
        mat_index, bearers, held_for, keeper
    }
    crate::people::Monster {
        kind, name, pos, alive, base, power, hoard, born, sleep_until, last_said, items, landmass, world,
        slain_by, lifespan, adult_base, parents, generation, children, title, kills, traits, size, temper,
        settled, game0, hungry, tributaries, wrath, fled, fled_told, wild_ready, gate, crashed, sea, spilled,
        bounties, species, eco_cell, cycle, sealed, gone (since 5 = 0)
    }
    crate::people::SocGuild {
        id, name, kind, people, members, master, gold, masters
    }
    crate::people::Religion {
        id, name, deity, tenets, founder, founded, people, parent, holy_site, peak, followers, dead
    }
    crate::people::Reign {
        id, start, end, how, epithet, legit, tyranny
    }
    crate::people::Ruin {
        name, pos, riches, depth, loot, kind, floors, grand, floor, conquered, conquests, minis, boss, reinfest,
        stocked, made (since 5 = 0)
    }
    crate::rng::Pcg64 {
        state, inc
    }
    crate::sea::Haven {
        name, pos, land, founded
    }
    crate::shinobi::Clan {
        id, name, pos, members, head, heads, gold, won, lost, pact, kill_year, standing, holds
    }
    crate::tongues::Tribe {
        element, name, pos, members, chief, chiefs
    }
    crate::tongues::ConcordLife {
        id, born, element, need, revealed, died, deeds
    }
    crate::wardens::Party {
        id, name, members, rank, landmass, formed, done, lost
    }
    crate::wardens::Quest {
        id, kind, title, danger, rank, reward, landmass, pos, target, posted, expires, taken
    }
    crate::wardens::Hall {
        parties, quests, next_q, next_p, log
    }
    crate::works::Work {
        id, kind, title, maker, year, subject, quality, realm, town, house, holder, hero, sector, faith, field,
        copies, lost, ruin, history
    }
}

#[cfg(test)]
mod tests {
    use super::{Bad, Reader, Snap};

    #[derive(Debug, PartialEq)]
    struct Before { a: u32, name: String }
    #[derive(Debug, PartialEq)]
    struct After { a: u32, added: f64, name: String, timer: u8 }
    snap_structs! {
        Before { a, name }
        After { a, added (since 2 = 7.5), name, timer [skip 9] }
    }

    /// A field added in a later layout: a snapshot written before it opens with the field's stated default, and one
    /// written since opens with what was written. A skipped field is never written.
    #[test]
    fn a_field_added_since_reads_its_default_from_an_older_snapshot() {
        let mut old = vec![];
        Before { a: 4, name: "x".into() }.put(&mut old);
        let mut r = Reader { b: &old, at: 0, format: 1 };
        assert_eq!(After::get(&mut r).ok(), Some(After { a: 4, added: 7.5, name: "x".into(), timer: 9 }));
        let mut new = vec![];
        After { a: 4, added: 1.25, name: "x".into(), timer: 3 }.put(&mut new);
        assert_eq!(new.len(), old.len() + 8);
        let mut r = Reader { b: &new, at: 0, format: 2 };
        assert_eq!(After::get(&mut r).ok(), Some(After { a: 4, added: 1.25, name: "x".into(), timer: 9 }));
        assert_eq!(super::spaceless(LAYOUT), b"Before{a,name}After{a,added(since2),name,timer}");
    }

    #[test]
    fn numbers_come_back_as_they_went() {
        fn there_and_back<T: Snap + PartialEq + std::fmt::Debug>(x: T) {
            let mut w = vec![];
            x.put(&mut w);
            let mut r = Reader { b: &w, at: 0, format: 1 };
            assert_eq!(T::get(&mut r).ok(), Some(x));
            assert_eq!(r.at, w.len());
        }
        for x in [0i64, 1, -1, 63, -64, 64, i64::MAX, i64::MIN] { there_and_back(x); }
        for x in [0usize, 1, 127, 128, usize::MAX - 1, usize::MAX] { there_and_back(x); }
        for x in [0u64, u64::MAX] { there_and_back(x); }
        for x in [0.0f64, -0.0, 1.5, f64::MAX, f64::MIN_POSITIVE, f64::INFINITY] { there_and_back(x.to_bits()); there_and_back((x, x.to_bits())); }
        let mut w = vec![];
        f64::NAN.put(&mut w);
        (-0.0f64).put(&mut w);
        let mut r = Reader { b: &w, at: 0, format: 1 };
        assert!(matches!(f64::get(&mut r), Ok(x) if x.to_bits() == f64::NAN.to_bits()));
        assert!(matches!(f64::get(&mut r), Ok(x) if x.to_bits() == (-0.0f64).to_bits()));
        there_and_back((u128::MAX - 5, i32::MIN, i16::MIN, -7i8, 'é', true));
        there_and_back((Some(vec![(1usize, "kind", [0.5f64; 3])]), None::<String>, Box::new(3u32)));
        // usize::MAX, the engine's NONE, is one byte
        let mut w = vec![];
        usize::MAX.put(&mut w);
        assert_eq!(w, [0]);
        // a length longer than the bytes left is refused before anything is reserved for it
        let mut r = Reader { b: &[0xff, 0xff, 0xff, 0x7f, 1, 2], at: 0, format: 1 };
        assert!(matches!(Vec::<u8>::get(&mut r), Err(Bad)));
    }
}
