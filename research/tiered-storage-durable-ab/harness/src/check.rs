use crate::engine::LOp;
use std::collections::BTreeMap;

pub type State = BTreeMap<u32, Vec<u8>>;

/// The engine's promise at a point of the run, as prefixes of its write history.
/// With `only`, recovery must give exactly one of those prefixes (AOF off: the checkpoints);
/// otherwise any prefix from `lo` to `hi` (AOF on: synced writes to issued writes).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mark {
    pub lo: usize,
    pub hi: usize,
    pub only: Option<Vec<usize>>,
}

impl Mark {
    pub fn allows(&self, k: usize) -> bool {
        match &self.only {
            Some(cuts) => cuts.contains(&k),
            None => k >= self.lo && k <= self.hi,
        }
    }

    pub fn encode(&self) -> String {
        match &self.only {
            Some(c) => {
                let s: Vec<String> = c.iter().map(|k| k.to_string()).collect();
                format!("only {}", s.join(","))
            }
            None => format!("range {} {}", self.lo, self.hi),
        }
    }

    pub fn decode(s: &str) -> Option<Mark> {
        let mut it = s.split_whitespace();
        match it.next()? {
            "only" => {
                let cuts = it.next()?.split(',').map(|k| k.parse().ok()).collect::<Option<Vec<_>>>()?;
                Some(Mark { lo: 0, hi: 0, only: Some(cuts) })
            }
            "range" => Some(Mark { lo: it.next()?.parse().ok()?, hi: it.next()?.parse().ok()?, only: None }),
            _ => None,
        }
    }
}

/// S_0 .. S_n: the dataset after each prefix of the history.
pub fn states(history: &[LOp]) -> Vec<State> {
    let mut out = Vec::with_capacity(history.len() + 1);
    let mut s = State::new();
    out.push(s.clone());
    for op in history {
        match op {
            LOp::Set(k, v) => {
                s.insert(*k, v.clone());
            }
            LOp::Del(k) => {
                s.remove(k);
            }
        }
        out.push(s.clone());
    }
    out
}

pub fn verdict(recovered: &State, mark: &Mark, states: &[State]) -> Result<usize, String> {
    for (k, s) in states.iter().enumerate() {
        if mark.allows(k) && s == recovered {
            return Ok(k);
        }
    }
    let matching: Vec<usize> = states.iter().enumerate().filter(|(_, s)| *s == recovered).map(|(k, _)| k).collect();
    if matching.is_empty() {
        Err(format!("recovered state matches no prefix of the history (promise {})", mark.encode()))
    } else {
        Err(format!("recovered prefix {:?} is outside the promise {}", matching, mark.encode()))
    }
}
