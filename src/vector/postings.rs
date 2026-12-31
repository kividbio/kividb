// TAG and NUMERIC postings: which documents hold which tag, and which hold a
// number in a range, without reading the documents.
//
// Each document an index covers is given a small number, its id, for as long
// as it is in the index: ids are what the sets below hold, so that a set of
// documents is a bitmap or a sorted list of `u32`s, and two of them are
// intersected word by word. A TAG field keeps, for each tag, the set of
// documents that hold it; a NUMERIC field keeps its values sorted, so that a
// range is read off in order. Both keep what each document put in, so that a
// document written again, or gone, is taken out of exactly the sets it was in.
//
// A query's TAG and NUMERIC clauses, and `AND`, `OR` and `NOT` of them, are
// then a set of ids computed from these (see `commands::search::plan`),
// instead of a filter tried on every document. An index without a TAG or a
// NUMERIC field keeps none of this; it gives out ids only if it has a TEXT
// field, whose index (`text`) is in terms of them.
//
// What a document holds is read as the filter reads it (`filter::eval`): a
// TAG value split at the field's separator, trimmed, lower-cased unless the
// field is CASESENSITIVE; a NUMERIC value as the number its text parses to.
// The two must agree, or a query would answer differently with postings than
// without them.

use super::{FieldType, SchemaField};
use crate::cpus::BuilderExt as _;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

/// A node of a graph whose document id is not known (yet): see
/// [`super::HnswNode::doc`].
pub const NO_DOC: u32 = u32::MAX;

// ── Bitmaps ──────────────────────────────────────────────────────────────────

/// A set of document ids: one bit each (`Dense`), or, for a set of few ids
/// read off postings for a query, the ids in a sorted list (`Sparse`).
///
/// A query's sets are of ids up to the index's largest: as bits, a set of
/// 150 documents among 4,000,000 is 500 KB that every intersection, count
/// and walk goes through word by word, a dozen times a query (#1162). As a
/// list it costs what it holds. A list grows into bits once it holds more
/// than [`SPARSE_MOST`] ids; an intersection with a list is a list.
#[derive(Clone, Debug)]
pub struct Bits {
    repr: Repr,
}

#[derive(Clone, Debug)]
enum Repr {
    Dense(Vec<u64>),
    Sparse(Vec<u32>),
}

impl Default for Bits {
    fn default() -> Self {
        Self {
            repr: Repr::Dense(Vec::new()),
        }
    }
}

/// The most ids a set read off postings is kept as a list with.
pub const SPARSE_MOST: usize = 4096;

impl PartialEq for Bits {
    fn eq(&self, other: &Self) -> bool {
        self.iter().eq(other.iter())
    }
}

impl Bits {
    pub fn new() -> Self {
        Self::default()
    }

    /// The set of `ids`, which are in increasing order, each once.
    pub fn from_sorted(ids: Vec<u32>) -> Self {
        debug_assert!(ids.windows(2).all(|w| w[0] < w[1]));
        Self {
            repr: Repr::Sparse(ids),
        }
    }

    /// `ids` (in any order, repeats allowed) put in: as a list if this set
    /// holds nothing yet and they are few, one bit each otherwise.
    pub fn or_ids(&mut self, mut ids: Vec<u32>) {
        let unset = matches!(&self.repr, Repr::Dense(words) if words.is_empty());
        if unset && ids.len() <= SPARSE_MOST {
            ids.sort_unstable();
            ids.dedup();
            self.repr = Repr::Sparse(ids);
        } else {
            for id in ids {
                self.set(id);
            }
        }
    }

    /// Room for ids below `ids` without growing, if the set is a bitmap: a
    /// set written in no order of id then sets every bit in place.
    pub fn reserve_ids(&mut self, ids: usize) {
        if let Repr::Dense(words) = &mut self.repr {
            let want = ids.div_ceil(64);
            if words.len() < want {
                words.resize(want, 0);
            }
        }
    }

    /// Whether the set is a list of ids rather than a bitmap.
    pub fn is_list(&self) -> bool {
        matches!(self.repr, Repr::Sparse(_))
    }

    /// The same set as a bitmap: for a caller that tests many ids against
    /// it, one bit each instead of a binary search each.
    pub fn to_bitmap(&self) -> Bits {
        let mut out = self.clone();
        out.words_mut();
        out
    }

    /// Whether `tests` ids looked up one at a time (`get`, `set`, `unset`),
    /// all below `below`, cost a list's binary searches that a bitmap of
    /// them would save: a list, and a test or more for each word the bitmap
    /// takes. A set of 667 ids among 2,000 tried 2,000 times is a bitmap of
    /// 32 words; one of 150 among 4,000,000 tried 1,000 times stays a list.
    pub fn bitmap_pays(&self, tests: usize, below: usize) -> bool {
        self.is_list() && tests >= below.div_ceil(64)
    }

    /// The largest id held.
    pub fn last(&self) -> Option<u32> {
        match &self.repr {
            Repr::Sparse(ids) => ids.last().copied(),
            Repr::Dense(words) => words
                .iter()
                .rposition(|&w| w != 0)
                .map(|w| w as u32 * 64 + 63 - words[w].leading_zeros()),
        }
    }

    /// Make the set a bitmap with room for ids below `below`: for a caller
    /// about to set and unset many ids, a bit each.
    pub fn make_bitmap(&mut self, below: usize) {
        self.words_mut();
        self.reserve_ids(below);
    }

    /// The words of the bitmap, the list turned into one first.
    fn words_mut(&mut self) -> &mut Vec<u64> {
        if let Repr::Sparse(ids) = &self.repr {
            let mut words = vec![0u64; ids.last().map_or(0, |&id| id as usize / 64 + 1)];
            for &id in ids {
                words[id as usize / 64] |= 1 << (id % 64);
            }
            self.repr = Repr::Dense(words);
        }
        match &mut self.repr {
            Repr::Dense(words) => words,
            Repr::Sparse(_) => unreachable!("turned into words above"),
        }
    }

    // `set`, `unset` and `get` run on every indexed write and merge step,
    // where the set is a bitmap: that case is inlined, the rest is not.
    #[inline(always)]
    pub fn set(&mut self, id: u32) {
        if let Repr::Dense(words) = &mut self.repr {
            let (w, b) = ((id / 64) as usize, id % 64);
            if let Some(word) = words.get_mut(w) {
                *word |= 1 << b;
                return;
            }
        }
        self.set_beyond(id);
    }

    /// [`Self::set`] of an id past the bitmap's words, or into a list.
    #[cold]
    #[inline(never)]
    fn set_beyond(&mut self, id: u32) {
        let words = match &mut self.repr {
            Repr::Dense(words) => words,
            Repr::Sparse(ids) => {
                if let Err(at) = ids.binary_search(&id) {
                    ids.insert(at, id);
                }
                if ids.len() > SPARSE_MOST {
                    self.words_mut();
                }
                return;
            }
        };
        let (w, b) = ((id / 64) as usize, id % 64);
        if w >= words.len() {
            words.resize(w + 1, 0);
        }
        words[w] |= 1 << b;
    }

    #[inline(always)]
    pub fn unset(&mut self, id: u32) {
        match &mut self.repr {
            Repr::Dense(words) => {
                let (w, b) = ((id / 64) as usize, id % 64);
                if let Some(word) = words.get_mut(w) {
                    *word &= !(1 << b);
                }
            }
            Repr::Sparse(ids) => Self::unset_listed(ids, id),
        }
    }

    #[cold]
    #[inline(never)]
    fn unset_listed(ids: &mut Vec<u32>, id: u32) {
        if let Ok(at) = ids.binary_search(&id) {
            ids.remove(at);
        }
    }

    #[inline(always)]
    pub fn get(&self, id: u32) -> bool {
        match &self.repr {
            Repr::Dense(words) => {
                let (w, b) = ((id / 64) as usize, id % 64);
                words.get(w).is_some_and(|word| word & (1 << b) != 0)
            }
            Repr::Sparse(ids) => Self::get_listed(ids, id),
        }
    }

    #[inline(never)]
    fn get_listed(ids: &[u32], id: u32) -> bool {
        ids.binary_search(&id).is_ok()
    }

    pub fn count(&self) -> usize {
        match &self.repr {
            Repr::Dense(words) => words.iter().map(|w| w.count_ones() as usize).sum(),
            Repr::Sparse(ids) => ids.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        match &self.repr {
            Repr::Dense(words) => words.iter().all(|w| *w == 0),
            Repr::Sparse(ids) => ids.is_empty(),
        }
    }

    /// Keep the ids `other` holds too. With a list on either side, a list.
    pub fn and_with(&mut self, other: &Bits) {
        if let (Repr::Dense(_), Repr::Sparse(theirs)) = (&self.repr, &other.repr) {
            let mine: Vec<u32> = theirs.iter().copied().filter(|&id| self.get(id)).collect();
            self.repr = Repr::Sparse(mine);
            return;
        }
        match (&mut self.repr, &other.repr) {
            (Repr::Sparse(ids), _) => ids.retain(|&id| other.get(id)),
            (Repr::Dense(_), Repr::Sparse(_)) => unreachable!("a list, above"),
            (Repr::Dense(words), Repr::Dense(theirs)) => {
                words.truncate(theirs.len());
                for (a, b) in words.iter_mut().zip(theirs) {
                    *a &= b;
                }
            }
        }
    }

    pub fn or_with(&mut self, other: &Bits) {
        match &other.repr {
            Repr::Sparse(theirs) => {
                for &id in theirs {
                    self.set(id);
                }
            }
            Repr::Dense(theirs) => {
                let words = self.words_mut();
                if theirs.len() > words.len() {
                    words.resize(theirs.len(), 0);
                }
                for (a, b) in words.iter_mut().zip(theirs) {
                    *a |= b;
                }
            }
        }
    }

    /// Take out of this set every id that is in `other`.
    pub fn and_not(&mut self, other: &Bits) {
        match (&mut self.repr, &other.repr) {
            (Repr::Sparse(ids), _) => ids.retain(|&id| !other.get(id)),
            (Repr::Dense(words), Repr::Sparse(theirs)) => {
                for &id in theirs {
                    if let Some(word) = words.get_mut(id as usize / 64) {
                        *word &= !(1 << (id % 64));
                    }
                }
            }
            (Repr::Dense(words), Repr::Dense(theirs)) => {
                for (a, b) in words.iter_mut().zip(theirs) {
                    *a &= !b;
                }
            }
        }
    }

    /// Keep only the ids `keep` says yes to: each asked once, in increasing
    /// order.
    pub fn retain(&mut self, mut keep: impl FnMut(u32) -> bool) {
        match &mut self.repr {
            Repr::Sparse(ids) => ids.retain(|&id| keep(id)),
            Repr::Dense(words) => {
                for (w, word) in words.iter_mut().enumerate() {
                    let mut rest = *word;
                    while rest != 0 {
                        let b = rest.trailing_zeros();
                        rest &= rest - 1;
                        if !keep(w as u32 * 64 + b) {
                            *word &= !(1 << b);
                        }
                    }
                }
            }
        }
    }

    /// The ids, in increasing order.
    pub fn iter(&self) -> BitsIter<'_> {
        match &self.repr {
            Repr::Sparse(ids) => BitsIter::Sparse(ids.iter()),
            Repr::Dense(words) => BitsIter::Dense {
                words,
                at: 0,
                rest: words.first().copied().unwrap_or(0),
            },
        }
    }

    /// Bytes held.
    pub fn bytes(&self) -> usize {
        match &self.repr {
            Repr::Dense(words) => words.capacity() * 8,
            Repr::Sparse(ids) => ids.capacity() * 4,
        }
    }
}

/// [`Bits::iter`].
pub enum BitsIter<'a> {
    Sparse(std::slice::Iter<'a, u32>),
    Dense {
        words: &'a [u64],
        /// The word `rest` is what is left of.
        at: usize,
        rest: u64,
    },
}

impl Iterator for BitsIter<'_> {
    type Item = u32;

    #[inline]
    fn next(&mut self) -> Option<u32> {
        match self {
            BitsIter::Sparse(ids) => ids.next().copied(),
            BitsIter::Dense { words, at, rest } => loop {
                if *rest != 0 {
                    let b = rest.trailing_zeros();
                    *rest &= *rest - 1;
                    return Some(*at as u32 * 64 + b);
                }
                *at += 1;
                *rest = *words.get(*at)?;
            },
        }
    }
}

/// The documents that hold one tag: one, held in place (a tag of one
/// document, an e-mail address, an identifier: a list of one was an
/// allocation of its own, #761); a sorted list while they are few; a bitmap
/// once the list would be the larger of the two.
#[derive(Debug, Clone)]
enum IdSet {
    One(u32),
    Sparse(Vec<u32>),
    Dense { bits: Bits, len: usize },
}

impl Default for IdSet {
    fn default() -> Self {
        IdSet::Sparse(Vec::new())
    }
}

impl IdSet {
    fn len(&self) -> usize {
        match self {
            IdSet::One(_) => 1,
            IdSet::Sparse(ids) => ids.len(),
            IdSet::Dense { len, .. } => *len,
        }
    }

    /// Add `id`. `slots` is how many ids there are, which a bitmap costs.
    fn insert(&mut self, id: u32, slots: usize) {
        match self {
            IdSet::One(one) => {
                if *one != id {
                    *self = IdSet::Sparse(vec![(*one).min(id), (*one).max(id)]);
                }
            }
            IdSet::Sparse(ids) if ids.is_empty() => *self = IdSet::One(id),
            IdSet::Sparse(ids) => {
                if let Err(at) = ids.binary_search(&id) {
                    ids.insert(at, id);
                }
                // A list of n ids costs 32n bits; a bitmap one bit a slot.
                if ids.len() >= 64 && ids.len() * 32 > slots {
                    let mut bits = Bits::new();
                    for &id in ids.iter() {
                        bits.set(id);
                    }
                    *self = IdSet::Dense {
                        len: ids.len(),
                        bits,
                    };
                }
            }
            IdSet::Dense { bits, len } => {
                if !bits.get(id) {
                    bits.set(id);
                    *len += 1;
                }
            }
        }
    }

    fn remove(&mut self, id: u32, slots: usize) {
        match self {
            IdSet::One(one) => {
                if *one == id {
                    *self = IdSet::Sparse(Vec::new());
                }
            }
            IdSet::Sparse(ids) => {
                if let Ok(at) = ids.binary_search(&id) {
                    ids.remove(at);
                }
                if let [one] = ids[..] {
                    *self = IdSet::One(one);
                }
            }
            IdSet::Dense { bits, len } => {
                if bits.get(id) {
                    bits.unset(id);
                    *len -= 1;
                }
                // Back to a list well below the point it became a bitmap, so
                // that a set at the boundary does not flip back and forth.
                if *len * 64 < slots {
                    *self = IdSet::Sparse(bits.iter().collect());
                }
            }
        }
    }

    fn or_into(&self, out: &mut Bits) {
        match self {
            IdSet::One(id) => out.set(*id),
            IdSet::Sparse(ids) => ids.iter().for_each(|&id| out.set(id)),
            IdSet::Dense { bits, .. } => out.or_with(bits),
        }
    }

    fn bytes(&self) -> usize {
        match self {
            IdSet::One(_) => 0,
            IdSet::Sparse(ids) => ids.capacity() * 4,
            IdSet::Dense { bits, .. } => bits.bytes(),
        }
    }
}

// ── TAG ──────────────────────────────────────────────────────────────────────

/// What one document put into a TAG field: the ids of its tags.
#[derive(Debug, Clone, Default)]
enum Held {
    #[default]
    Nothing,
    One(u32),
    Many(Box<[u32]>),
}

impl Held {
    fn from_vec(mut tags: Vec<u32>) -> Self {
        tags.sort_unstable();
        tags.dedup();
        match tags.as_slice() {
            [] => Held::Nothing,
            [one] => Held::One(*one),
            _ => Held::Many(tags.into_boxed_slice()),
        }
    }

    fn as_slice(&self) -> &[u32] {
        match self {
            Held::Nothing => &[],
            Held::One(one) => std::slice::from_ref(one),
            Held::Many(many) => many,
        }
    }
}

#[derive(Debug, Clone)]
struct TagPostings {
    separator: char,
    case_sensitive: bool,
    /// Tag → its number, by which the sets and documents refer to it: the
    /// numbers, found by the hash of their tag's text, which is in `tags`.
    /// It was a map from a copy of the text: with a tag to a document (an
    /// e-mail address), a second allocation of every tag (#761).
    hasher: ahash::RandomState,
    numbers: hashbrown::HashTable<u32>,
    /// By tag number: the tag and the documents holding it. A tag no
    /// document holds any more gives its number back (`free`).
    tags: Vec<(Box<str>, IdSet)>,
    free: Vec<u32>,
    /// By document id: what it holds.
    docs: Vec<Held>,
}

impl TagPostings {
    fn new(separator: char, case_sensitive: bool) -> Self {
        Self {
            separator,
            case_sensitive,
            hasher: ahash::RandomState::new(),
            numbers: hashbrown::HashTable::new(),
            tags: Vec::new(),
            free: Vec::new(),
            docs: Vec::new(),
        }
    }

    /// The number of tag `tag`, if a document holds it.
    fn number(&self, tag: &str) -> Option<u32> {
        let hash = self.hasher.hash_one(tag);
        self.numbers
            .find(hash, |&n| &*self.tags[n as usize].0 == tag)
            .copied()
    }

    /// The tags of a value, as `filter::eval` reads them.
    fn parse(&self, value: Option<&[u8]>) -> Vec<String> {
        let Some(text) = value.and_then(|v| std::str::from_utf8(v).ok()) else {
            return Vec::new();
        };
        super::filter::split_tags(text, self.separator)
            .map(|tag| {
                if self.case_sensitive {
                    tag.to_string()
                } else {
                    tag.to_lowercase()
                }
            })
            .collect()
    }

    fn number_of(&mut self, tag: String) -> u32 {
        let hash = self.hasher.hash_one(tag.as_str());
        if let Some(&n) = self
            .numbers
            .find(hash, |&n| *self.tags[n as usize].0 == *tag)
        {
            return n;
        }
        let tag: Box<str> = tag.into_boxed_str();
        let n = match self.free.pop() {
            Some(n) => {
                self.tags[n as usize] = (tag, IdSet::default());
                n
            }
            None => {
                self.tags.push((tag, IdSet::default()));
                (self.tags.len() - 1) as u32
            }
        };
        let (tags, hasher) = (&self.tags, &self.hasher);
        self.numbers
            .insert_unique(hash, n, |&n| hasher.hash_one(&*tags[n as usize].0));
        n
    }

    fn set(&mut self, doc: u32, value: Option<&[u8]>, slots: usize) {
        let tags = self.parse(value);
        let numbers: Vec<u32> = tags.into_iter().map(|t| self.number_of(t)).collect();
        let new = Held::from_vec(numbers);
        let at = doc as usize;
        if at >= self.docs.len() {
            self.docs.resize(at + 1, Held::Nothing);
        }
        let old = std::mem::replace(&mut self.docs[at], new);
        let new = self.docs[at].as_slice().to_vec();
        for &n in old.as_slice() {
            if !new.contains(&n) {
                self.drop_from(n, doc, slots);
            }
        }
        for &n in &new {
            if !old.as_slice().contains(&n) {
                self.tags[n as usize].1.insert(doc, slots);
            }
        }
    }

    fn drop_from(&mut self, n: u32, doc: u32, slots: usize) {
        let set = &mut self.tags[n as usize].1;
        set.remove(doc, slots);
        if set.len() == 0 {
            self.release(n);
        }
    }

    fn release(&mut self, n: u32) {
        let hash = self.hasher.hash_one(&*self.tags[n as usize].0);
        if let Ok(entry) = self.numbers.find_entry(hash, |&other| other == n) {
            entry.remove();
            self.tags[n as usize] = Default::default();
            self.free.push(n);
        }
    }

    fn clear(&mut self, doc: u32, slots: usize) {
        if let Some(held) = self.docs.get_mut(doc as usize) {
            let old = std::mem::take(held);
            for &n in old.as_slice() {
                self.drop_from(n, doc, slots);
            }
        }
    }

    /// The documents holding any of `values`, or a tag starting with any of
    /// `prefixes`.
    fn any_of(&self, values: &[String], prefixes: &[String], out: &mut Bits) {
        // One tag whose set is a bitmap already: a copy of that bitmap. It
        // is one because more than one id in 32 holds the tag, so the bitmap
        // is small for what it holds; a list made of it would be read bit by
        // bit and sorted, and each later test of an id against it would be a
        // binary search instead of a bit.
        if prefixes.is_empty()
            && let [value] = values
            && let Some(n) = self.number(value)
            && let IdSet::Dense { bits, .. } = &self.tags[n as usize].1
            && out.is_empty()
        {
            *out = bits.clone();
            return;
        }
        // Few: as a list, read off the sets' own lists.
        if self.most_of(values, prefixes) <= SPARSE_MOST {
            let mut ids = Vec::new();
            let mut take = |set: &IdSet| match set {
                IdSet::One(id) => ids.push(*id),
                IdSet::Sparse(list) => ids.extend_from_slice(list),
                IdSet::Dense { bits, .. } => ids.extend(bits.iter()),
            };
            for value in values {
                if let Some(n) = self.number(value) {
                    take(&self.tags[n as usize].1);
                }
            }
            if !prefixes.is_empty() {
                for &n in self.numbers.iter() {
                    let (tag, set) = &self.tags[n as usize];
                    if prefixes.iter().any(|p| tag.starts_with(p.as_str())) {
                        take(set);
                    }
                }
            }
            out.or_ids(ids);
            return;
        }
        for value in values {
            if let Some(n) = self.number(value) {
                self.tags[n as usize].1.or_into(out);
            }
        }
        if !prefixes.is_empty() {
            for &n in self.numbers.iter() {
                let (tag, set) = &self.tags[n as usize];
                if prefixes.iter().any(|p| tag.starts_with(p.as_str())) {
                    set.or_into(out);
                }
            }
        }
    }

    /// At most how many documents [`Self::any_of`] gives: the sizes of the
    /// sets it joins (a document in two of them is counted twice).
    fn most_of(&self, values: &[String], prefixes: &[String]) -> usize {
        let mut most = 0usize;
        for value in values {
            if let Some(n) = self.number(value) {
                most = most.saturating_add(self.tags[n as usize].1.len());
            }
        }
        if !prefixes.is_empty() {
            for &n in self.numbers.iter() {
                let (tag, set) = &self.tags[n as usize];
                if prefixes.iter().any(|p| tag.starts_with(p.as_str())) {
                    most = most.saturating_add(set.len());
                }
            }
        }
        most
    }

    /// Keep the documents of `ids` that [`Self::any_of`] would give: those
    /// holding one of `values`, or a tag starting with one of `prefixes`.
    /// Each document's own tags are looked at, which it holds exactly when
    /// it is in their sets.
    fn keep_any_of(&self, values: &[String], prefixes: &[String], ids: &mut Bits) {
        let numbers: Vec<u32> = values.iter().filter_map(|v| self.number(v)).collect();
        if numbers.is_empty() && prefixes.is_empty() {
            *ids = Bits::new();
            return;
        }
        ids.retain(|id| {
            let held = self.docs.get(id as usize).map_or(&[][..], Held::as_slice);
            held.iter().any(|n| {
                numbers.contains(n)
                    || prefixes
                        .iter()
                        .any(|p| self.tags[*n as usize].0.starts_with(p.as_str()))
            })
        });
    }

    fn bytes(&self) -> usize {
        let tags: usize = self.tags.capacity() * std::mem::size_of::<(Box<str>, IdSet)>()
            + self
                .tags
                .iter()
                .map(|(tag, set)| tag.len() + set.bytes())
                .sum::<usize>();
        let numbers = self.numbers.capacity() * (std::mem::size_of::<u32>() + 1);
        let docs = self.docs.capacity() * std::mem::size_of::<Held>()
            + self
                .docs
                .iter()
                .map(|h| match h {
                    Held::Many(m) => m.len() * 4,
                    _ => 0,
                })
                .sum::<usize>();
        tags + numbers + docs
    }
}

// ── NUMERIC ──────────────────────────────────────────────────────────────────

/// `v` as a key that sorts as the number does. Minus zero is zero: the two
/// are equal to a comparison, and so to a range.
#[inline]
fn order_key(v: f64) -> u64 {
    let v = if v == 0.0 { 0.0 } else { v };
    let bits = v.to_bits();
    if bits >> 63 == 1 {
        !bits
    } else {
        bits | (1 << 63)
    }
}

/// The order keys a range of values runs between, its ends included or
/// not: `None` for a range that holds no value (a NaN end, or ends that
/// cross).
fn order_bounds(
    lo: f64,
    lo_exclusive: bool,
    hi: f64,
    hi_exclusive: bool,
) -> Option<((u64, u32), (u64, u32))> {
    if lo.is_nan() || hi.is_nan() {
        return None;
    }
    let start = match (order_key(lo), lo_exclusive) {
        (k, false) => (k, 0),
        (u64::MAX, true) => return None,
        (k, true) => (k + 1, 0),
    };
    let end = match (order_key(hi), hi_exclusive) {
        (k, false) => (k, u32::MAX),
        (0, true) => return None,
        (k, true) => (k - 1, u32::MAX),
    };
    (start <= end).then_some((start, end))
}

/// The (value, document) of every document whose value is a number other
/// than NaN, in the value's order, are in up to three places: most in a
/// sorted list (`settled`), which a range is a slice of, read in order;
/// those written since, in a small B-tree (`recent`). Once that holds an
/// eighth as many, it is set aside (`frozen`), a new one takes the writes,
/// and the two older ones are merged into a new list a few thousand entries
/// at a time, off the write path (see [`tidy`]). A document written again or
/// gone leaves its old entry where it was, passed over from then on
/// (`in_settled`, `frozen_gone`), until a merge drops it. A range read off
/// the list costs a fraction of one read off a B-tree of every value: an
/// entry after the other in memory, not a node after the other.
#[derive(Debug, Clone, Default)]
struct NumericPostings {
    settled: Vec<(u64, u32)>,
    /// The documents whose entry is the one in `settled`.
    in_settled: Bits,
    /// What `recent` held when the merge under way began.
    frozen: BTreeSet<(u64, u32)>,
    /// Documents whose entry in `frozen` is no longer theirs.
    frozen_gone: Bits,
    recent: BTreeSet<(u64, u32)>,
    merging: Option<NumericMerge>,
    /// Writes have paused: merge `recent` whatever its size.
    settle: bool,
    /// How many documents have a value other than NaN: entries of all three.
    ordered: usize,
    /// By document id: its value, if `has` it.
    values: Vec<f64>,
    /// The documents whose field reads as a number, NaN included.
    has: Bits,
    /// How many of them hold NaN: `has` less `ordered`, without counting
    /// `has` (a pass over a bit per document, on every sorted query).
    nans: usize,
}

/// A merge of `settled` and `frozen` into a new list, part way.
#[derive(Debug, Clone, Default)]
struct NumericMerge {
    out: Vec<(u64, u32)>,
    /// The documents whose entry in `out` is still theirs.
    out_live: Bits,
    /// The next entry of `settled` to look at.
    at: usize,
    /// The last entry of `frozen` looked at.
    last: Option<(u64, u32)>,
}

/// Entries a step of a merge looks at.
const NUMERIC_STEP: usize = 2048;

/// What a step of merging replaced, for the thread to free once it has let
/// go of the postings' lock: lists of millions of entries take a while to
/// give back.
pub type Trash = Vec<Box<dyn std::any::Any + Send>>;

impl NumericPostings {
    /// The number a value holds, as `filter::eval` reads it.
    fn parse(value: Option<&[u8]>) -> Option<f64> {
        std::str::from_utf8(value?).ok()?.trim().parse::<f64>().ok()
    }

    fn set(&mut self, doc: u32, value: Option<&[u8]>) {
        self.clear(doc);
        if let Some(v) = Self::parse(value) {
            self.put(doc, v);
        }
    }

    /// [`Self::set`] of a number already read: a GEO field's geohash.
    fn set_number(&mut self, doc: u32, v: f64) {
        self.clear(doc);
        self.put(doc, v);
    }

    /// The document's value, cleared before.
    fn put(&mut self, doc: u32, v: f64) {
        let at = doc as usize;
        if at >= self.values.len() {
            self.values.resize(at + 1, 0.0);
        }
        self.values[at] = v;
        self.has.set(doc);
        if v.is_nan() {
            self.nans += 1;
        } else {
            self.recent.insert((order_key(v), doc));
            self.ordered += 1;
        }
    }

    fn clear(&mut self, doc: u32) {
        if !self.has.get(doc) {
            return;
        }
        let v = self.values[doc as usize];
        if !v.is_nan() {
            if self.in_settled.get(doc) {
                self.in_settled.unset(doc);
            } else if !self.recent.remove(&(order_key(v), doc)) {
                // Neither in the list nor among the recent: set aside.
                self.frozen_gone.set(doc);
            }
            if let Some(merge) = &mut self.merging {
                merge.out_live.unset(doc);
            }
            self.ordered -= 1;
        } else {
            self.nans -= 1;
        }
        self.has.unset(doc);
    }

    /// Whether there is merging to do.
    fn behind(&self) -> bool {
        self.merging.is_some()
            || self.recent.len() > (self.settled.len() / 8).max(1024)
            || (self.settle && !self.recent.is_empty())
    }

    /// A step of merging, if there is any to do: true if there was.
    fn step(&mut self, trash: &mut Trash) -> bool {
        let Some(merge) = &mut self.merging else {
            if !self.behind() {
                self.settle = false;
                return false;
            }
            // Settling is this merge: values written meanwhile wait for the
            // next pause.
            self.settle = false;
            self.frozen = std::mem::take(&mut self.recent);
            self.frozen_gone = Bits::new();
            self.merging = Some(NumericMerge {
                out: Vec::with_capacity(self.settled.len() + self.frozen.len()),
                ..NumericMerge::default()
            });
            return true;
        };
        use std::ops::Bound::{Excluded, Unbounded};
        let mut frozen = match merge.last {
            None => self.frozen.range(..),
            Some(last) => self.frozen.range((Excluded(last), Unbounded)),
        }
        .peekable();
        for _ in 0..NUMERIC_STEP {
            let settled = self.settled.get(merge.at).copied();
            let set_aside = frozen.peek().copied().copied();
            let take_settled = match (settled, set_aside) {
                (Some(a), Some(b)) => a < b,
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => {
                    let merge = self.merging.take().unwrap_or_default();
                    trash.push(Box::new(std::mem::replace(&mut self.settled, merge.out)));
                    trash.push(Box::new(std::mem::take(&mut self.frozen)));
                    self.in_settled = merge.out_live;
                    self.frozen_gone = Bits::new();
                    return true;
                }
            };
            let (entry, live) = if take_settled {
                merge.at += 1;
                let entry = settled.unwrap_or_default();
                (entry, self.in_settled.get(entry.1))
            } else {
                frozen.next();
                let entry = set_aside.unwrap_or_default();
                merge.last = Some(entry);
                (entry, !self.frozen_gone.get(entry.1))
            };
            if live {
                merge.out.push(entry);
                merge.out_live.set(entry.1);
            }
        }
        true
    }

    /// Every entry in order, ascending or not, into `each` until it returns
    /// false.
    fn walk(&self, ascending: bool, each: &mut dyn FnMut(u64, u32) -> bool) {
        let settled = |entry: &&(u64, u32)| self.in_settled.get(entry.1);
        let set_aside = |entry: &&(u64, u32)| !self.frozen_gone.get(entry.1);
        let entries: Box<dyn Iterator<Item = &(u64, u32)>> = if ascending {
            let before = |a: &(u64, u32), b: &(u64, u32)| a < b;
            Box::new(merged(
                merged(
                    self.settled.iter().filter(settled),
                    self.frozen.iter().filter(set_aside),
                    before,
                ),
                self.recent.iter(),
                before,
            ))
        } else {
            let before = |a: &(u64, u32), b: &(u64, u32)| a > b;
            Box::new(merged(
                merged(
                    self.settled.iter().rev().filter(settled),
                    self.frozen.iter().rev().filter(set_aside),
                    before,
                ),
                self.recent.iter().rev(),
                before,
            ))
        };
        for &(order, doc) in entries {
            if !each(order, doc) {
                return;
            }
        }
    }

    /// The documents whose value is in the range, ends included or not.
    ///
    /// Read one of two ways, which give the same documents. A range of few
    /// documents is read off the sorted list and the B-trees, entry by
    /// entry. One that may take in more than a quarter of the documents is
    /// read off the values by document id instead ([`Self::range_by_value`]):
    /// entry by entry, `@score:[50 100]` over 200,000 documents (half of
    /// them) was 100,000 bits set one at a time all over the set, a quarter
    /// of the time of a KNN query with that filter over 64-d vectors.
    fn range(&self, lo: f64, lo_exclusive: bool, hi: f64, hi_exclusive: bool, out: &mut Bits) {
        self.range_read(lo, lo_exclusive, hi, hi_exclusive, None, out);
    }

    /// [`Self::range`], read by value if `by_value` says so, in order if it
    /// says not, and as `range` chooses if it is `None`.
    fn range_read(
        &self,
        lo: f64,
        lo_exclusive: bool,
        hi: f64,
        hi_exclusive: bool,
        by_value: Option<bool>,
        out: &mut Bits,
    ) {
        let Some((start, end)) = order_bounds(lo, lo_exclusive, hi, hi_exclusive) else {
            return;
        };
        let from = self.settled.partition_point(|entry| *entry < start);
        let to = self.settled.partition_point(|entry| *entry <= end);
        // At most this many documents, if every entry still is its own.
        let most = (to - from) + self.frozen.len() + self.recent.len();
        if by_value.unwrap_or(most.saturating_mul(4) > self.values.len()) {
            self.range_by_value(lo, lo_exclusive, hi, hi_exclusive, out);
        } else {
            self.range_in_order(start, end, from..to, out);
        }
    }

    /// At most how many documents [`Self::range`] gives: the entries of the
    /// sorted list in the range, and every entry of the B-trees. Two binary
    /// searches.
    fn range_most(&self, lo: f64, lo_exclusive: bool, hi: f64, hi_exclusive: bool) -> usize {
        let Some((start, end)) = order_bounds(lo, lo_exclusive, hi, hi_exclusive) else {
            return 0;
        };
        self.settled_between(start, end).len() + self.frozen.len() + self.recent.len()
    }

    /// Keep the documents of `ids` that [`Self::range`] would give, each
    /// tried by its own value as [`Self::range_by_value`] tries them: a
    /// document with a value (`has`) in the range, its ends included or not.
    fn keep_in_range(
        &self,
        lo: f64,
        lo_exclusive: bool,
        hi: f64,
        hi_exclusive: bool,
        ids: &mut Bits,
    ) {
        if (lo_exclusive && lo == f64::INFINITY) || (hi_exclusive && hi == f64::NEG_INFINITY) {
            *ids = Bits::new();
            return;
        }
        let lo = if lo_exclusive { lo.next_up() } else { lo };
        let hi = if hi_exclusive { hi.next_down() } else { hi };
        ids.retain(|id| self.has.get(id) && (lo..=hi).contains(&self.values[id as usize]));
    }

    /// The entries of the sorted list between the order keys `start` and
    /// `end`, by their places in it.
    fn settled_between(&self, start: (u64, u32), end: (u64, u32)) -> std::ops::Range<usize> {
        self.settled.partition_point(|entry| *entry < start)
            ..self.settled.partition_point(|entry| *entry <= end)
    }

    /// [`Self::range`] read off the sorted list (entries `settled`) and the
    /// B-trees, between the order keys `start` and `end`.
    fn range_in_order(
        &self,
        start: (u64, u32),
        end: (u64, u32),
        settled: std::ops::Range<usize>,
        out: &mut Bits,
    ) {
        let most = settled.len() + self.frozen.len() + self.recent.len();
        // The ids come in order of value, so a list is sorted once read: it
        // is the cheaper form only where the bitmap's words are many more
        // than the ids (more than 1,024 documents of the index for each).
        let words = self.values.len().div_ceil(64);
        if most <= SPARSE_MOST && words > most.saturating_mul(16) {
            let mut ids = Vec::with_capacity(most);
            self.each_in_order(start, end, settled, |doc| ids.push(doc));
            out.or_ids(ids);
        } else {
            out.reserve_ids(self.values.len());
            self.each_in_order(start, end, settled, |doc| out.set(doc));
        }
    }

    /// Each document of [`Self::range_in_order`], once, in no order.
    fn each_in_order(
        &self,
        start: (u64, u32),
        end: (u64, u32),
        settled: std::ops::Range<usize>,
        mut each: impl FnMut(u32),
    ) {
        for &(_, doc) in &self.settled[settled] {
            if self.in_settled.get(doc) {
                each(doc);
            }
        }
        for &(_, doc) in self.frozen.range(start..=end) {
            if !self.frozen_gone.get(doc) {
                each(doc);
            }
        }
        for &(_, doc) in self.recent.range(start..=end) {
            each(doc);
        }
    }

    /// [`Self::range`] read off every document's value, in id order, 64
    /// documents to a word of `out`: the documents that have a value (`has`;
    /// `values` keeps what a document held before it lost its value) whose
    /// value is in the range. A NaN is in none. Each word is 16 vector
    /// compares of 4 values with AVX2 ([`super::simd::in_range_words`]),
    /// where the list costs a lookup and a bit set apiece.
    fn range_by_value(
        &self,
        lo: f64,
        lo_exclusive: bool,
        hi: f64,
        hi_exclusive: bool,
        out: &mut Bits,
    ) {
        // Ends included: `v > lo` is `v >= lo.next_up()` (+inf has nothing
        // above it), and `v < hi` is `v <= hi.next_down()`. -0 and 0 are
        // equal here, as in the order keys.
        if (lo_exclusive && lo == f64::INFINITY) || (hi_exclusive && hi == f64::NEG_INFINITY) {
            return;
        }
        let lo = if lo_exclusive { lo.next_up() } else { lo };
        let hi = if hi_exclusive { hi.next_down() } else { hi };
        let has_words;
        let has: &[u64] = match &self.has.repr {
            Repr::Dense(words) => words,
            Repr::Sparse(_) => {
                let mut dense = self.has.clone();
                has_words = std::mem::take(dense.words_mut());
                &has_words
            }
        };
        let words = self.values.len().div_ceil(64).min(has.len());
        let out = out.words_mut();
        if out.len() < words {
            out.resize(words, 0);
        }
        super::simd::in_range_words(&self.values, &has[..words], lo, hi, &mut out[..words]);
    }

    fn bytes(&self) -> usize {
        // A B-tree node holds up to 11 entries of 16 bytes and two words; at
        // two thirds full, some 26 bytes an entry.
        let merging = self
            .merging
            .as_ref()
            .map_or(0, |m| m.out.capacity() * 16 + m.out_live.bytes());
        self.settled.capacity() * 16
            + self.in_settled.bytes()
            + (self.frozen.len() + self.recent.len()) * 26
            + self.frozen_gone.bytes()
            + merging
            + self.values.capacity() * 8
            + self.has.bytes()
    }
}

/// Two runs of entries, each in order, as one in that order: `before(a, b)`
/// says whether `a` comes before `b`.
fn merged<'a>(
    a: impl Iterator<Item = &'a (u64, u32)> + 'a,
    b: impl Iterator<Item = &'a (u64, u32)> + 'a,
    before: fn(&(u64, u32), &(u64, u32)) -> bool,
) -> impl Iterator<Item = &'a (u64, u32)> + 'a {
    let (mut a, mut b) = (a.peekable(), b.peekable());
    std::iter::from_fn(move || match (a.peek(), b.peek()) {
        (Some(x), Some(y)) if before(x, y) => a.next(),
        (Some(_), Some(_)) => b.next(),
        (Some(_), None) => a.next(),
        (None, _) => b.next(),
    })
}

// ── The order of the documents ───────────────────────────────────────────────
//
// A page in the order the documents were written (FT.SEARCH without SORTBY or
// words to score, and the documents a SORTBY finds level) is read off the ids
// in that order, kept here: the first ten of 500,000 matches are the first
// ten matches met walking down a list, not the least of 500,000 compared.
//
// That order is the number of each document's last write (see
// [`Postings::written`]), then its key, as Redis gives its documents in the
// order of their ids, and a write gives a document a new one. The documents a
// walk of the keyspace puts in the index (`FT.CREATE` over keys already
// there, a snapshot that does not say their order) share one number, and go
// by their keys: the same order on every node that walks the same keys.
//
// The order is in four parts, each always whole to a query:
// * `sorted`, most of the ids in order, with each one's place (`place`);
// * a few `runs`, each in order, of ids given out or written since: sealed
//   ones at level 0, and eight of a level merged into one of the next (so an
//   id is copied once a level, not once a merge);
// * `waiting`, the latest ids, in no order: a few thousand at most, as a rule;
// * a merge under way, of runs together, or of the runs into `sorted`.
// A write only adds its id to `waiting`. The rest is done a step at a time,
// off the write path ([`tidy`]): a step seals up to 4,096 waiting ids into a
// run, or merges a few thousand entries. A merge into `sorted` writes the
// places of the new list beside the old ones, and notes each id written
// meanwhile; when it is done the two lists change places, and only the ids
// noted are looked at again. So no write and no query waits on more than one
// step, at any size.
//
// An id that left, went to another key, or was written again, keeps its old
// entry, which does not match its place, and is passed over until a merge
// drops it.
//
// A write numbers its document after every other, so the documents written
// since the index was walked come in the order of their writes: they are
// kept apart, in `tail`, one entry appended a write, and never sorted or
// merged. A document written again is appended again, its old entry left
// behind (its number does not match); once most entries are such, the
// tail is copied without them, a part at a time.

const NO_PLACE: u32 = u32::MAX;
/// The place of an id in `waiting`.
const WAITING: u32 = u32::MAX - 1;
/// Places from here up (below `WAITING`) name a run; below it, a rank in
/// `sorted`.
const RUN_TAGS: u32 = 1 << 31;
/// Ids sealed into a run at a time.
const SEAL_STEP: usize = 512;
/// Entries a step of a merge takes: each is a few comparisons of keys, each
/// a cache miss away, and the step holds the postings' write lock.
const KEY_STEP: usize = 256;
/// Waiting ids that make a run worth sealing.
const SEAL_AT: usize = 512;
/// Runs of one level that are merged into one of the next.
const MERGE_RUNS_AT: usize = 8;
/// Ids in runs that make it worth merging them into `sorted`: half as many
/// as it holds (each merge copies it whole), and at least this.
const MERGE_SORTED_AT: usize = 4096;

#[derive(Debug, Default)]
struct Run {
    tag: u32,
    ids: Vec<u32>,
    level: u32,
}

#[derive(Debug, Default)]
struct KeyMerge {
    /// Into `sorted` (with every run), or the `inputs` runs from `start`
    /// into one of `level`.
    into_sorted: bool,
    start: usize,
    inputs: usize,
    level: u32,
    /// For each input (`sorted` first if it is one), the next entry.
    at: Vec<usize>,
    out: Vec<u32>,
    /// A merge of runs: the tag of the new run, which its ids have as they
    /// are taken (`out` is a run, in part).
    tag: u32,
    /// A merge into `sorted`: the places of the new list, and the ids whose
    /// place changed meanwhile.
    place: Vec<u32>,
    touched: Vec<u32>,
    /// For each input, the entry its head was last read at, and its write's
    /// number with the first bytes of its key: most comparisons are of these.
    heads: Vec<(usize, (u64, u128))>,
}

#[derive(Debug, Default)]
struct KeyOrder {
    sorted: Vec<u32>,
    place: Vec<u32>,
    runs: Vec<Run>,
    waiting: Vec<u32>,
    merging: Option<KeyMerge>,
    next_tag: u32,
    /// Writes have paused: every waiting id and run into `sorted`, whatever
    /// their number.
    settle: bool,
    /// The documents written since the walk, in the order of their writes.
    tail: Tail,
}

/// The place of an id in the tail ([`KeyOrder::tail`]).
const TAIL: u32 = u32::MAX - 2;
/// Tail entries a step of its copy goes through.
const TAIL_STEP: usize = 1 << 14;
/// Tail entries below which it is not copied, however many are left behind.
const TAIL_COPY_AT: usize = 4096;

/// Ids appended in the order of their numbers, each with its number (less
/// `base`): an entry is the id's own while the id is in the tail and has
/// that number.
#[derive(Debug, Default)]
struct Tail {
    ids: Vec<u32>,
    offsets: Vec<u32>,
    base: u64,
    /// Entries that are their id's own.
    live: usize,
    /// A copy without the entries left behind, under way: the entries of
    /// `ids` before `at` are in `ids` here, the rest still to go through.
    copy: Option<TailCopy>,
}

#[derive(Debug, Default)]
struct TailCopy {
    at: usize,
    ids: Vec<u32>,
    offsets: Vec<u32>,
}

/// The key of document `id`, from the postings' table of keys.
#[inline]
fn key_text(keys: &[Option<Arc<str>>], id: u32) -> &str {
    keys.get(id as usize)
        .and_then(|key| key.as_deref())
        .unwrap_or("")
}

/// The first sixteen bytes of `key`, as a number that sorts as they do,
/// shorter keys padded with zeros: two keys whose numbers differ are in that
/// order, and two whose numbers are equal are left to their whole keys.
#[inline]
fn key_prefix(key: &str) -> u128 {
    let mut bytes = [0u8; 16];
    let n = key.len().min(16);
    bytes[..n].copy_from_slice(&key.as_bytes()[..n]);
    u128::from_be_bytes(bytes)
}

/// What the order of the documents goes by: the number of each one's last
/// write, then its key.
#[derive(Clone, Copy)]
struct OrderOf<'a> {
    keys: &'a [Option<Arc<str>>],
    written: &'a [u64],
}

impl OrderOf<'_> {
    /// How many ids there are.
    fn len(&self) -> usize {
        self.keys.len()
    }

    #[inline]
    fn key(&self, id: u32) -> &str {
        key_text(self.keys, id)
    }

    #[inline]
    fn written(&self, id: u32) -> u64 {
        self.written.get(id as usize).copied().unwrap_or(u64::MAX)
    }

    /// The number and the first bytes of the key: two ids whose heads
    /// differ are in that order, and two whose heads are equal are left to
    /// their whole keys.
    #[inline]
    fn head(&self, id: u32) -> (u64, u128) {
        (self.written(id), key_prefix(self.key(id)))
    }

    #[inline]
    fn cmp(&self, a: u32, b: u32) -> std::cmp::Ordering {
        self.written(a)
            .cmp(&self.written(b))
            .then_with(|| self.key(a).cmp(self.key(b)))
    }
}

/// `ids` in the order of their documents.
fn sort_in_order(ids: &mut [u32], order: OrderOf<'_>) {
    // By the numbers and the first bytes of the keys, in a list of their
    // own, then by the whole keys where those are equal: sorting by the keys
    // themselves would go to each, at random, at each comparison.
    let mut tagged: Vec<((u64, u128), u32)> = ids.iter().map(|&id| (order.head(id), id)).collect();
    tagged.sort_unstable();
    let mut start = 0;
    while start < tagged.len() {
        let mut end = start + 1;
        while end < tagged.len() && tagged[end].0 == tagged[start].0 {
            end += 1;
        }
        if end - start > 1 {
            tagged[start..end].sort_unstable_by(|a, b| order.key(a.1).cmp(order.key(b.1)));
        }
        start = end;
    }
    for (slot, (_, id)) in ids.iter_mut().zip(tagged) {
        *slot = id;
    }
}

impl KeyOrder {
    fn set_place(&mut self, id: u32, place: u32) {
        let at = id as usize;
        if at >= self.place.len() {
            self.place.resize(at + 1, NO_PLACE);
        }
        self.place[at] = place;
        if let Some(merge) = &mut self.merging
            && merge.into_sorted
        {
            merge.touched.push(id);
        }
    }

    fn added(&mut self, id: u32) {
        self.leaves_tail(id);
        self.set_place(id, WAITING);
        self.waiting.push(id);
    }

    fn removed(&mut self, id: u32) {
        if (id as usize) < self.place.len() {
            self.leaves_tail(id);
            self.set_place(id, NO_PLACE);
        }
    }

    /// Its entry in the tail, if it has one, stops being its own.
    fn leaves_tail(&mut self, id: u32) {
        if self.place_of(id) == TAIL {
            self.tail.live -= 1;
        }
    }

    /// Document `id` was written, as `number`, after every other: to the
    /// end of the tail (or, a number too far past the tail's first for an
    /// entry to hold, to be put in order with the rest).
    fn appended(&mut self, id: u32, number: u64) {
        if self.tail.ids.is_empty() && self.tail.copy.is_none() {
            self.tail.base = number;
        }
        let Some(offset) = number
            .checked_sub(self.tail.base)
            .and_then(|offset| u32::try_from(offset).ok())
        else {
            self.added(id);
            return;
        };
        self.leaves_tail(id);
        self.set_place(id, TAIL);
        self.tail.ids.push(id);
        self.tail.offsets.push(offset);
        self.tail.live += 1;
    }

    /// Whether the tail's entry of `id` with `offset` is the id's own.
    #[inline]
    fn tail_live(&self, order: OrderOf<'_>, id: u32, offset: u32) -> bool {
        self.place_of(id) == TAIL && order.written(id) == self.tail.base + u64::from(offset)
    }

    /// Whether most of the tail's entries are left behind.
    fn tail_due(&self) -> bool {
        self.tail.copy.is_none()
            && self.tail.ids.len() >= TAIL_COPY_AT
            && self.tail.live * 2 < self.tail.ids.len()
    }

    /// A step of the tail's copy: up to `TAIL_STEP` entries.
    fn tail_step(&mut self, order: OrderOf<'_>, trash: &mut Trash) {
        let mut copy = self.tail.copy.take().unwrap_or_default();
        let end = (copy.at + TAIL_STEP).min(self.tail.ids.len());
        for at in copy.at..end {
            let (id, offset) = (self.tail.ids[at], self.tail.offsets[at]);
            if self.tail_live(order, id, offset) {
                copy.ids.push(id);
                copy.offsets.push(offset);
            }
        }
        copy.at = end;
        if end < self.tail.ids.len() {
            self.tail.copy = Some(copy);
            return;
        }
        // From the first entry kept: an old one left behind does not hold
        // the offsets of the new ones back.
        if let Some(&shift) = copy.offsets.first() {
            for offset in &mut copy.offsets {
                *offset -= shift;
            }
            self.tail.base += u64::from(shift);
        }
        trash.push(Box::new(std::mem::replace(&mut self.tail.ids, copy.ids)));
        trash.push(Box::new(std::mem::replace(
            &mut self.tail.offsets,
            copy.offsets,
        )));
    }

    #[inline]
    fn place_of(&self, id: u32) -> u32 {
        self.place.get(id as usize).copied().unwrap_or(NO_PLACE)
    }

    fn runs_len(&self) -> usize {
        self.runs.iter().map(|run| run.ids.len()).sum()
    }

    /// Whether there is work for [`KeyOrder::step`].
    fn behind(&self) -> bool {
        self.merging.is_some()
            || self.tail.copy.is_some()
            || self.tail_due()
            || self.waiting.len() >= SEAL_AT
            || self.runs_due().is_some()
            || self.sorted_due()
            || (self.settle && self.unsettled())
    }

    /// Ids not in `sorted` yet.
    fn unsettled(&self) -> bool {
        !self.waiting.is_empty() || !self.runs.is_empty()
    }

    /// The last runs, if `MERGE_RUNS_AT` or more of them are of one level:
    /// where they start, and how many.
    fn runs_due(&self) -> Option<(usize, usize)> {
        let level = self.runs.last()?.level;
        let same = self
            .runs
            .iter()
            .rev()
            .take_while(|run| run.level == level)
            .count();
        (same >= MERGE_RUNS_AT).then(|| (self.runs.len() - same, same))
    }

    fn sorted_due(&self) -> bool {
        !self.runs.is_empty() && self.runs_len() > (self.sorted.len() / 2).max(MERGE_SORTED_AT)
    }

    /// How large a list of places the next step wants, if it is to begin a
    /// merge into `sorted`: the thread makes it before it takes the lock.
    fn spare_wanted(&self, ids: usize) -> usize {
        let next_merges_sorted = if self.settle {
            self.merging.is_none() && self.waiting.is_empty() && !self.runs.is_empty()
        } else {
            self.merging.is_none()
                && self.waiting.len() < SEAL_AT
                && self.runs_due().is_none()
                && self.sorted_due()
        };
        if next_merges_sorted { ids } else { 0 }
    }

    fn new_tag(&mut self) -> u32 {
        if self.next_tag < RUN_TAGS || self.next_tag >= TAIL {
            self.next_tag = RUN_TAGS;
        }
        let tag = self.next_tag;
        self.next_tag += 1;
        tag
    }

    /// A step of the work, if there is any: true if there was.
    fn step(
        &mut self,
        order: OrderOf<'_>,
        spare: &mut Option<Vec<u32>>,
        trash: &mut Trash,
    ) -> bool {
        if self.tail.copy.is_some() || self.tail_due() {
            self.tail_step(order, trash);
            return true;
        }
        if self.waiting.len() >= SEAL_AT || (self.settle && !self.waiting.is_empty()) {
            self.seal(order);
            return true;
        }
        if self.merging.is_some() {
            self.merge_step(order, trash);
            return true;
        }
        if let Some((start, inputs)) = self.runs_due().filter(|_| !self.settle) {
            let tag = self.new_tag();
            let level = self.runs[start].level + 1;
            self.merging = Some(KeyMerge {
                start,
                inputs,
                level,
                at: vec![0; inputs],
                heads: vec![(usize::MAX, (0, 0)); inputs],
                tag,
                ..KeyMerge::default()
            });
            return true;
        }
        let inputs = self.runs.len();
        if self.sorted_due() || (self.settle && inputs > 0) {
            // Settling is this merge: ids written meanwhile wait for the
            // next pause, not another merge of everything.
            self.settle = false;
            // The ids waiting now keep their place through the swap.
            let touched: Vec<u32> = self.waiting.clone();
            // Made by the thread before it took the lock, if it could: all
            // `NO_PLACE`, long enough or nearly.
            let mut place = spare.take().unwrap_or_default();
            if place.len() < order.len() {
                place.resize(order.len(), NO_PLACE);
            }
            self.merging = Some(KeyMerge {
                into_sorted: true,
                inputs,
                at: vec![0; inputs + 1],
                heads: vec![(usize::MAX, (0, 0)); inputs + 1],
                out: Vec::with_capacity(self.sorted.len() + self.runs_len()),
                place,
                touched,
                ..KeyMerge::default()
            });
            return true;
        }
        self.settle = false;
        false
    }

    /// Up to `SEAL_STEP` waiting ids into a run of their own.
    fn seal(&mut self, order: OrderOf<'_>) {
        let take = self.waiting.len().min(SEAL_STEP);
        let mut ids: Vec<u32> = self.waiting.drain(..take).collect();
        ids.sort_unstable();
        ids.dedup();
        ids.retain(|&id| self.place_of(id) == WAITING);
        if ids.is_empty() {
            return;
        }
        sort_in_order(&mut ids, order);
        let tag = self.new_tag();
        for &id in &ids {
            self.set_place(id, tag);
        }
        self.runs.push(Run { tag, ids, level: 0 });
    }

    /// The entries of input `i` of the merge: `sorted` first if it is one.
    fn input<'a>(&'a self, merge: &KeyMerge, i: usize) -> (&'a [u32], Option<u32>) {
        match (merge.into_sorted, i) {
            (true, 0) => (&self.sorted, None),
            (true, i) => (&self.runs[i - 1].ids, Some(self.runs[i - 1].tag)),
            (false, i) => {
                let run = &self.runs[merge.start + i];
                (&run.ids, Some(run.tag))
            }
        }
    }

    /// Up to `KEY_STEP` entries of the merge under way, and its end.
    fn merge_step(&mut self, order: OrderOf<'_>, trash: &mut Trash) {
        let Some(mut merge) = self.merging.take() else {
            return;
        };
        let inputs = merge.at.len();
        let mut looked = 0;
        while looked < KEY_STEP {
            // The first in order among the next live entry of each input.
            let mut least: Option<(usize, u32)> = None;
            for i in 0..inputs {
                let (ids, tag) = self.input(&merge, i);
                while let Some(&id) = ids.get(merge.at[i]) {
                    let live = match tag {
                        None => self.place_of(id) == merge.at[i] as u32,
                        Some(tag) => self.place_of(id) == tag,
                    };
                    if live {
                        break;
                    }
                    merge.at[i] += 1;
                    looked += 1;
                }
                let Some(&id) = ids.get(merge.at[i]) else {
                    continue;
                };
                if merge.heads[i].0 != merge.at[i] {
                    merge.heads[i] = (merge.at[i], order.head(id));
                }
                let head = merge.heads[i].1;
                let before = match least {
                    None => true,
                    Some((l, other)) => {
                        let other_head = merge.heads[l].1;
                        head < other_head
                            || (head == other_head && order.key(id) < order.key(other))
                    }
                };
                if before {
                    least = Some((i, id));
                }
            }
            let Some((i, id)) = least else {
                self.finish(merge, order, trash);
                return;
            };
            merge.at[i] += 1;
            looked += 1;
            if merge.into_sorted {
                merge.place[id as usize] = merge.out.len() as u32;
            } else {
                // Its place is now in the new run, which queries read.
                self.place[id as usize] = merge.tag;
            }
            merge.out.push(id);
        }
        self.merging = Some(merge);
    }

    fn finish(&mut self, merge: KeyMerge, order: OrderOf<'_>, trash: &mut Trash) {
        let inputs = merge.inputs;
        if merge.into_sorted {
            self.runs.drain(..inputs);
            let mut place = merge.place;
            place.resize(order.len().max(self.place.len()), NO_PLACE);
            // Whatever an id written meanwhile has now is its place: the
            // entry the merge took for it, if any, is not.
            for id in merge.touched {
                place[id as usize] = self.place_of(id);
            }
            trash.push(Box::new(std::mem::replace(&mut self.place, place)));
            trash.push(Box::new(std::mem::replace(&mut self.sorted, merge.out)));
        } else {
            // Where its inputs were: the runs sealed meanwhile stay last.
            let run = Run {
                tag: merge.tag,
                ids: merge.out,
                level: merge.level,
            };
            let start = merge.start;
            trash.push(Box::new(
                self.runs
                    .splice(start..start + inputs, std::iter::once(run))
                    .collect::<Vec<Run>>(),
            ));
        }
    }

    fn bytes(&self) -> usize {
        let merging = self.merging.as_ref().map_or(0, |m| {
            m.out.capacity() + m.place.capacity() + m.touched.capacity() + m.at.len()
        });
        let tail = self.tail.ids.capacity()
            + self.tail.offsets.capacity()
            + self
                .tail
                .copy
                .as_ref()
                .map_or(0, |c| c.ids.capacity() + c.offsets.capacity());
        (self.sorted.capacity()
            + self.place.capacity()
            + tail
            + self.waiting.capacity()
            + self
                .runs
                .iter()
                .map(|run| run.ids.capacity())
                .sum::<usize>()
            + merging)
            * 4
    }

    /// The first `need` of `ids` (`of` of them) in the order of their
    /// documents, or the last ones from the end with `descending`: see
    /// [`Postings::first_written`].
    fn first(
        &self,
        order: OrderOf<'_>,
        ids: &Bits,
        need: usize,
        of: usize,
        descending: bool,
        ran_out: &mut dyn FnMut() -> bool,
    ) -> Vec<u32> {
        // Lists in order (from the end with `descending`), each of the first
        // `need` of `ids` in a part, then merged.
        let mut lists: Vec<Vec<u32>> = Vec::new();
        // Ids in no order yet: picked by their order.
        let mut late: Vec<u32> = Vec::new();
        // Walking a list meets the `need` first after about need * len / of
        // of its entries, if `ids` are spread through it; looking up the place
        // of each of `ids`, after `of`. Whichever is fewer. Where `ids` are
        // bunched up late in the order, a walk goes on far longer than that:
        // past four times as long, it gives up, and the places are looked up.
        let places = self.sorted.len() + self.runs_len() + self.tail.ids.len();
        let expected = (need as u128) * (places as u128) / (of.max(1) as u128);
        let budget = std::cell::Cell::new((expected * 4).max(4096));
        let gave_up = std::cell::Cell::new(false);
        // Looking up costs a look at each of `ids` and a sort of the `need`
        // first: for many of them (all, for FT.AGGREGATE), the walk is less.
        let sort = (need as u128) * u128::from(usize::BITS - need.leading_zeros());
        let mut look_up = (need as u128) * (places as u128) >= (of as u128) * (of as u128 + sort);
        // The walk tests each entry it meets against `ids`: a list of them is
        // made a bitmap first where that costs less than a binary search each.
        let bitmap;
        let ids = match usize::try_from(expected.min(places as u128)) {
            Ok(tests)
                if !look_up
                    && ids.bitmap_pays(tests, ids.last().map_or(0, |id| id as usize + 1)) =>
            {
                bitmap = ids.to_bitmap();
                &bitmap
            }
            _ => ids,
        };
        let walk =
            |list: &[u32], live: &dyn Fn(usize, u32) -> bool, ran_out: &mut dyn FnMut() -> bool| {
                let mut found = Vec::new();
                for i in 0..list.len() {
                    let at = if descending { list.len() - 1 - i } else { i };
                    let id = list[at];
                    if ran_out() {
                        break;
                    }
                    let left = budget.get();
                    if left == 0 {
                        gave_up.set(true);
                        break;
                    }
                    budget.set(left - 1);
                    if live(at, id) && ids.get(id) {
                        found.push(id);
                        if found.len() == need {
                            break;
                        }
                    }
                }
                found
            };
        if !look_up {
            lists.push(walk(
                &self.sorted,
                &|at, id| self.place_of(id) == at as u32,
                &mut *ran_out,
            ));
            for (r, run) in self.runs.iter().enumerate() {
                // Of a run being merged into another, what is before the
                // merge's place in it has gone to the merge's output (walked
                // below): passing over it, entry by entry, would use up the
                // walk's budget.
                let from = match &self.merging {
                    Some(merge)
                        if !merge.into_sorted
                            && (merge.start..merge.start + merge.inputs).contains(&r) =>
                    {
                        merge.at[r - merge.start].min(run.ids.len())
                    }
                    _ => 0,
                };
                lists.push(walk(
                    &run.ids[from..],
                    &|_, id| self.place_of(id) == run.tag,
                    &mut *ran_out,
                ));
            }
            if let Some(merge) = &self.merging
                && !merge.into_sorted
            {
                lists.push(walk(
                    &merge.out,
                    &|_, id| self.place_of(id) == merge.tag,
                    &mut *ran_out,
                ));
            }
            // The tail: what its copy has been through, then the rest.
            let from = match &self.tail.copy {
                Some(copy) => {
                    lists.push(walk(
                        &copy.ids,
                        &|at, id| self.tail_live(order, id, copy.offsets[at]),
                        &mut *ran_out,
                    ));
                    copy.at
                }
                None => 0,
            };
            lists.push(walk(
                &self.tail.ids[from..],
                &|at, id| self.tail_live(order, id, self.tail.offsets[from + at]),
                &mut *ran_out,
            ));
            late.extend(
                self.waiting
                    .iter()
                    .copied()
                    .filter(|&id| ids.get(id) && self.place_of(id) == WAITING),
            );
            late.sort_unstable();
            late.dedup();
            if gave_up.get() {
                lists.clear();
                late.clear();
                look_up = true;
            }
        }
        if look_up {
            let mut ranked: Vec<(u32, u32)> = Vec::new();
            for id in ids.iter() {
                if ran_out() {
                    break;
                }
                match self.place_of(id) {
                    NO_PLACE => {}
                    place if place < RUN_TAGS => ranked.push((place, id)),
                    _ => late.push(id),
                }
            }
            let by_place = |a: &(u32, u32), b: &(u32, u32)| {
                if descending { b.cmp(a) } else { a.cmp(b) }
            };
            if need < ranked.len() {
                ranked.select_nth_unstable_by(need, by_place);
                ranked.truncate(need);
            }
            ranked.sort_unstable_by(by_place);
            lists.push(ranked.into_iter().map(|(_, id)| id).collect());
        }
        let in_order = |a: &u32, b: &u32| {
            let ordering = order.cmp(*a, *b);
            if descending {
                ordering.reverse()
            } else {
                ordering
            }
        };
        if !late.is_empty() {
            if need < late.len() {
                late.select_nth_unstable_by(need, in_order);
                late.truncate(need);
            }
            late.sort_unstable_by(in_order);
            lists.push(late);
        }
        lists.retain(|list| !list.is_empty());
        match lists.len() {
            0 => Vec::new(),
            1 => {
                let mut only = lists.pop().unwrap_or_default();
                only.truncate(need);
                only
            }
            _ => {
                // A few lists: the next of all of them is the first of their
                // heads.
                let mut at = vec![0usize; lists.len()];
                let mut out = Vec::with_capacity(need);
                while out.len() < need {
                    let mut next: Option<(usize, u32)> = None;
                    for (l, list) in lists.iter().enumerate() {
                        let Some(&id) = list.get(at[l]) else {
                            continue;
                        };
                        if next.is_none_or(|(_, other)| in_order(&id, &other).is_lt()) {
                            next = Some((l, id));
                        }
                    }
                    let Some((l, id)) = next else {
                        break;
                    };
                    out.push(id);
                    at[l] += 1;
                }
                out
            }
        }
    }
}

// ── The postings of an index ─────────────────────────────────────────────────

/// Key to id, in [`KEY_MAPS`] maps by a hash of the key. A map that grows
/// moves everything it holds, under the postings' write lock: one map of
/// 1.8 million keys took 150 ms to. Each of these holds a 256th of the keys,
/// and they grow at different writes.
///
/// A map holds ids alone, found by the hash of their key, which is in the
/// postings' table of keys (`Postings::keys`): it held a pointer to the key
/// as well, 24 bytes a slot where this is 4 (#761).
#[derive(Debug)]
struct KeyIds {
    hasher: ahash::RandomState,
    maps: Vec<hashbrown::HashTable<u32>>,
    len: usize,
}

const KEY_MAPS: usize = 256;

impl Default for KeyIds {
    fn default() -> Self {
        Self {
            hasher: ahash::RandomState::new(),
            maps: (0..KEY_MAPS).map(|_| hashbrown::HashTable::new()).collect(),
            len: 0,
        }
    }
}

impl KeyIds {
    #[inline]
    fn map_of(key: &str) -> usize {
        const PICK: ahash::RandomState = ahash::RandomState::with_seeds(
            0x243f_6a88_85a3_08d3,
            0x1319_8a2e_0370_7344,
            0xa409_3822_299f_31d0,
            0x082e_fa98_ec4e_6c89,
        );
        (PICK.hash_one(key) >> 56) as usize % KEY_MAPS
    }

    /// The id of `key`, whose key is in `keys`.
    #[inline]
    fn get(&self, keys: &[Option<Arc<str>>], key: &str) -> Option<u32> {
        self.maps[Self::map_of(key)]
            .find(self.hasher.hash_one(key), |&id| key_text(keys, id) == key)
            .copied()
    }

    /// `id` for `key`, which has none, and is `keys[id]` already.
    fn insert(&mut self, keys: &[Option<Arc<str>>], key: &str, id: u32) {
        let hasher = &self.hasher;
        self.maps[Self::map_of(key)].insert_unique(hasher.hash_one(key), id, |&other| {
            hasher.hash_one(key_text(keys, other))
        });
        self.len += 1;
    }

    /// `key`'s id, taken out; `keys` still has the key.
    fn remove(&mut self, keys: &[Option<Arc<str>>], key: &str) -> Option<u32> {
        let entry = self.maps[Self::map_of(key)]
            .find_entry(self.hasher.hash_one(key), |&id| key_text(keys, id) == key)
            .ok()?;
        let (id, _) = entry.remove();
        self.len -= 1;
        Some(id)
    }

    fn len(&self) -> usize {
        self.len
    }

    fn capacity(&self) -> usize {
        self.maps.iter().map(|m| m.capacity()).sum()
    }
}

#[derive(Debug, Clone)]
enum Kind {
    Tag(TagPostings),
    Numeric(NumericPostings),
    Geo(GeoPostings),
    Shape(ShapePostings),
}

/// A GEO field's postings (#1004): each point's 52-bit geohash, as `GEOADD`
/// scores it. A document of one point (every HASH, most JSON documents) is
/// kept as a NUMERIC field keeps a number, its geohash the value: the same
/// sorted list, the same merging off the write path. One of several points
/// (a JSON array) has them in `many`, a B-tree of (geohash, document).
#[derive(Debug, Clone, Default)]
struct GeoPostings {
    /// The index is on JSON, whose fields hold arrays of points.
    json: bool,
    one: NumericPostings,
    many: BTreeSet<(u64, u32)>,
    /// By document, the geohashes it has in `many`.
    many_points: ahash::AHashMap<u32, Vec<u64>>,
    /// The bytes the vectors of `many_points` hold on the heap.
    many_heap: usize,
}

impl GeoPostings {
    fn new(json: bool) -> Self {
        Self {
            json,
            ..Self::default()
        }
    }

    /// What the document holds now. A value that is not a point never gets
    /// here: the document is refused before (`IndexDef::refuse`).
    fn set(&mut self, doc: u32, value: Option<&[u8]>) {
        self.clear(doc);
        let Some(Ok(points)) = value.map(|raw| super::geo::points(raw, self.json)) else {
            return;
        };
        let hashes: Vec<u64> = points
            .iter()
            .map(|&(lon, lat)| crate::geohash::geohash_bits(lon, lat))
            .collect();
        match hashes.as_slice() {
            [] => {}
            // A 52-bit integer is exact in an f64.
            [one] => self.one.set_number(doc, *one as f64),
            _ => {
                for &hash in &hashes {
                    self.many.insert((hash, doc));
                }
                self.many_heap += hashes.len() * 8;
                self.many_points.insert(doc, hashes);
            }
        }
    }

    fn clear(&mut self, doc: u32) {
        self.one.clear(doc);
        if let Some(hashes) = self.many_points.remove(&doc) {
            self.many_heap -= hashes.len() * 8;
            for hash in hashes {
                self.many.remove(&(hash, doc));
            }
        }
    }

    /// The documents with a point within `radius_m` of (`lon`, `lat`): the
    /// geohash ranges of at most nine cells read off, as `GEOSEARCH` reads a
    /// sorted set, and each point found measured as `GEOSEARCH` measures it.
    fn within(&self, lon: f64, lat: f64, radius_m: f64, out: &mut Bits) {
        use crate::geohash::{Cover, hash_within, radius_cover};
        let inside = |hash: u64| hash_within(hash, lon, lat, radius_m);
        let mut found = Bits::new();
        match radius_cover(lon, lat, radius_m) {
            Cover::Everything => {
                out.or_with(&self.one.has);
                for &doc in self.many_points.keys() {
                    out.set(doc);
                }
                return;
            }
            Cover::Nothing => return,
            Cover::Ranges(ranges) => {
                // The points of one point a document, read one way for all
                // the cells, as `NumericPostings::range` decides for one
                // range: off the sorted list, cell by cell, when they are
                // few; else in one pass over the values. Decided for each
                // cell, a query could pass over all the values up to nine
                // times.
                let one = &self.one;
                let mut cells = Vec::with_capacity(ranges.len());
                let mut most = one.frozen.len() + one.recent.len();
                for &(from, to) in &ranges {
                    if let Some((start, end)) = order_bounds(from as f64, false, to as f64, true) {
                        let settled = one.settled_between(start, end);
                        most += settled.len();
                        cells.push((start, end, settled));
                    }
                }
                if most.saturating_mul(4) > one.values.len() {
                    for doc in one.has.iter() {
                        let hash = one.values[doc as usize] as u64;
                        if ranges.iter().any(|&(from, to)| from <= hash && hash < to) {
                            found.set(doc);
                        }
                    }
                } else {
                    for (start, end, settled) in cells {
                        one.range_in_order(start, end, settled, &mut found);
                    }
                }
                for &(from, to) in &ranges {
                    for &(hash, doc) in self.many.range((from, 0)..(to, 0)) {
                        if inside(hash) {
                            out.set(doc);
                        }
                    }
                }
            }
        }
        for doc in found.iter() {
            if inside(self.one.values[doc as usize] as u64) {
                out.set(doc);
            }
        }
    }

    fn bytes(&self) -> usize {
        // A B-tree entry some 26 bytes, as `NumericPostings::bytes` reckons;
        // a map entry its 32 bytes and a control byte.
        self.one.bytes() + self.many.len() * 26 + self.many_points.capacity() * 33 + self.many_heap
    }
}

/// A GEOSHAPE field's postings (#1096): by document id, its shape, parsed
/// when the document was written (`shape::keep`), outside this lock. The
/// shape is the document's own entry here, under the postings' lock like
/// its TAG and NUMERIC values: a query copies out the shapes it is to
/// measure and measures them with no lock held (`shape::resolve`).
#[derive(Debug, Clone, Default)]
struct ShapePostings {
    by_doc: Vec<Option<Arc<super::shape::Kept>>>,
    /// The bytes the shapes of `by_doc` take.
    heap: usize,
}

impl ShapePostings {
    fn set(&mut self, doc: u32, kept: Option<Arc<super::shape::Kept>>) {
        self.clear(doc);
        let Some(kept) = kept else { return };
        let at = doc as usize;
        if self.by_doc.len() <= at {
            self.by_doc.resize(at + 1, None);
        }
        self.heap += kept.bytes();
        self.by_doc[at] = Some(kept);
    }

    fn clear(&mut self, doc: u32) {
        if let Some(slot) = self.by_doc.get_mut(doc as usize)
            && let Some(kept) = slot.take()
        {
            self.heap -= kept.bytes();
        }
    }

    fn bytes(&self) -> usize {
        self.by_doc.capacity() * std::mem::size_of::<Option<Arc<super::shape::Kept>>>() + self.heap
    }
}

#[derive(Debug, Clone)]
struct FieldPostings {
    /// The field it is read from: a hash field's name, a JSON path.
    name: String,
    kind: Kind,
}

/// The TAG and NUMERIC postings of one index, and the document ids they are
/// in terms of. See the top of this file.
#[derive(Debug, Default)]
pub struct Postings {
    /// By id: the document's key.
    keys: Vec<Option<Arc<str>>>,
    ids: KeyIds,
    /// Ids given back by documents that left, to be given out again.
    free: Vec<u32>,
    /// Every id in use: every document of the index.
    live: Bits,
    fields: Vec<FieldPostings>,
    /// Queries do not use the postings (`FT.DEBUG POSTINGS index OFF`): every
    /// document is tried, as before there were any. For comparing the two.
    /// They are still kept.
    pub unused: bool,
    /// Queries read every document they match, not only those of the page
    /// they return, or those a count by a number cannot do without
    /// (`FT.DEBUG PAGE index OFF`): see `search::page_from_postings` and
    /// `search::count_by_number`.
    /// For comparing the two.
    pub read_all: bool,
    /// The ids in the order of their keys: see `KeyOrder`.
    order: KeyOrder,
    /// Writes so far: the thread settles what is left once it stops moving.
    writes: u64,
    /// Ids given back so far ([`Postings::given_back`]).
    given_back: u64,
    /// By id: its key's cluster hash slot, for a query in a cluster to keep
    /// only the documents of the slots its node serves without hashing
    /// every key it matches.
    slots: Vec<u16>,
    /// The index is on JSON: its GEO fields hold arrays of points.
    json: bool,
    /// By id: the number of its document's last write ([`Postings::written`]),
    /// which the order of the documents goes by (see `KeyOrder`).
    written: Vec<u64>,
    /// The number the next write is given.
    next_written: u64,
    /// A walk of the keyspace under way ([`Postings::begin_walk`]): the
    /// number it gives the documents it puts in, and how many walks there
    /// are besides the first.
    walk: Option<(u64, u32)>,
    /// From a snapshot, until the first walk ends: the keys of the
    /// documents in their order, each one's place its number
    /// ([`Postings::set_loaded_order`]).
    loaded: LoadedOrder,
    /// The documents written while an AOF replay put indexing off, each
    /// with the count of such writes at its last one ([`Postings::replayed`]):
    /// the walk after the replay puts them in in that order.
    replayed: ahash::AHashMap<Box<str>, u64>,
    replays: u64,
    /// Keys a replay renamed whose document was not written in it: the new
    /// key, and the key the snapshot gave its place under.
    renamed: ahash::AHashMap<Box<str>, Box<str>>,
    /// Snapshots writing their document order section
    /// ([`Postings::order_capture`]): each is told the keys of the
    /// documents that leave while it is written.
    captures: Vec<CaptureLog>,
}

/// The documents that left an index since a snapshot copied its numbers
/// ([`Postings::order_capture`]), by id, with their keys: the snapshot
/// lists them under the keys they had, not under those their ids go to.
pub type CaptureLog = Arc<parking_lot::Mutex<ahash::AHashMap<u32, Arc<str>>>>;

/// Keys one after the other in one buffer, each one's end beside: a
/// snapshot's order of the documents, read without an allocation a key.
#[derive(Debug, Default, Clone)]
pub struct KeyList {
    bytes: Vec<u8>,
    ends: Vec<u64>,
}

impl KeyList {
    pub fn push(&mut self, key: &[u8]) {
        self.bytes.extend_from_slice(key);
        self.ends.push(self.bytes.len() as u64);
    }

    /// The buffer, for a key of `len` bytes to be read into its end; then
    /// [`KeyList::seal`] it.
    pub fn room(&mut self, len: usize) -> &mut [u8] {
        let at = self.bytes.len();
        self.bytes.resize(at + len, 0);
        &mut self.bytes[at..]
    }

    /// The key read into [`KeyList::room`] is whole.
    pub fn seal(&mut self) {
        self.ends.push(self.bytes.len() as u64);
    }

    pub fn len(&self) -> usize {
        self.ends.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    /// Key `i`'s bytes.
    pub fn get(&self, i: usize) -> &[u8] {
        let start = if i == 0 { 0 } else { self.ends[i - 1] as usize };
        &self.bytes[start..self.ends[i] as usize]
    }

    pub fn iter(&self) -> impl Iterator<Item = &[u8]> + '_ {
        (0..self.len()).map(|i| self.get(i))
    }

    fn bytes(&self) -> usize {
        self.bytes.capacity() + self.ends.capacity() * 8
    }
}

impl<'a> FromIterator<&'a str> for KeyList {
    fn from_iter<I: IntoIterator<Item = &'a str>>(keys: I) -> Self {
        let mut list = Self::default();
        for key in keys {
            list.push(key.as_bytes());
        }
        list
    }
}

/// The keys of a snapshot's documents in their order, and each key's place,
/// found by its hash ([`Postings::set_loaded_order`]).
#[derive(Debug, Default)]
struct LoadedOrder {
    keys: KeyList,
    hasher: ahash::RandomState,
    places: hashbrown::HashTable<u32>,
}

impl LoadedOrder {
    fn new(keys: KeyList) -> Self {
        let hasher = ahash::RandomState::new();
        let mut places = hashbrown::HashTable::with_capacity(keys.len());
        for place in 0..keys.len() {
            let key = keys.get(place);
            let hash = hasher.hash_one(key);
            if places
                .find(hash, |&p: &u32| keys.get(p as usize) == key)
                .is_none()
            {
                places.insert_unique(hash, place as u32, |&p: &u32| {
                    hasher.hash_one(keys.get(p as usize))
                });
            }
        }
        Self {
            keys,
            hasher,
            places,
        }
    }

    fn place(&self, key: &str) -> Option<u64> {
        if self.keys.is_empty() {
            return None;
        }
        let key = key.as_bytes();
        self.places
            .find(self.hasher.hash_one(key), |&p| {
                self.keys.get(p as usize) == key
            })
            .map(|&p| u64::from(p))
    }

    fn bytes(&self) -> usize {
        self.keys.bytes() + self.places.capacity() * 5
    }
}

/// How long writes have to pause before what is left unmerged (a few runs,
/// some waiting ids, recent numbers) is merged anyway.
const QUIET: std::time::Duration = std::time::Duration::from_millis(100);

/// The least and the most time the postings' thread spends merging each
/// time it takes the lock (see [`tidy`]).
const STEP_LEAST: std::time::Duration = std::time::Duration::from_micros(100);
const STEP_MOST: std::time::Duration = std::time::Duration::from_millis(4);

// ── Sharing the postings ─────────────────────────────────────────────────────
//
// A query reads the postings under a read lock for as long as it takes to
// build its sets and pick its page: a broad NUMERIC range is hundreds of
// thousands of entries, a millisecond or more. A write that waited for the
// lock would wait for every query in front of it, and the lock being fair,
// the queries behind it would wait for the write: with queries coming one
// after the other, writes went at the queries' pace. So a write never waits
// for the lock. If it is free, the write is applied there and then; if not,
// it is queued (`Pending`), and whoever takes the lock next applies the
// queue first, in order: a write, the merging thread, or a query, which so
// sees every write that returned before it began.

/// What a write or a removal also does with the document's id, under the
/// postings' lock: the TEXT index's part of it, which is in terms of ids
/// (see `vector::IndexDef::text_write`). Run in the same hold of the lock
/// that gives the document its id, or before the one that gives it back,
/// whether the write was applied at once or queued: so the TEXT index never
/// names an id the postings do not give that document, and an id is not
/// given out again while it does.
///
/// Lock order: the postings, then the TEXT index. Nothing that holds the
/// TEXT index's lock waits for the postings' lock.
///
/// It is given the postings too: a GEOSHAPE field's parsed shape is put in
/// them by it (`Postings::set_shape`), in the same hold of the lock.
pub type WithId = Box<dyn FnOnce(&mut Postings, u32) + Send>;

/// A write that found the postings' lock taken.
enum Pending {
    Write {
        key: Box<str>,
        fields: Vec<(String, Arc<[u8]>)>,
        whole: bool,
        moves: bool,
        then: Option<WithId>,
    },
    Remove {
        key: Box<str>,
        first: Option<WithId>,
    },
}

/// Writes queued past this many wait for the lock instead: a bound on what
/// the queue holds when queries never let go of it.
const QUEUE_MAX: usize = 1 << 16;

/// The postings of an index and the writes queued for them: see above.
pub struct PostingsLock {
    lock: parking_lot::RwLock<Postings>,
    queue: parking_lot::Mutex<Vec<Pending>>,
    /// The queue is not empty: set and cleared under its mutex.
    queued: AtomicBool,
    /// A thread is doing the merging the postings are behind on ([`tidy`]).
    /// Set and cleared under the postings' write lock.
    tidying: AtomicBool,
}

impl std::fmt::Debug for PostingsLock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PostingsLock").finish_non_exhaustive()
    }
}

/// The postings of an index, shared by its clones.
pub type SharedPostings = Arc<PostingsLock>;

/// Exclusive access to the postings, the queue applied.
pub type PostingsWrite<'a> = parking_lot::RwLockWriteGuard<'a, Postings>;
/// Shared access to the postings, the queue applied.
pub type PostingsRead<'a> = parking_lot::RwLockReadGuard<'a, Postings>;

impl PostingsLock {
    pub fn new(postings: Postings) -> SharedPostings {
        Arc::new(Self {
            lock: parking_lot::RwLock::new(postings),
            queue: parking_lot::Mutex::new(Vec::new()),
            queued: AtomicBool::new(false),
            tidying: AtomicBool::new(false),
        })
    }

    /// Shared access, every write queued so far applied first.
    pub fn read(self: &Arc<Self>) -> PostingsRead<'_> {
        if !self.queued.load(SeqCst) {
            return self.lock.read();
        }
        let mut postings = self.lock.write();
        self.apply(&mut postings);
        let tidy_now = self.wants_tidy(&postings);
        let postings = parking_lot::RwLockWriteGuard::downgrade(postings);
        if tidy_now {
            tidy(self);
        }
        postings
    }

    /// Shared access to the postings as they are, what is queued left
    /// queued: for what writes do not change, or a query's second look at
    /// them, its first ([`PostingsLock::read`]) having applied the queue.
    pub fn peek(&self) -> PostingsRead<'_> {
        self.lock.read()
    }

    /// Exclusive access, every write queued so far applied first. Hand it
    /// back with [`PostingsLock::done`] once it has changed the postings, so
    /// that the merging it calls for is started.
    pub fn write(&self) -> PostingsWrite<'_> {
        let mut postings = self.lock.write();
        self.apply(&mut postings);
        postings
    }

    /// Let go of exclusive access from [`PostingsLock::write`]: start the
    /// merging the postings are now behind on, and apply what was queued
    /// meanwhile if the lock is free.
    pub fn done(self: &Arc<Self>, postings: PostingsWrite<'_>) {
        let tidy_now = self.wants_tidy(&postings);
        drop(postings);
        if tidy_now {
            tidy(self);
        }
        self.flush();
    }

    /// What the document at `key` holds now, from `fields` (see
    /// [`Postings::write_moving`]), and `then` run with its id: applied at
    /// once if the lock is free, queued if not. Its id, or [`NO_DOC`] if it
    /// was queued.
    pub fn write_fields(
        self: &Arc<Self>,
        key: &str,
        fields: &[(String, Arc<[u8]>)],
        whole: bool,
        moves: bool,
        then: Option<WithId>,
    ) -> u32 {
        if let Some(mut postings) = self.lock.try_write() {
            self.apply(&mut postings);
            let doc = postings.write_moving(key, fields, whole, moves);
            if let Some(then) = then {
                then(&mut postings, doc);
            }
            self.done(postings);
            return doc;
        }
        self.enqueue(Pending::Write {
            key: key.into(),
            fields: fields.to_vec(),
            whole,
            moves,
            then,
        });
        NO_DOC
    }

    /// The document at `key` has left the index ([`Postings::remove`]),
    /// `first` run with its id before it is given back: at once if the lock
    /// is free, queued if not.
    pub fn remove(self: &Arc<Self>, key: &str, first: Option<WithId>) {
        if let Some(mut postings) = self.lock.try_write() {
            self.apply(&mut postings);
            remove_with(&mut postings, key, first);
            self.done(postings);
            return;
        }
        self.enqueue(Pending::Remove {
            key: key.into(),
            first,
        });
    }

    fn enqueue(self: &Arc<Self>, write: Pending) {
        let full = {
            let mut queue = self.queue.lock();
            queue.push(write);
            self.queued.store(true, SeqCst);
            queue.len() >= QUEUE_MAX
        };
        if full {
            let postings = self.write();
            self.done(postings);
        } else {
            // Whoever held the lock may have let go of it before this was
            // queued, and found nothing to apply.
            self.flush();
        }
    }

    /// Apply what is queued while the lock is free; a holder of the lock
    /// applies it otherwise, or, at the latest, the next query.
    fn flush(self: &Arc<Self>) {
        while self.queued.load(SeqCst) {
            let Some(mut postings) = self.lock.try_write() else {
                return;
            };
            self.apply(&mut postings);
            let tidy_now = self.wants_tidy(&postings);
            drop(postings);
            if tidy_now {
                tidy(self);
            }
        }
    }

    /// Apply the queue, in order, under the write lock.
    fn apply(&self, postings: &mut Postings) {
        if !self.queued.load(SeqCst) {
            return;
        }
        let writes = {
            let mut queue = self.queue.lock();
            self.queued.store(false, SeqCst);
            std::mem::take(&mut *queue)
        };
        for write in writes {
            match write {
                Pending::Write {
                    key,
                    fields,
                    whole,
                    moves,
                    then,
                } => {
                    let doc = postings.write_moving(&key, &fields, whole, moves);
                    if let Some(then) = then {
                        then(postings, doc);
                    }
                }
                Pending::Remove { key, first } => remove_with(postings, &key, first),
            }
        }
    }

    /// Whether merging is due that no thread is doing: then the caller,
    /// once it has let go of the lock, starts one with [`tidy`]. Called
    /// under the lock.
    fn wants_tidy(&self, postings: &Postings) -> bool {
        postings.behind() && !self.tidying.swap(true, SeqCst)
    }
}

/// [`Postings::remove`] of `key`, `first` run with its id before.
fn remove_with(postings: &mut Postings, key: &str, first: Option<WithId>) {
    if let (Some(first), Some(id)) = (first, postings.id(key)) {
        first(postings, id);
    }
    postings.remove(key);
}

/// Do the merging `shared`'s postings are behind on, on a thread of its own,
/// a few steps at a time: each step holds the postings' write lock for a few
/// hundred entries, and the thread hands it to whoever waits after
/// [`STEP_LEAST`], or half as long as it waited for it. The caller had
/// [`PostingsLock::wants_tidy`] say so. Once nothing is due, what is left is
/// merged when writes have paused for [`QUIET`], so that a quiet index is
/// read off one list; then the thread ends.
fn tidy(shared: &SharedPostings) {
    let worker = Arc::clone(shared);
    let started = std::thread::Builder::new()
        .name("kividb-postings".into())
        .spawn_released(move || {
            let mut spare: Option<Vec<u32>> = None;
            loop {
                let wanted = worker.lock.read().spare_wanted();
                if wanted > 0 && spare.as_ref().is_none_or(|s| s.len() < wanted) {
                    spare = Some(vec![NO_PLACE; wanted + wanted / 8]);
                }
                let mut trash: Trash = Vec::new();
                let asked = std::time::Instant::now();
                let mut postings = worker.write();
                // Queries that hold the lock long make the thread wait long
                // for it, and the more they find unmerged, the longer they
                // hold it: so the longer it waited, the more it does, up to
                // half its wait.
                let budget = (asked.elapsed() / 2).clamp(STEP_LEAST, STEP_MOST);
                if postings.tidy_steps(&mut spare, &mut trash, budget) {
                    parking_lot::RwLockWriteGuard::unlock_fair(postings);
                    drop(trash);
                    continue;
                }
                if !postings.unsettled() {
                    // Under the lock: whoever holds it next and finds the
                    // postings behind starts another thread.
                    worker.tidying.store(false, SeqCst);
                    drop(postings);
                    worker.flush();
                    return;
                }
                let seen = postings.writes;
                drop(postings);
                std::thread::sleep(QUIET);
                let mut postings = worker.write();
                if postings.writes == seen {
                    postings.settle_all();
                }
            }
        });
    if started.is_err() {
        shared.tidying.store(false, SeqCst);
    }
}

impl Postings {
    /// Postings for the TAG and NUMERIC fields of `schema`.
    pub fn new(schema: &[SchemaField]) -> Self {
        Self::new_for(schema, false)
    }

    /// [`Postings::new`] for an index on JSON if `json`, whose GEO fields
    /// hold arrays of points.
    pub fn new_for(schema: &[SchemaField], json: bool) -> Self {
        let mut postings = Self {
            json,
            ..Self::default()
        };
        postings.add_fields(schema);
        postings
    }

    /// Start keeping postings for the TAG and NUMERIC fields of `fields`
    /// (`FT.ALTER`). They are empty: the caller fills them in.
    pub fn add_fields(&mut self, fields: &[SchemaField]) {
        for field in fields {
            let kind = match field.field_type {
                FieldType::Tag => Kind::Tag(TagPostings::new(
                    field.options.separator,
                    field.options.case_sensitive,
                )),
                FieldType::Numeric => Kind::Numeric(NumericPostings::default()),
                FieldType::Geo => Kind::Geo(GeoPostings::new(self.json)),
                FieldType::GeoShape { .. } => Kind::Shape(ShapePostings::default()),
                _ => continue,
            };
            self.fields.push(FieldPostings {
                name: field.name.clone(),
                kind,
            });
        }
    }

    /// Whether this index keeps postings at all: it has a TAG or a NUMERIC
    /// field.
    #[inline]
    pub fn enabled(&self) -> bool {
        !self.fields.is_empty()
    }

    /// Whether a write of the field `name` is one these postings keep.
    pub fn reads(&self, name: &str) -> bool {
        self.fields.iter().any(|f| f.name == name)
    }

    pub fn id(&self, key: &str) -> Option<u32> {
        self.ids.get(&self.keys, key)
    }

    pub fn key(&self, id: u32) -> Option<&Arc<str>> {
        self.keys.get(id as usize).and_then(Option::as_ref)
    }

    /// The cluster hash slot of document `id`'s key.
    #[inline]
    pub fn slot(&self, id: u32) -> u16 {
        self.slots.get(id as usize).copied().unwrap_or(0)
    }

    /// Every document of the index.
    pub fn live(&self) -> &Bits {
        &self.live
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// How many times an id has been given back (a document left, or every
    /// one did: [`Postings::clear`]). Ids are given out again, so a set of
    /// ids read before this moved may name, by an id given back and out
    /// again, a document it was not worked out for.
    pub fn given_back(&self) -> u64 {
        self.given_back
    }

    pub fn is_empty(&self) -> bool {
        self.ids.len() == 0
    }

    /// The document at `key`'s id, given it one if it has none: numbered as
    /// the next write, or as the walk under way puts documents in.
    pub fn ensure(&mut self, key: &str) -> u32 {
        let number = self.walk_number(key);
        self.ensure_as(key, number).0
    }

    /// The number the next write is given, taken.
    fn take_number(&mut self) -> u64 {
        let n = self.next_written;
        self.next_written += 1;
        n
    }

    /// [`Postings::ensure`]: a new id's document numbered `number`, or as the
    /// next write. Whether the id is new.
    fn ensure_as(&mut self, key: &str, number: Option<u64>) -> (u32, bool) {
        if let Some(id) = self.ids.get(&self.keys, key) {
            return (id, false);
        }
        let key: Arc<str> = Arc::from(key);
        let id = match self.free.pop() {
            Some(id) => {
                self.keys[id as usize] = Some(Arc::clone(&key));
                id
            }
            None => {
                self.keys.push(Some(Arc::clone(&key)));
                (self.keys.len() - 1) as u32
            }
        };
        let at = id as usize;
        if at >= self.slots.len() {
            self.slots.resize(at + 1, 0);
        }
        // Of the key's own bytes, not of its name (`key_bytes::text_of`).
        self.slots[at] = crate::cluster::key_hash_slot(&crate::key_bytes::bytes_of(&key));
        let walked = number.is_some();
        let number = number.unwrap_or_else(|| self.take_number());
        if at >= self.written.len() {
            self.written.resize(at + 1, 0);
        }
        self.written[at] = number;
        self.ids.insert(&self.keys, &key, id);
        self.live.set(id);
        if walked {
            self.order.added(id);
        } else {
            self.order.appended(id, number);
        }
        (id, true)
    }

    /// The document `id` was written again: it is now the last written.
    fn rewritten(&mut self, id: u32) {
        let number = self.take_number();
        self.written[id as usize] = number;
        self.order.appended(id, number);
    }

    /// The number of the last write of document `id`: documents written
    /// later have larger ones. Those a walk put in share one (see `KeyOrder`).
    #[inline]
    pub fn written(&self, id: u32) -> u64 {
        self.written.get(id as usize).copied().unwrap_or(u64::MAX)
    }

    /// The documents are about to be walked ([`Postings::write_doc`] of each):
    /// those the walk puts in are put in after every document written so
    /// far, all with one number, so that they go by their keys. Walks under
    /// way at once share it. Ended by [`Postings::end_walk`].
    pub fn begin_walk(&mut self) {
        match &mut self.walk {
            Some((_, more)) => *more += 1,
            None => {
                let base = self.next_written;
                // Those an AOF replay wrote after it, in the replay's order.
                self.next_written = base + 1 + self.replays;
                self.walk = Some((base, 0));
            }
        }
    }

    /// A walk is over. Once the last is, what a snapshot and a replay said
    /// of the order is let go of.
    pub fn end_walk(&mut self) {
        let Some((base, more)) = self.walk else {
            return;
        };
        if more > 0 {
            self.walk = Some((base, more - 1));
            return;
        }
        self.walk = None;
        self.loaded = LoadedOrder::default();
        self.replayed = Default::default();
        self.renamed = Default::default();
        self.replays = 0;
    }

    /// The number a walk gives the document at `key` if it puts it in: as
    /// the replay wrote it, after everything before the walk; else its place
    /// in the snapshot's order, before everything; else the walk's own.
    ///
    /// A snapshot's order is set ([`Postings::set_loaded_order`]) only for
    /// the walk that rebuilds an index from a loaded dataset: at start-up,
    /// while the server answers `LOADING`, and on a replica after a full
    /// sync, before it applies its master's stream. No write numbers a
    /// document meanwhile, so a document written during that walk is not
    /// given a snapshot place before it.
    fn walk_number(&self, key: &str) -> Option<u64> {
        let (base, _) = self.walk?;
        if let Some(n) = self.replayed.get(key) {
            return Some(base + n);
        }
        let under = self.renamed.get(key).map_or(key, |old| &**old);
        Some(self.loaded.place(under).unwrap_or(base))
    }

    /// The order of the documents, from a snapshot: their keys, first
    /// written first. The walk that puts them in gives each its place
    /// there, before every other. Before any document is in.
    pub fn set_loaded_order(&mut self, keys: KeyList) {
        self.next_written = self.next_written.max(keys.len() as u64 + 1);
        self.loaded = LoadedOrder::new(keys);
    }

    /// The document at `key` was written by an AOF replay that put indexing
    /// off: the walk after it puts it in in the order of these writes.
    pub fn replayed(&mut self, key: &str) {
        self.replays += 1;
        let n = self.replays;
        self.replayed.insert(key.into(), n);
    }

    /// An AOF replay that put indexing off renamed `from` to `to`: the walk
    /// gives `to` the number `from` would have had.
    pub fn replayed_rename(&mut self, from: &str, to: &str) {
        let origin = self.renamed.remove(from);
        match self.replayed.remove(from) {
            Some(n) => {
                self.replayed.insert(to.into(), n);
            }
            None => {
                self.replayed.remove(to);
                self.renamed
                    .insert(to.into(), origin.unwrap_or_else(|| from.into()));
            }
        }
    }

    /// `from` was renamed to `to` (`RENAME`): the document under `to` takes
    /// the number the one under `from` had, if it left a moment ago and
    /// `to` is a document of the index.
    pub fn carry(&mut self, to: &str, number: u64) {
        if let Some(id) = self.ids.get(&self.keys, to) {
            self.written[id as usize] = number;
            self.order.added(id);
        }
    }

    /// The number of the last write of the document at `key`, if it is one.
    pub fn number_of(&self, key: &str) -> Option<u64> {
        self.ids.get(&self.keys, key).map(|id| self.written(id))
    }

    /// Whether a walk of the keyspace is under way.
    pub fn walking(&self) -> bool {
        self.walk.is_some()
    }

    /// What the document order section is made of, copied with writes held
    /// (a snapshot reads the keys and orders them after): each id's number,
    /// the ids in use, and the log of the documents that leave from now on,
    /// which the snapshot reads their keys from.
    pub fn order_capture(&mut self) -> (Vec<u64>, Bits, CaptureLog) {
        self.captures.retain(|log| Arc::strong_count(log) > 1);
        let log = CaptureLog::default();
        self.captures.push(Arc::clone(&log));
        (self.written.clone(), self.live.clone(), log)
    }

    /// Tell the snapshots being written that document `id` (under `key`)
    /// leaves.
    fn leaves_captures(&mut self, id: u32, key: &Arc<str>) {
        if self.captures.is_empty() {
            return;
        }
        self.captures.retain(|log| Arc::strong_count(log) > 1);
        for log in &self.captures {
            log.lock().entry(id).or_insert_with(|| Arc::clone(key));
        }
    }

    fn behind(&self) -> bool {
        self.order.behind()
            || self.fields.iter().any(|f| match &f.kind {
                Kind::Numeric(n) => n.behind(),
                Kind::Geo(g) => g.one.behind(),
                Kind::Tag(_) | Kind::Shape(_) => false,
            })
    }

    /// Whether anything is left unmerged, due or not.
    fn unsettled(&self) -> bool {
        self.order.unsettled()
            || self.fields.iter().any(|f| match &f.kind {
                Kind::Numeric(n) => !n.recent.is_empty() || n.merging.is_some(),
                Kind::Geo(g) => !g.one.recent.is_empty() || g.one.merging.is_some(),
                Kind::Tag(_) | Kind::Shape(_) => false,
            })
    }

    /// Have the next steps merge everything left, due or not.
    pub fn settle_all(&mut self) {
        self.order.settle = true;
        for field in &mut self.fields {
            match &mut field.kind {
                Kind::Numeric(numbers) | Kind::Geo(GeoPostings { one: numbers, .. }) => {
                    numbers.settle = true;
                }
                Kind::Tag(_) | Kind::Shape(_) => {}
            }
        }
    }

    /// One step of the merging that is due, if any: true if there was.
    pub fn tidy_step(&mut self) -> bool {
        self.tidy_step_with(&mut None, &mut Vec::new())
    }

    /// [`Postings::tidy_step`], with a list of places made beforehand (see
    /// [`Postings::spare_wanted`]), and what it replaces left in `trash`.
    pub fn tidy_step_with(&mut self, spare: &mut Option<Vec<u32>>, trash: &mut Trash) -> bool {
        let order = OrderOf {
            keys: &self.keys,
            written: &self.written,
        };
        let mut did = self.order.step(order, spare, trash);
        for field in &mut self.fields {
            match &mut field.kind {
                Kind::Numeric(numbers) | Kind::Geo(GeoPostings { one: numbers, .. }) => {
                    did |= numbers.step(trash);
                }
                Kind::Tag(_) | Kind::Shape(_) => {}
            }
        }
        did
    }

    /// Steps of the merging that is due, one after the other for up to
    /// `budget`: true if there was any. It stops before a step that would
    /// make a list of places under the lock (see [`Postings::spare_wanted`])
    /// larger than `spare`.
    pub fn tidy_steps(
        &mut self,
        spare: &mut Option<Vec<u32>>,
        trash: &mut Trash,
        budget: std::time::Duration,
    ) -> bool {
        let start = std::time::Instant::now();
        if !self.tidy_step_with(spare, trash) {
            return false;
        }
        while start.elapsed() < budget
            && self.spare_wanted() <= spare.as_ref().map_or(0, Vec::len)
            && self.tidy_step_with(spare, trash)
        {}
        true
    }

    /// The length of the list of places the next step would make under the
    /// lock: 0 if none.
    pub fn spare_wanted(&self) -> usize {
        self.order.spare_wanted(self.keys.len())
    }

    /// Record what the document at `key` holds now, from `fields`, which are
    /// the fields that were written. With `whole`, they are all it has: a
    /// field kept here that is not among them is one it no longer holds.
    /// The document is now the last written. Returns its id.
    pub fn write(&mut self, key: &str, fields: &[(String, Arc<[u8]>)], whole: bool) -> u32 {
        self.write_moving(key, fields, whole, true)
    }

    /// [`Postings::write`]; a document the index has already is the last
    /// written only if `moves` (the write named a field of the index).
    pub fn write_moving(
        &mut self,
        key: &str,
        fields: &[(String, Arc<[u8]>)],
        whole: bool,
        moves: bool,
    ) -> u32 {
        self.writes += 1;
        let (id, new) = self.ensure_as(key, None);
        if moves && !new {
            self.rewritten(id);
        }
        let slots = self.keys.len();
        for field in &mut self.fields {
            let value = fields
                .iter()
                .find(|(n, _)| *n == field.name)
                .map(|(_, v)| &**v);
            if value.is_none() && !whole {
                continue;
            }
            match &mut field.kind {
                Kind::Tag(tags) => tags.set(id, value, slots),
                Kind::Numeric(numbers) => numbers.set(id, value),
                Kind::Geo(points) => points.set(id, value),
                // A shape written is put in by the write's `WithId`, parsed
                // before the lock was taken; one no longer held goes.
                Kind::Shape(shapes) => {
                    if value.is_none() {
                        shapes.clear(id);
                    }
                }
            }
        }
        id
    }

    /// [`Postings::write`] of a document's fields as an index reads them, by
    /// a walk of the keyspace: one it puts in takes the walk's number (see
    /// [`Postings::begin_walk`]), one the index has keeps its own.
    pub fn write_doc(&mut self, key: &str, doc: &super::Fields) -> u32 {
        self.writes += 1;
        let number = self.walk_number(key);
        let (id, _) = self.ensure_as(key, number);
        let slots = self.keys.len();
        for field in &mut self.fields {
            let value = doc.get_bytes(&field.name);
            match &mut field.kind {
                Kind::Tag(tags) => tags.set(id, value, slots),
                Kind::Numeric(numbers) => numbers.set(id, value),
                Kind::Geo(points) => points.set(id, value),
                // Put in by the walk, parsed before it took the lock
                // (`Postings::set_shape`).
                Kind::Shape(_) => {}
            }
        }
        id
    }

    /// The document at `key` has left the index: out of every set, and its
    /// id is given back.
    pub fn remove(&mut self, key: &str) {
        let Some(id) = self.ids.remove(&self.keys, key) else {
            return;
        };
        let slots = self.keys.len();
        for field in &mut self.fields {
            match &mut field.kind {
                Kind::Tag(tags) => tags.clear(id, slots),
                Kind::Numeric(numbers) => numbers.clear(id),
                Kind::Geo(points) => points.clear(id),
                Kind::Shape(shapes) => shapes.clear(id),
            }
        }
        if let Some(key) = self.keys[id as usize].take() {
            self.leaves_captures(id, &key);
        }
        self.live.unset(id);
        self.free.push(id);
        self.given_back += 1;
        self.order.removed(id);
    }

    /// Forget every document (the index is being filled again).
    pub fn clear(&mut self) {
        // Every document leaves, as far as a snapshot being written knows.
        if !self.captures.is_empty() {
            for id in self.live.iter().collect::<Vec<u32>>() {
                if let Some(key) = self.keys[id as usize].clone() {
                    self.leaves_captures(id, &key);
                }
            }
        }
        let mut fresh = Postings {
            unused: self.unused,
            read_all: self.read_all,
            json: self.json,
            given_back: self.given_back + 1,
            next_written: self.next_written,
            walk: self.walk,
            captures: std::mem::take(&mut self.captures),
            ..Postings::default()
        };
        for field in &self.fields {
            fresh.fields.push(FieldPostings {
                name: field.name.clone(),
                kind: match &field.kind {
                    Kind::Tag(t) => Kind::Tag(TagPostings::new(t.separator, t.case_sensitive)),
                    Kind::Numeric(_) => Kind::Numeric(NumericPostings::default()),
                    Kind::Geo(g) => Kind::Geo(GeoPostings::new(g.json)),
                    Kind::Shape(_) => Kind::Shape(ShapePostings::default()),
                },
            });
        }
        *self = fresh;
    }

    /// The documents a `@field:{…}` clause matches, if this field's postings
    /// are kept with the clause's separator and case: `None` otherwise.
    pub fn tag(
        &self,
        field: &str,
        values: &[String],
        prefixes: &[String],
        separator: char,
        case_sensitive: bool,
    ) -> Option<Bits> {
        let tags = self.tag_field(field, separator, case_sensitive)?;
        let mut out = Bits::new();
        tags.any_of(values, prefixes, &mut out);
        Some(out)
    }

    /// The postings of TAG field `field`, if they are kept with this
    /// separator and case.
    fn tag_field(
        &self,
        field: &str,
        separator: char,
        case_sensitive: bool,
    ) -> Option<&TagPostings> {
        self.fields.iter().find_map(|f| match &f.kind {
            Kind::Tag(t)
                if f.name == field
                    && t.separator == separator
                    && t.case_sensitive == case_sensitive =>
            {
                Some(t)
            }
            _ => None,
        })
    }

    /// At most how many documents [`Self::tag`] gives, without reading its
    /// sets: `None` where `tag` gives `None`.
    pub fn tag_most(
        &self,
        field: &str,
        values: &[String],
        prefixes: &[String],
        separator: char,
        case_sensitive: bool,
    ) -> Option<usize> {
        let tags = self.tag_field(field, separator, case_sensitive)?;
        Some(tags.most_of(values, prefixes))
    }

    /// Keep the documents of `ids` that [`Self::tag`] gives, each tried on
    /// its own: what an AND of a small set with a large one costs, instead
    /// of reading the large one. False (and `ids` as it was) where `tag`
    /// gives `None`.
    pub fn keep_tag(
        &self,
        field: &str,
        values: &[String],
        prefixes: &[String],
        separator: char,
        case_sensitive: bool,
        ids: &mut Bits,
    ) -> bool {
        let Some(tags) = self.tag_field(field, separator, case_sensitive) else {
            return false;
        };
        tags.keep_any_of(values, prefixes, ids);
        true
    }

    /// At most how many documents [`Self::range`] gives, from two binary
    /// searches: `None` where `range` gives `None`.
    pub fn range_most(
        &self,
        field: &str,
        lo: f64,
        lo_exclusive: bool,
        hi: f64,
        hi_exclusive: bool,
    ) -> Option<usize> {
        let numbers = self.numeric_field(field)?;
        Some(numbers.range_most(lo, lo_exclusive, hi, hi_exclusive))
    }

    /// Keep the documents of `ids` that [`Self::range`] gives, each tried
    /// by its own value. False (and `ids` as it was) where `range` gives
    /// `None`.
    pub fn keep_range(
        &self,
        field: &str,
        lo: f64,
        lo_exclusive: bool,
        hi: f64,
        hi_exclusive: bool,
        ids: &mut Bits,
    ) -> bool {
        let Some(numbers) = self.numeric_field(field) else {
            return false;
        };
        numbers.keep_in_range(lo, lo_exclusive, hi, hi_exclusive, ids);
        true
    }

    /// Keep the documents of `ids` that [`Self::not_equal`] gives: those
    /// with a number (NaN too) other than `value`. False (and `ids` as it
    /// was) where `not_equal` gives `None`.
    pub fn keep_not_equal(&self, field: &str, value: f64, ids: &mut Bits) -> bool {
        let Some(numbers) = self.numeric_field(field) else {
            return false;
        };
        ids.retain(|id| {
            numbers.has.get(id) && !(value..=value).contains(&numbers.values[id as usize])
        });
        true
    }

    /// How many documents hold tag `tag` in TAG field `field`: its document
    /// frequency, for relevance (see `score`).
    pub fn tag_docs(&self, field: &str, tag: &str) -> usize {
        self.fields
            .iter()
            .find_map(|f| match &f.kind {
                Kind::Tag(t) if f.name == field => {
                    t.number(tag).map(|n| t.tags[n as usize].1.len())
                }
                _ => None,
            })
            .unwrap_or(0)
    }

    fn numeric_field(&self, field: &str) -> Option<&NumericPostings> {
        self.fields.iter().find_map(|f| match &f.kind {
            Kind::Numeric(n) if f.name == field => Some(n),
            _ => None,
        })
    }

    /// The first `need` of `ids` (`of` of them) in the order their documents
    /// were written (see `KeyOrder`), or with `descending` the last ones,
    /// last first. `ran_out` is asked at each step of the walk that finds
    /// them, and once it says so they are the first of those found.
    pub fn first_written(
        &self,
        ids: &Bits,
        need: usize,
        of: usize,
        descending: bool,
        ran_out: &mut dyn FnMut() -> bool,
    ) -> Vec<u32> {
        if need == 0 {
            return Vec::new();
        }
        let order = OrderOf {
            keys: &self.keys,
            written: &self.written,
        };
        self.order.first(order, ids, need, of, descending, ran_out)
    }

    /// The postings of the NUMERIC field read from `field`, to order by.
    pub fn numbers(&self, field: &str) -> Option<Numbers<'_>> {
        self.numeric_field(field).map(Numbers)
    }

    /// The documents a `@field:[lo hi]` clause matches.
    pub fn range(
        &self,
        field: &str,
        lo: f64,
        lo_exclusive: bool,
        hi: f64,
        hi_exclusive: bool,
    ) -> Option<Bits> {
        let numbers = self.numeric_field(field)?;
        let mut out = Bits::new();
        numbers.range(lo, lo_exclusive, hi, hi_exclusive, &mut out);
        Some(out)
    }

    /// The documents a `@field:[lon lat radius unit]` clause (or a
    /// `GEOFILTER`) matches: those with a point of GEO field `field` within
    /// `radius_m` of (`lon`, `lat`).
    pub fn geo_within(&self, field: &str, lon: f64, lat: f64, radius_m: f64) -> Option<Bits> {
        let geo = self.fields.iter().find_map(|f| match &f.kind {
            Kind::Geo(g) if f.name == field => Some(g),
            _ => None,
        })?;
        let mut out = Bits::new();
        geo.within(lon, lat, radius_m, &mut out);
        Some(out)
    }

    /// Put `kept` in as the shape of document `id` in GEOSHAPE field
    /// `field` (or take its shape out, for `None`).
    pub fn set_shape(&mut self, field: &str, id: u32, kept: Option<Arc<super::shape::Kept>>) {
        for f in &mut self.fields {
            if let Kind::Shape(shapes) = &mut f.kind
                && f.name == field
            {
                shapes.set(id, kept);
                return;
            }
        }
    }

    /// The shapes of GEOSHAPE field `field`, by document id.
    pub fn shapes(&self, field: &str) -> Option<&[Option<Arc<super::shape::Kept>>]> {
        self.fields.iter().find_map(|f| match &f.kind {
            Kind::Shape(shapes) if f.name == field => Some(shapes.by_doc.as_slice()),
            _ => None,
        })
    }

    /// The documents a shape clause matched (`shape::resolve`) that still
    /// hold a value it matched: a document written since with another
    /// value is not one of them.
    pub fn shape_matching(&self, field: &str, verdicts: &super::shape::Verdicts) -> Option<Bits> {
        let shapes = self.shapes(field)?;
        let mut out = Bits::new();
        for id in verdicts.ids().iter() {
            if shapes
                .get(id as usize)
                .and_then(Option::as_ref)
                .is_some_and(|now| verdicts.holds(now.digest))
            {
                out.set(id);
            }
        }
        Some(out)
    }

    /// The documents a `@field != value` clause matches: those with a number
    /// there (NaN too, which equals nothing) but not `value`.
    pub fn not_equal(&self, field: &str, value: f64) -> Option<Bits> {
        let numbers = self.numeric_field(field)?;
        let mut out = numbers.has.clone();
        let mut equal = Bits::new();
        numbers.range(value, false, value, false, &mut equal);
        out.and_not(&equal);
        Some(out)
    }

    /// Bytes held: the id tables, and each field's postings.
    pub fn bytes(&self) -> PostingsBytes {
        let ids = self.keys.capacity() * 16
            + self.ids.capacity() * 5
            + self
                .keys
                .iter()
                .flatten()
                .map(|k| 16 + k.len())
                .sum::<usize>()
            + self.free.capacity() * 4
            + self.slots.capacity() * 2
            + self.written.capacity() * 8
            + self.loaded.bytes()
            + self.replayed.capacity() * 24
            + self.replayed.keys().map(|k| k.len()).sum::<usize>()
            + self.live.bytes()
            + self.order.bytes();
        let mut tags = 0;
        let mut numbers = 0;
        let mut shapes = 0;
        let mut tag_values = 0;
        for field in &self.fields {
            match &field.kind {
                Kind::Tag(t) => {
                    tags += t.bytes();
                    tag_values += t.numbers.len();
                }
                Kind::Numeric(n) => numbers += n.bytes(),
                Kind::Geo(g) => numbers += g.bytes(),
                Kind::Shape(s) => shapes += s.bytes(),
            }
        }
        PostingsBytes {
            ids,
            tags,
            numbers,
            shapes,
            tag_values,
        }
    }
}

/// The postings of one NUMERIC field, as `SORTBY` reads them.
pub struct Numbers<'a>(&'a NumericPostings);

impl<'a> Numbers<'a> {
    /// The documents whose field reads as a number, NaN included.
    pub fn has(&self) -> &'a Bits {
        &self.0.has
    }

    /// Whether some document's value is NaN: those are in no order here.
    pub fn any_nan(&self) -> bool {
        debug_assert_eq!(self.0.nans, self.0.has.count() - self.0.ordered);
        self.0.nans != 0
    }

    /// How many documents have a value other than NaN: what [`Numbers::walk`]
    /// goes through.
    pub fn ordered(&self) -> usize {
        self.0.ordered
    }

    /// The number document `id` holds, if it holds one.
    #[inline]
    pub fn value(&self, id: u32) -> Option<f64> {
        if self.0.has.get(id) {
            Some(self.0.values[id as usize])
        } else {
            None
        }
    }

    /// Every document with a value other than NaN, in the order of its
    /// value, ascending or descending, into `each` until it returns false:
    /// each with the value's place in that order, which is the same for
    /// equal values (minus zero and zero too). Equal values come in the
    /// order of their ids, or the reverse.
    pub fn walk(&self, ascending: bool, mut each: impl FnMut(u64, u32) -> bool) {
        self.0.walk(ascending, &mut each);
    }
}

/// What [`Postings::bytes`] counts, for `FT.INFO`.
#[derive(Debug, Clone, Copy, Default)]
pub struct PostingsBytes {
    pub ids: usize,
    pub tags: usize,
    pub numbers: usize,
    /// The GEOSHAPE fields' shapes.
    pub shapes: usize,
    /// Distinct tags, over all TAG fields.
    pub tag_values: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::FieldOptions;

    fn schema() -> Vec<SchemaField> {
        vec![
            SchemaField {
                name: "t".into(),
                field_type: FieldType::Tag,
                options: FieldOptions::default(),
            },
            SchemaField {
                name: "n".into(),
                field_type: FieldType::Numeric,
                options: FieldOptions::default(),
            },
        ]
    }

    fn put(p: &mut Postings, key: &str, t: &str, n: &str) -> u32 {
        p.write(
            key,
            &[
                ("t".to_string(), Arc::from(t.as_bytes())),
                ("n".to_string(), Arc::from(n.as_bytes())),
            ],
            true,
        )
    }

    fn keys(p: &Postings, bits: &Bits) -> Vec<String> {
        let mut out: Vec<String> = bits
            .iter()
            .map(|id| p.key(id).unwrap().to_string())
            .collect();
        out.sort();
        out
    }

    #[test]
    fn a_walk_gives_documents_their_place_in_a_snapshots_order() {
        let mut p = Postings::new(&schema());
        p.set_loaded_order(["k2", "k0", "k1"].into_iter().collect());
        // Written by a replay after the snapshot: after it, in its order.
        p.replayed("k1");
        p.replayed("k9");
        // Renamed in the replay: the new key keeps the old one's place.
        p.replayed_rename("k2", "k7");
        p.begin_walk();
        for key in ["k9", "k1", "k0", "k7", "k5"] {
            p.write_doc(key, &crate::types::HashFields::default());
        }
        p.end_walk();
        while p.tidy_step() {}
        let all = p.live().clone();
        let order: Vec<String> = p
            .first_written(&all, 5, 5, false, &mut || false)
            .into_iter()
            .map(|id| p.key(id).unwrap().to_string())
            .collect();
        // k7 under k2's place, k0; then k5, walked, not in either; then the
        // replay's, in its order.
        assert_eq!(order, ["k7", "k0", "k5", "k1", "k9"]);
        assert_eq!(p.loaded.bytes(), 0, "let go of once the walk is over");
        assert!(p.replayed.is_empty() && p.renamed.is_empty());
    }

    #[test]
    fn a_renamed_document_keeps_its_number() {
        let mut p = Postings::new(&schema());
        for key in ["a", "b", "c"] {
            put(&mut p, key, "x", "1");
        }
        let before = p.number_of("b").unwrap();
        p.remove("b");
        // Others leave and come between: the number goes with the command.
        for i in 0..100 {
            put(&mut p, &format!("d{i}"), "x", "1");
            p.remove(&format!("d{i}"));
        }
        put(&mut p, "z", "x", "1");
        p.carry("z", before);
        assert_eq!(p.number_of("z"), Some(before));
        while p.tidy_step() {}
        let all = p.live().clone();
        let order: Vec<String> = p
            .first_written(&all, 3, 3, false, &mut || false)
            .into_iter()
            .map(|id| p.key(id).unwrap().to_string())
            .collect();
        assert_eq!(order, ["a", "z", "c"]);
    }

    #[test]
    fn the_tail_drops_what_is_left_behind_and_keeps_its_order() {
        let mut p = Postings::new(&schema());
        for i in 0..100 {
            put(&mut p, &format!("k{i}"), "x", "1");
        }
        let base = p.order.tail.base;
        // Written again and again: most entries are left behind, and the
        // copy runs a step at a time, read between steps.
        let mut rounds = 0;
        while p.order.tail.copy.is_none() && !p.order.tail_due() {
            for i in 0..100 {
                put(&mut p, &format!("k{i}"), "x", "1");
            }
            rounds += 1;
        }
        assert!(rounds > 0 && p.order.tail.ids.len() >= TAIL_COPY_AT);
        let want = |p: &Postings| {
            let mut ids: Vec<u32> = p.live().iter().collect();
            ids.sort_by_key(|&id| p.written(id));
            ids
        };
        let whole = want(&p);
        let mut steps = 0;
        loop {
            let all = p.live().clone();
            let first = p.first_written(&all, 100, 100, false, &mut || false);
            assert_eq!(first, whole, "after {steps} steps");
            let last = p.first_written(&all, 100, 100, true, &mut || false);
            assert_eq!(last, whole.iter().rev().copied().collect::<Vec<u32>>());
            if !p.tidy_step() {
                break;
            }
            steps += 1;
        }
        // Only the entries of the documents as they are, from a later base.
        assert_eq!(p.order.tail.ids.len(), 100);
        assert_eq!(p.order.tail.live, 100);
        assert!(p.order.tail.base > base, "the offsets start again");
        assert_eq!(p.order.tail.offsets[0], 0);
    }

    #[test]
    fn bits_set_count_iterate_and_combine() {
        let mut a = Bits::new();
        for id in [0, 63, 64, 1000] {
            a.set(id);
        }
        assert_eq!(a.count(), 4);
        assert_eq!(a.iter().collect::<Vec<_>>(), vec![0, 63, 64, 1000]);
        let mut b = Bits::new();
        b.set(64);
        b.set(5);
        let mut and = a.clone();
        and.and_with(&b);
        assert_eq!(and.iter().collect::<Vec<_>>(), vec![64]);
        let mut or = b.clone();
        or.or_with(&a);
        assert_eq!(or.count(), 5);
        a.and_not(&b);
        assert_eq!(a.iter().collect::<Vec<_>>(), vec![0, 63, 1000]);
        a.unset(1000);
        assert!(!a.get(1000));
    }

    /// A list and a bitmap of the same ids answer alike to everything, and
    /// combined either way round give the same set as a model of it.
    #[test]
    fn a_list_and_a_bitmap_of_the_same_ids_are_one_set() {
        use std::collections::BTreeSet;
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move |below: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % below
        };
        let both = |ids: &BTreeSet<u32>| {
            let mut dense = Bits::new();
            ids.iter().for_each(|&id| dense.set(id));
            let sparse = Bits::from_sorted(ids.iter().copied().collect());
            (dense, sparse)
        };
        let same = |bits: &Bits, model: &BTreeSet<u32>, what: &str| {
            assert_eq!(
                bits.iter().collect::<Vec<_>>(),
                model.iter().copied().collect::<Vec<_>>(),
                "{what}"
            );
            assert_eq!(bits.count(), model.len(), "{what}");
            assert_eq!(bits.is_empty(), model.is_empty(), "{what}");
        };
        for round in 0..300 {
            let span = [70, 1000, 200_000][round % 3];
            let a: BTreeSet<u32> = (0..next(50)).map(|_| next(span) as u32).collect();
            let b: BTreeSet<u32> = (0..next(5000)).map(|_| next(span) as u32).collect();
            let (ad, as_) = both(&a);
            let (bd, bs) = both(&b);
            assert_eq!(ad, as_);
            for id in 0..80 {
                assert_eq!(ad.get(id), as_.get(id));
            }
            assert_eq!(ad.last(), a.last().copied(), "last");
            assert_eq!(as_.last(), a.last().copied(), "last");
            let mut made = as_.clone();
            made.make_bitmap(span as usize);
            assert!(!made.is_list() && !made.bitmap_pays(usize::MAX, 0));
            same(&made, &a, "make_bitmap");
            let and: BTreeSet<u32> = a.intersection(&b).copied().collect();
            let or: BTreeSet<u32> = a.union(&b).copied().collect();
            let not: BTreeSet<u32> = a.difference(&b).copied().collect();
            for (x, y) in [(&ad, &bd), (&ad, &bs), (&as_, &bd), (&as_, &bs)] {
                let mut r = x.clone();
                r.and_with(y);
                same(&r, &and, "and");
                let mut r = x.clone();
                r.or_with(y);
                same(&r, &or, "or");
                let mut r = x.clone();
                r.and_not(y);
                same(&r, &not, "and_not");
                let mut r = x.clone();
                r.retain(|id| id % 3 == 0);
                same(
                    &r,
                    &a.iter().copied().filter(|id| id % 3 == 0).collect(),
                    "retain",
                );
            }
            // Written to, a list grows into a bitmap past its most.
            let mut grow = as_.clone();
            let mut model = a.clone();
            for _ in 0..(SPARSE_MOST as u64 + next(100)) {
                let id = next(span) as u32;
                if next(4) == 0 {
                    grow.unset(id);
                    model.remove(&id);
                } else {
                    grow.set(id);
                    model.insert(id);
                }
            }
            same(&grow, &model, "set and unset");
            let mut ids = Bits::new();
            ids.or_ids(b.iter().rev().copied().chain(b.iter().copied()).collect());
            same(&ids, &b, "or_ids");
        }
    }

    #[test]
    fn tags_are_read_as_the_filter_reads_them() {
        let mut p = Postings::new(&schema());
        put(&mut p, "a", " Red , blue ", "1");
        put(&mut p, "b", "red", "2");
        put(&mut p, "c", "green", "3");
        let red = p.tag("t", &["red".into()], &[], ',', false).unwrap();
        assert_eq!(keys(&p, &red), ["a", "b"]);
        let pre = p
            .tag("t", &[], &["bl".into(), "gr".into()], ',', false)
            .unwrap();
        assert_eq!(keys(&p, &pre), ["a", "c"]);
        // Another separator is another way of reading: not these postings.
        assert!(p.tag("t", &["red".into()], &[], ';', false).is_none());
    }

    #[test]
    fn a_document_written_again_or_gone_leaves_its_old_sets() {
        let mut p = Postings::new(&schema());
        put(&mut p, "a", "red", "1");
        put(&mut p, "a", "blue", "5");
        assert!(
            p.tag("t", &["red".into()], &[], ',', false)
                .unwrap()
                .is_empty()
        );
        assert_eq!(p.range("n", 0.0, false, 2.0, false).unwrap().count(), 0);
        assert_eq!(p.range("n", 5.0, false, 5.0, false).unwrap().count(), 1);
        // A write of other fields leaves these alone.
        p.write("a", &[("x".to_string(), Arc::from(&b"y"[..]))], false);
        assert_eq!(
            p.tag("t", &["blue".into()], &[], ',', false)
                .unwrap()
                .count(),
            1
        );
        p.remove("a");
        assert!(
            p.tag("t", &["blue".into()], &[], ',', false)
                .unwrap()
                .is_empty()
        );
        assert!(p.live().is_empty());
        assert_eq!(p.slot(0), crate::cluster::key_hash_slot(b"a"));
        // Its id is given out again.
        assert_eq!(put(&mut p, "b", "red", "1"), 0);
    }

    /// The keys in `[lo, hi]` (ends as given) of field `n`, read both ways
    /// (`NumericPostings::range_read`): the two must agree.
    fn both_ways(p: &Postings, lo: f64, lx: bool, hi: f64, hx: bool) -> Vec<String> {
        let numbers = p.numeric_field("n").unwrap();
        let mut ways = [false, true].map(|by_value| {
            let mut bits = Bits::new();
            numbers.range_read(lo, lx, hi, hx, Some(by_value), &mut bits);
            keys(p, &bits)
        });
        assert_eq!(ways[0], ways[1], "in order, by value: {lo} {lx} {hi} {hx}");
        // And each document tried on its own, from every document.
        let mut each = p.live().clone();
        assert!(p.keep_range("n", lo, lx, hi, hx, &mut each));
        assert_eq!(keys(p, &each), ways[0], "one by one: {lo} {lx} {hi} {hx}");
        let most = p.range_most("n", lo, lx, hi, hx).unwrap();
        assert!(most >= ways[0].len(), "at most {most}: {lo} {lx} {hi} {hx}");
        std::mem::take(&mut ways[0])
    }

    #[test]
    fn a_clause_tried_one_document_at_a_time_keeps_what_its_set_holds() {
        let mut p = Postings::new(&schema());
        for (key, t, n) in [
            ("a", "red", "-0"),
            ("b", "red,blue", "0"),
            ("c", "Blue", "nan"),
            ("d", "", "x"),
            ("e", "green", "inf"),
            ("f", "grey, teal", "1"),
        ] {
            put(&mut p, key, t, n);
        }
        // Written again and gone: out of their old sets.
        put(&mut p, "a", "teal", "2");
        p.remove("e");
        let all = p.live().clone();
        let tag_cases: [(&[&str], &[&str]); 6] = [
            (&["red"], &[]),
            (&["blue", "teal"], &[]),
            (&["absent"], &[]),
            (&[], &["gr"]),
            (&["red"], &["te"]),
            (&[], &[]),
        ];
        for (values, prefixes) in tag_cases {
            let values: Vec<String> = values.iter().map(|v| v.to_string()).collect();
            let prefixes: Vec<String> = prefixes.iter().map(|v| v.to_string()).collect();
            let set = p.tag("t", &values, &prefixes, ',', false).unwrap();
            let mut each = all.clone();
            assert!(p.keep_tag("t", &values, &prefixes, ',', false, &mut each));
            assert_eq!(keys(&p, &each), keys(&p, &set), "{values:?} {prefixes:?}");
            let most = p.tag_most("t", &values, &prefixes, ',', false).unwrap();
            assert!(most >= set.count(), "{values:?} {prefixes:?}");
            // Kept with another separator: no postings to try it on.
            assert!(!p.keep_tag("t", &values, &prefixes, ';', false, &mut all.clone()));
        }
        for value in [0.0, -0.0, 1.0, 2.0, f64::NAN, f64::INFINITY] {
            let mut each = all.clone();
            assert!(p.keep_not_equal("n", value, &mut each));
            assert_eq!(
                keys(&p, &each),
                keys(&p, &p.not_equal("n", value).unwrap()),
                "!= {value}"
            );
        }
        assert!(!p.keep_range("t", 0.0, false, 1.0, false, &mut all.clone()));
    }

    #[test]
    fn ranges_and_their_ends() {
        let mut p = Postings::new(&schema());
        for (key, n) in [
            ("a", "-inf"),
            ("b", "-0"),
            ("c", "0"),
            ("d", "1.5"),
            ("e", "nan"),
            ("f", "x"),
            ("g", "inf"),
        ] {
            put(&mut p, key, "", n);
        }
        let r = |lo, lx, hi, hx| {
            let got = keys(&p, &p.range("n", lo, lx, hi, hx).unwrap());
            assert_eq!(got, both_ways(&p, lo, lx, hi, hx), "{lo} {lx} {hi} {hx}");
            got
        };
        assert_eq!(r(0.0, false, 0.0, false), ["b", "c"]);
        assert_eq!(r(-0.0, false, -0.0, false), ["b", "c"]);
        assert!(r(0.0, true, 0.0, false).is_empty());
        assert!(r(-0.0, false, 0.0, true).is_empty());
        assert!(r(f64::INFINITY, true, f64::INFINITY, false).is_empty());
        assert!(r(f64::NEG_INFINITY, false, f64::NEG_INFINITY, true).is_empty());
        assert_eq!(r(f64::INFINITY, false, f64::INFINITY, false), ["g"]);
        assert_eq!(r(f64::NEG_INFINITY, true, 1.5, false), ["b", "c", "d"]);
        assert_eq!(r(1.5, false, f64::INFINITY, true), ["d"]);
        assert_eq!(r(-0.0, true, f64::INFINITY, false), ["d", "g"]);
        assert_eq!(r(f64::NEG_INFINITY, false, 0.0, true), ["a"]);
        assert_eq!(
            r(f64::NEG_INFINITY, false, f64::INFINITY, false),
            ["a", "b", "c", "d", "g"]
        );
        assert!(r(2.0, false, 1.0, false).is_empty());
        assert!(r(1.5, true, 1.5, true).is_empty());
        assert!(r(f64::NAN, false, 1.0, false).is_empty());
        // NaN differs from everything; a value that is no number is not there.
        assert_eq!(
            keys(&p, &p.not_equal("n", 0.0).unwrap()),
            ["a", "d", "e", "g"]
        );
    }

    #[test]
    fn keys_come_in_their_order_through_writes_and_merges() {
        let mut p = Postings::new(&schema());
        let mut seed = 0x243f_6a88_85a3_08d3u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut ran_out = || false;
        for round in 0..30 {
            // Keys added, removed and added again: ids go to other keys, and
            // the waiting list grows past what makes a query merge it.
            for _ in 0..700 {
                let key = format!("k{}", next() % 6000);
                if next() % 3 == 0 {
                    p.remove(&key);
                } else {
                    put(&mut p, &key, "", "1");
                }
                // Merging a step at a time, as the thread does, and queries
                // in between: every state of it is read.
                if next() % 3 == 0 {
                    p.tidy_step();
                }
            }
            if round % 5 == 4 {
                while p.tidy_step() {}
            }
            if round % 7 == 6 {
                p.settle_all();
                while p.tidy_step() {}
                assert!(!p.order.unsettled(), "round {round}");
                assert!(!p.order.settle);
            }
            let keep = [100, 60, 20, 3][round % 4];
            let mut ids = Bits::new();
            for id in p.live().iter() {
                if next() % 100 < keep {
                    ids.set(id);
                }
            }
            let of = ids.count();
            let mut whole: Vec<u32> = ids.iter().collect();
            whole.sort_by_key(|&id| (p.written(id), p.key(id).unwrap().to_string()));
            let mut last_first = whole.clone();
            last_first.reverse();
            for need in [1, 2, 10, of / 3, of] {
                let need = need.min(of);
                let first = p.first_written(&ids, need, of, false, &mut ran_out);
                assert_eq!(
                    first.as_slice(),
                    &whole[..need],
                    "round {round}, {need} of {of}"
                );
                let last = p.first_written(&ids, need, of, true, &mut ran_out);
                assert_eq!(
                    last.as_slice(),
                    &last_first[..need],
                    "round {round}, the last {need} of {of}"
                );
            }
        }
        // Keys alike in their first sixteen bytes, and one a prefix of
        // another, put in by one walk: they share a number and go by key.
        let mut p = Postings::new(&schema());
        p.begin_walk();
        for key in [
            "same-sixteen-byteZ",
            "same-sixteen-byte",
            "same-sixteen-byteA",
            "s",
            "",
        ] {
            p.write_doc(key, &crate::types::HashFields::default());
        }
        p.end_walk();
        while p.tidy_step() {}
        let all = p.live().clone();
        let first: Vec<String> = p
            .first_written(&all, 5, 5, false, &mut ran_out)
            .into_iter()
            .map(|id| p.key(id).unwrap().to_string())
            .collect();
        assert_eq!(
            first,
            [
                "",
                "s",
                "same-sixteen-byte",
                "same-sixteen-byteA",
                "same-sixteen-byteZ"
            ]
        );
    }

    #[test]
    fn numbers_settled_and_recent_answer_as_one() {
        // Enough writes for several merges, values written again and gone
        // between them, every range and both walks checked against the
        // values themselves.
        let mut p = Postings::new(&schema());
        let mut seed = 0x1319_8a2e_0370_7344u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut model: std::collections::BTreeMap<String, f64> = Default::default();
        for round in 0..12 {
            for _ in 0..1500 {
                let key = format!("k{}", next() % 3000);
                match next() % 5 {
                    0 => {
                        p.remove(&key);
                        model.remove(&key);
                    }
                    1 => {
                        // No number: out of the field.
                        put(&mut p, &key, "", "x");
                        model.remove(&key);
                    }
                    _ => {
                        let v = (next() % 200) as f64 - 100.0;
                        put(&mut p, &key, "", &v.to_string());
                        model.insert(key, v);
                    }
                }
                if next() % 4 == 0 {
                    p.tidy_step();
                }
            }
            let numbers = p.numbers("n").unwrap();
            assert_eq!(numbers.ordered(), model.len(), "round {round}");
            assert!(!numbers.any_nan());
            for _ in 0..20 {
                let a = (next() % 220) as f64 - 110.0;
                let b = (next() % 220) as f64 - 110.0;
                let (lo, hi) = (a.min(b), a.max(b));
                let (lx, hx) = (next() % 2 == 0, next() % 2 == 0);
                let mut want: Vec<String> = model
                    .iter()
                    .filter(|&(_, &v)| {
                        (if lx { v > lo } else { v >= lo }) && (if hx { v < hi } else { v <= hi })
                    })
                    .map(|(k, _)| k.clone())
                    .collect();
                want.sort();
                let got = keys(&p, &p.range("n", lo, lx, hi, hx).unwrap());
                assert_eq!(got, want, "round {round}: {lo} {lx} {hi} {hx}");
                assert_eq!(both_ways(&p, lo, lx, hi, hx), want, "round {round}");
            }
            for ascending in [true, false] {
                let mut walked: Vec<(f64, u32)> = Vec::new();
                numbers.walk(ascending, |_, id| {
                    walked.push((numbers.value(id).unwrap(), id));
                    true
                });
                assert_eq!(walked.len(), model.len());
                let mut ids: Vec<u32> = walked.iter().map(|w| w.1).collect();
                ids.sort_unstable();
                ids.dedup();
                assert_eq!(ids.len(), walked.len(), "an id twice");
                assert!(walked.windows(2).all(|w| if ascending {
                    (w[0].0, w[0].1) < (w[1].0, w[1].1)
                } else {
                    (w[0].0, w[0].1) > (w[1].0, w[1].1)
                }));
            }
        }
    }

    #[test]
    fn numbers_are_walked_in_their_order_either_way() {
        let mut p = Postings::new(&schema());
        for (key, n) in [("a", "3"), ("b", "-1"), ("c", "3"), ("d", "x"), ("e", "-0")] {
            put(&mut p, key, "", n);
        }
        let numbers = p.numbers("n").unwrap();
        assert!(!numbers.any_nan());
        assert_eq!(numbers.ordered(), 4);
        assert_eq!(numbers.has().count(), 4);
        assert_eq!(numbers.value(p.id("d").unwrap()), None);
        assert_eq!(numbers.value(p.id("b").unwrap()), Some(-1.0));
        let walked = |ascending: bool| {
            let mut out = Vec::new();
            numbers.walk(ascending, |_, id| {
                out.push(p.key(id).unwrap().to_string());
                true
            });
            out
        };
        assert_eq!(walked(true), ["b", "e", "a", "c"]);
        assert_eq!(walked(false), ["c", "a", "e", "b"]);
        // Stopped by its callback.
        let mut seen = 0;
        numbers.walk(true, |_, _| {
            seen += 1;
            seen < 2
        });
        assert_eq!(seen, 2);
        put(&mut p, "f", "", "nan");
        assert!(p.numbers("n").unwrap().any_nan());
        assert!(p.numbers("t").is_none());
    }

    #[test]
    fn a_large_tag_set_becomes_a_bitmap_and_back() {
        let mut p = Postings::new(&schema());
        for i in 0..1000 {
            put(
                &mut p,
                &format!("k{i}"),
                if i % 2 == 0 { "even" } else { "odd" },
                "1",
            );
        }
        let even = p.tag("t", &["even".into()], &[], ',', false).unwrap();
        assert_eq!(even.count(), 500);
        for i in (0..1000).step_by(2).skip(5) {
            p.remove(&format!("k{i}"));
        }
        let even = p.tag("t", &["even".into()], &[], ',', false).unwrap();
        assert_eq!(keys(&p, &even), ["k0", "k2", "k4", "k6", "k8"]);
    }

    #[test]
    fn writes_that_find_the_lock_taken_are_queued_and_read_back() {
        // Two readers hold the lock most of the time, so that most writes
        // are queued, and the postings' thread merges meanwhile. Each writer
        // reads back what it wrote at once; in the end the postings are what
        // the writes, one after the other, make. Each write and removal also
        // runs a hook with the id, as the TEXT index's part does (`WithId`):
        // `named` is that index, by id; an id is never given to a key while
        // it still names another, and in the end it names what the postings
        // do.
        use std::collections::BTreeMap;
        use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
        let shared = PostingsLock::new(Postings::new(&schema()));
        let named: Arc<parking_lot::Mutex<BTreeMap<u32, String>>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let readers: Vec<_> = (0..2)
            .map(|_| {
                let shared = Arc::clone(&shared);
                let stop = Arc::clone(&stop);
                crate::cpus::spawn(move || {
                    while !stop.load(SeqCst) {
                        let p = shared.read();
                        let all = p.live().clone();
                        let first = p.first_written(&all, 10, all.count(), false, &mut || false);
                        assert!(first.len() <= 10);
                        std::thread::sleep(std::time::Duration::from_micros(300));
                    }
                })
            })
            .collect();
        let writers: Vec<_> = (0..4u64)
            .map(|w| {
                let shared = Arc::clone(&shared);
                let named = Arc::clone(&named);
                crate::cpus::spawn(move || {
                    let mut seed = 0x9e37_79b9_7f4a_7c15u64 ^ ((w + 1) << 40);
                    let mut next = move || {
                        seed ^= seed << 13;
                        seed ^= seed >> 7;
                        seed ^= seed << 17;
                        seed
                    };
                    let mut model: BTreeMap<String, Option<(String, u64)>> = BTreeMap::new();
                    let mut queued = 0;
                    for _ in 0..3000 {
                        let key = format!("w{w}:{}", next() % 400);
                        if next() % 5 == 0 {
                            let (gone, of) = (key.clone(), Arc::clone(&named));
                            let first: WithId = Box::new(move |_, id| {
                                assert_eq!(of.lock().remove(&id).as_deref(), Some(&*gone));
                            });
                            shared.remove(&key, Some(first));
                            assert_eq!(shared.read().id(&key), None);
                            model.insert(key, None);
                            continue;
                        }
                        let tag = format!("t{}", next() % 7);
                        let n = next() % 100;
                        let fields = [
                            ("t".to_string(), Arc::from(tag.as_bytes())),
                            ("n".to_string(), Arc::from(n.to_string().as_bytes())),
                        ];
                        let (to, of) = (key.clone(), Arc::clone(&named));
                        let then: WithId = Box::new(move |_, id| {
                            if let Some(was) = of.lock().insert(id, to.clone()) {
                                assert_eq!(was, to, "id {id} given out while it names {was}");
                            }
                        });
                        if shared.write_fields(&key, &fields, true, true, Some(then)) == NO_DOC {
                            queued += 1;
                        }
                        let p = shared.read();
                        let id = p.id(&key).expect("a write read back");
                        let tagged = p.tag("t", std::slice::from_ref(&tag), &[], ',', false);
                        assert!(tagged.unwrap().get(id));
                        let n = n as f64;
                        assert!(p.range("n", n, false, n, false).unwrap().get(id));
                        drop(p);
                        model.insert(key, Some((tag, n as u64)));
                    }
                    (model, queued)
                })
            })
            .collect();
        let mut model = BTreeMap::new();
        let mut queued = 0;
        for writer in writers {
            let (written, q) = writer.join().unwrap();
            model.extend(written);
            queued += q;
        }
        stop.store(true, SeqCst);
        for reader in readers {
            reader.join().unwrap();
        }
        assert!(queued > 0, "no write found the lock taken");
        let p = shared.read();
        let named = named.lock();
        assert_eq!(named.len(), p.len());
        for (id, key) in named.iter() {
            assert_eq!(p.key(*id).map(|k| &**k), Some(key.as_str()));
        }
        let live: Vec<(&String, &(String, u64))> = model
            .iter()
            .filter_map(|(key, doc)| doc.as_ref().map(|doc| (key, doc)))
            .collect();
        assert_eq!(p.len(), live.len());
        assert_eq!(p.live().count(), live.len());
        for t in 0..7 {
            let tag = format!("t{t}");
            let want: Vec<String> = live
                .iter()
                .filter(|(_, doc)| doc.0 == tag)
                .map(|(key, _)| key.to_string())
                .collect();
            let got = p.tag("t", &[tag], &[], ',', false).unwrap();
            assert_eq!(keys(&p, &got), want);
        }
        for n in 0..100u64 {
            let want: Vec<String> = live
                .iter()
                .filter(|(_, doc)| doc.1 == n)
                .map(|(key, _)| key.to_string())
                .collect();
            let n = n as f64;
            assert_eq!(keys(&p, &p.range("n", n, false, n, false).unwrap()), want);
        }
        let all = p.live().clone();
        let first: Vec<String> = p
            .first_written(&all, live.len(), live.len(), false, &mut || false)
            .into_iter()
            .map(|id| p.key(id).unwrap().to_string())
            .collect();
        let mut ids: Vec<u32> = all.iter().collect();
        ids.sort_by_key(|&id| p.written(id));
        let want: Vec<String> = ids
            .iter()
            .map(|&id| p.key(id).unwrap().to_string())
            .collect();
        assert_eq!(first, want);
    }
}
