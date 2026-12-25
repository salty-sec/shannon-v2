//! How fast each agent is, from what its model server measures with every step.
//!
//! The coordinator gives out work by it, and it has to do so before anybody has worked. So the last known speeds are
//! kept for the next team: a file with nothing in it but a computer, a profile and two numbers for each.

use super::write_private;
use crate::{agent::state_dir, board::Pace};
use serde_json::Value;
use std::{collections::BTreeMap, path::PathBuf};

/// How much of what was measured before still counts after another step: the last twenty or so matter.
const KEPT: f64 = 0.95;

/// What one agent's steps took, the older ones counting for less.
#[derive(Default)]
pub(super) struct Meter {
    tokens: f64,
    writing: f64,
    steps: f64,
    waiting: f64,
}

impl Meter {
    /// Count a step, from the usage its Betty reports.
    pub fn add(&mut self, usage: &Value) -> Option<Pace> {
        let n = |k: &str| usage.get(k).and_then(Value::as_f64).filter(|v| *v > 0.0);
        if let (Some(tokens), Some(rate)) = (n("completion_tokens"), n("write_tps")) {
            self.tokens = self.tokens * KEPT + tokens;
            self.writing = self.writing * KEPT + tokens / rate;
        }
        if let Some(took) = n("total_s") {
            self.steps = self.steps * KEPT + 1.0;
            self.waiting = self.waiting * KEPT + took;
        }
        self.pace()
    }

    pub fn pace(&self) -> Option<Pace> {
        (self.writing > 0.0 && self.steps > 0.0).then_some(Pace {
            writes: self.tokens / self.writing,
            step: self.waiting / self.steps,
        })
    }
}

fn path() -> PathBuf {
    state_dir().join("swarm").join("speeds.json")
}

fn known() -> BTreeMap<String, Pace> {
    std::fs::read(path())
        .ok()
        .and_then(|t| serde_json::from_slice(&t).ok())
        .unwrap_or_default()
}

fn key(host: &str, profile: &str) -> String {
    format!("{} {}", host.trim(), profile.trim())
}

/// How fast this profile was on this computer the last time.
pub(super) fn before(host: &str, profile: &str) -> Option<Pace> {
    known().remove(&key(host, profile))
}

/// Keep it for the next team. Not being able to is no reason to trouble anyone.
pub(super) fn keep(host: &str, profile: &str, pace: Pace) {
    let mut all = known();
    all.insert(key(host, profile), pace);
    let path = path();
    let _ = path.parent().map(std::fs::create_dir_all);
    if let Ok(text) = serde_json::to_string_pretty(&all) {
        let _ = write_private(&path, &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_long_answer_says_more_about_the_speed_than_a_short_one() {
        let mut m = Meter::default();
        assert!(m.add(&json!({"prompt_tokens": 9})).is_none());
        m.add(&json!({"completion_tokens": 10, "write_tps": 10.0, "total_s": 3.0}));
        let p = m
            .add(&json!({"completion_tokens": 900, "write_tps": 100.0, "total_s": 11.0}))
            .unwrap();
        assert!((90.0..95.0).contains(&p.writes), "{p:?}");
        assert!((7.0..8.0).contains(&p.step), "{p:?}");
    }

    #[test]
    fn what_was_measured_long_ago_fades() {
        let mut m = Meter::default();
        m.add(&json!({"completion_tokens": 100, "write_tps": 10.0, "total_s": 10.0}));
        for _ in 0..80 {
            m.add(&json!({"completion_tokens": 100, "write_tps": 100.0, "total_s": 1.0}));
        }
        assert!(m.pace().unwrap().writes > 95.0);
    }
}
