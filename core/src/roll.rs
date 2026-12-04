//! A list indexed by id that can forget.
//!
//! The people and the things of a world are kept in lists indexed by id, and an id is never given twice. A `Vec`
//! holds every one of them for ever, so a world of a hundred thousand years would hold millions of the long dead.
//! A `Roll` is read and written like that `Vec` (`roll[id]`, `push`, `len`), and can drop an entry: its id then
//! reads as a shade, one blank entry that stands for everything forgotten, so nothing that still names the id can
//! fail. `len` stays the next id to be given, which is also how many were ever entered.
//!
//! The rules never ask what is kept: `State::forget_year` (`memory.rs`) drops only what nothing living still reads,
//! so a world grows the same history whether or not anything was dropped.
//!
//! Inside, the entries from `base` on sit in a vector by id, and the few kept from before `base` (the undying, a
//! founder still named) in a short sorted list, so a world that has forgotten nine million people does not keep
//! nine million empty places. Where `base` lies changes no answer.

use std::ops::{Index, IndexMut};

use crate::snapshot::{Bad, Reader, Snap};

/// What a forgotten entry reads as.
pub trait Shade {
    /// The snapshot format from which the list of these is written as a roll; before it, as a plain list.
    const SINCE: u32;
    fn shade() -> Self;
}

pub struct Roll<T: Shade> {
    /// Kept entries with ids below `base`, in id order.
    old: Vec<(usize, Box<T>)>,
    base: usize,
    /// Entries from `base` on, by id; `None` once forgotten.
    v: Vec<Option<Box<T>>>,
    /// What every forgotten id reads as.
    shade: Box<T>,
    /// What a forgotten id is written to: made blank again each time, so nothing written there is ever read back.
    scratch: Box<T>,
    kept: usize,
}

impl<T: Shade> Default for Roll<T> {
    fn default() -> Self { Roll::new() }
}

impl<T: Shade> Roll<T> {
    pub fn new() -> Roll<T> {
        Roll { old: vec![], base: 0, v: vec![], shade: Box::new(T::shade()), scratch: Box::new(T::shade()), kept: 0 }
    }

    /// The next id to be given: how many were ever entered, kept or not.
    pub fn len(&self) -> usize { self.base + self.v.len() }

    pub fn is_empty(&self) -> bool { self.len() == 0 }

    /// The ids of the kept entries, in order, as a list of their own: for a pass that changes the roll as it goes.
    pub fn all(&self) -> Vec<usize> { self.ids().collect() }

    /// How many are kept.
    pub fn count(&self) -> usize { self.kept }

    pub fn push(&mut self, x: T) {
        self.v.push(Some(Box::new(x)));
        self.kept += 1;
    }

    /// The entry, if it is kept: `None` for an id never given and for one forgotten.
    pub fn get(&self, id: usize) -> Option<&T> {
        if id >= self.base { return self.v.get(id - self.base).and_then(|x| x.as_deref()); }
        self.old.binary_search_by_key(&id, |x| x.0).ok().map(|i| &*self.old[i].1)
    }

    pub fn get_mut(&mut self, id: usize) -> Option<&mut T> {
        if id >= self.base { return self.v.get_mut(id - self.base).and_then(|x| x.as_deref_mut()); }
        match self.old.binary_search_by_key(&id, |x| x.0) { Ok(i) => Some(&mut *self.old[i].1), Err(_) => None }
    }

    /// The newest entry, if it is kept.
    pub fn last(&self) -> Option<&T> { self.len().checked_sub(1).and_then(|id| self.get(id)) }

    pub fn has(&self, id: usize) -> bool { self.get(id).is_some() }

    /// The kept entries, in id order.
    pub fn kept(&self) -> impl Iterator<Item = &T> + '_ {
        self.old.iter().map(|x| &*x.1).chain(self.v.iter().filter_map(|x| x.as_deref()))
    }

    pub fn kept_mut(&mut self) -> impl Iterator<Item = &mut T> + '_ {
        self.old.iter_mut().map(|x| &mut *x.1).chain(self.v.iter_mut().filter_map(|x| x.as_deref_mut()))
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> + '_ { self.kept() }
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> + '_ { self.kept_mut() }

    /// The ids of the kept entries, in order.
    pub fn ids(&self) -> impl Iterator<Item = usize> + '_ {
        let base = self.base;
        self.old.iter().map(|x| x.0).chain(self.v.iter().enumerate().filter(|x| x.1.is_some()).map(move |x| base + x.0))
    }

    /// Drop an entry. Its id reads as the shade from now on.
    pub fn forget(&mut self, id: usize) {
        if id >= self.base {
            if let Some(x) = self.v.get_mut(id - self.base) { if x.take().is_some() { self.kept -= 1; } }
        } else if let Ok(i) = self.old.binary_search_by_key(&id, |x| x.0) {
            self.old.remove(i);
            self.kept -= 1;
        }
    }

    /// Close up the places of the forgotten: the vector keeps only the stretch of ids where at least a quarter are
    /// still kept, and the few kept before it move to the short list. Changes no answer.
    pub fn settle(&mut self) {
        let len = self.len();
        let in_v = self.v.iter().filter(|x| x.is_some()).count();
        // walk up from the base, leaving behind kept entries while the stretch ahead is still too empty
        let (mut at, mut left) = (0usize, in_v);
        let mut new_base = self.base;
        while at < self.v.len() && (len - new_base) > 4 * left + 1024 {
            if self.v[at].is_some() { left -= 1; }
            at += 1;
            new_base = self.base + at;
        }
        if at == 0 { return; }
        let base = self.base;
        for (i, x) in self.v.drain(..at).enumerate() {
            if let Some(b) = x { self.old.push((base + i, b)); }
        }
        self.base = new_base;
    }
}

impl<T: Shade> Index<usize> for Roll<T> {
    type Output = T;
    #[inline]
    fn index(&self, id: usize) -> &T {
        if id >= self.base {
            if let Some(Some(x)) = self.v.get(id - self.base) { return x; }
            return &self.shade;
        }
        match self.old.binary_search_by_key(&id, |x| x.0) { Ok(i) => &self.old[i].1, Err(_) => &self.shade }
    }
}

impl<T: Shade> IndexMut<usize> for Roll<T> {
    #[inline]
    fn index_mut(&mut self, id: usize) -> &mut T {
        if id >= self.base {
            if let Some(Some(_)) = self.v.get(id - self.base) { return self.v[id - self.base].as_deref_mut().unwrap(); }
        } else if let Ok(i) = self.old.binary_search_by_key(&id, |x| x.0) {
            return &mut self.old[i].1;
        }
        *self.scratch = T::shade();
        &mut self.scratch
    }
}

/// Written as how many were ever entered, then each kept entry with its id. A snapshot from before layout 4 holds a
/// plain list, every entry kept.
impl<T: Shade + Snap> Snap for Roll<T> {
    fn put(&self, w: &mut Vec<u8>) {
        (self.len() as u64).put(w);
        (self.kept as u64).put(w);
        for id in self.ids() { (id as u64).put(w); self[id].put(w); }
    }
    fn get(r: &mut Reader) -> Result<Self, Bad> {
        let mut roll = Roll::new();
        if r.format < T::SINCE {
            let all = Vec::<T>::get(r)?;
            for x in all { roll.push(x); }
            return Ok(roll);
        }
        let (len, kept) = (u64::get(r)? as usize, u64::get(r)? as usize);
        if kept > len { return Err(Bad); }
        let mut entries: Vec<(usize, Box<T>)> = Vec::with_capacity(kept.min(1 << 20));
        let mut last: Option<usize> = None;
        for _ in 0..kept {
            let id = u64::get(r)? as usize;
            if id >= len || last.is_some_and(|l| id <= l) { return Err(Bad); }
            last = Some(id);
            entries.push((id, Box::new(T::get(r)?)));
        }
        // everything goes to the short list, with the base at the end; `settle` cannot move a base back, so the
        // vector is rebuilt here from the stretch that is at least a quarter kept
        let mut j = 0;
        while j < entries.len() && (len - entries[j].0) > 4 * (entries.len() - j) + 1024 { j += 1; }
        let base = if j < entries.len() { entries[j].0 } else { len };
        let tail = entries.split_off(j);
        roll.old = entries;
        roll.base = base;
        roll.v = (0..len - base).map(|_| None).collect();
        for (id, b) in tail { roll.v[id - base] = Some(b); }
        roll.kept = kept;
        Ok(roll)
    }
}

impl<'a, T: Shade> IntoIterator for &'a Roll<T> {
    type Item = &'a T;
    type IntoIter = Box<dyn Iterator<Item = &'a T> + 'a>;
    fn into_iter(self) -> Self::IntoIter { Box::new(self.kept()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Clone)]
    struct N(i64);
    impl Shade for N { const SINCE: u32 = 3; fn shade() -> Self { N(-1) } }
    impl Snap for N {
        fn put(&self, w: &mut Vec<u8>) { self.0.put(w); }
        fn get(r: &mut Reader) -> Result<Self, Bad> { Ok(N(i64::get(r)?)) }
    }

    /// A roll answers as the list it replaces, a forgotten id reads as the shade, and nothing written to a
    /// forgotten id is read back.
    #[test]
    fn a_roll_forgets_and_still_answers() {
        let mut r: Roll<N> = Roll::new();
        for i in 0..5000 { r.push(N(i)); }
        assert_eq!((r.len(), r.count()), (5000, 5000));
        for i in 0..4000 { if i % 1000 != 7 { r.forget(i); } }
        r.settle();
        assert_eq!((r.len(), r.count()), (5000, 1004));
        assert_eq!(r[7], N(7));
        assert_eq!(r[3007], N(3007));
        assert_eq!(r[8], N(-1));
        assert_eq!(r[4500], N(4500));
        assert_eq!(r[999_999], N(-1));
        assert!(r.get(8).is_none() && r.get(5000).is_none() && r.has(2007));
        r[8] = N(99);
        assert_eq!(r[8], N(-1));
        r[7].0 = 70;
        assert_eq!(r[7], N(70));
        let ids: Vec<usize> = r.ids().collect();
        assert_eq!(&ids[..5], &[7, 1007, 2007, 3007, 4000]);
        assert!(ids.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(r.kept().count(), 1004);
        r.push(N(5000));
        assert_eq!((r.len(), r[5000].clone()), (5001, N(5000)));
        r.forget(7);
        r.forget(7);
        assert_eq!(r.count(), 1004);
    }

    /// Written and read back, a roll is the same roll, wherever its base lay; and a plain list from an older
    /// snapshot reads as a roll with every entry kept.
    #[test]
    fn a_roll_comes_back_from_a_snapshot() {
        let mut r: Roll<N> = Roll::new();
        for i in 0..9000 { r.push(N(i * 3)); }
        for i in 0..8000 { if i % 911 != 0 { r.forget(i); } }
        let mut settled = vec![];
        r.put(&mut settled);
        let mut rd = Reader::over(&settled, 4);
        let back = <Roll<N> as Snap>::get(&mut rd).ok().unwrap();
        assert_eq!((back.len(), back.count()), (r.len(), r.count()));
        assert!(r.ids().eq(back.ids()));
        assert!(r.kept().eq(back.kept()));
        let mut again = vec![];
        back.put(&mut again);
        assert_eq!(settled, again);
        r.settle();
        let mut after = vec![];
        r.put(&mut after);
        assert_eq!(settled, after);
        let mut old = vec![];
        vec![N(1), N(2), N(3)].put(&mut old);
        let mut rd = Reader::over(&old, 2);
        let from_list = <Roll<N> as Snap>::get(&mut rd).ok().unwrap();
        assert_eq!((from_list.len(), from_list.count(), from_list[2].clone()), (3, 3, N(3)));
    }
}
