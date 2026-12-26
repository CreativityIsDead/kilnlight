use crate::blueprint::HARD_MAX_ITERATIONS;
use crate::critic::report::Scores;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub max_iterations: u8,
    pub min_score: u8,
    /// Rounds in a row without progress before the loop stops.
    #[serde(default = "default_patience")]
    pub patience: u8,
    pub history: Vec<Entry>,
    pub best: Option<u8>,
    #[serde(default)]
    pub malformed: u8,
}

pub(crate) fn default_patience() -> u8 {
    2
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub iter: u8,
    pub blueprint_digest: u64,
    pub project_digest: u64,
    pub lint_errors: u32,
    pub lint_warnings: u32,
    pub stray: u32,
    pub scores: Scores,
    pub composite: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Pass,
    Repair,
    RepairLint,
    StopMaxIter,
    StopRepeat,
    StopNoProgress,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateOut {
    pub verdict: Verdict,
    pub reasons: Vec<String>,
    pub restore: Option<u8>,
    pub best: u8,
    pub iterations_left: u8,
}

/// Cap from the blueprint, never above the hard maximum.
pub fn max_iterations(requested: u8) -> u8 {
    requested.clamp(1, HARD_MAX_ITERATIONS)
}

/// Highest composite among lint-clean entries; else fewest errors, then highest composite. Ties → earliest.
pub fn best_iter(history: &[Entry]) -> Option<u8> {
    let clean: Vec<&Entry> = history.iter().filter(|e| e.lint_errors == 0).collect();
    let pool: Vec<&Entry> = if clean.is_empty() {
        history.iter().collect()
    } else {
        clean
    };
    pool.into_iter()
        .min_by(|a, b| {
            if history.iter().any(|e| e.lint_errors == 0) {
                b.composite.cmp(&a.composite).then(a.iter.cmp(&b.iter))
            } else {
                a.lint_errors
                    .cmp(&b.lint_errors)
                    .then(b.composite.cmp(&a.composite))
                    .then(a.iter.cmp(&b.iter))
            }
        })
        .map(|e| e.iter)
}

fn strictly_better(cur: &Entry, best: &Entry) -> bool {
    cur.lint_errors < best.lint_errors
        || (cur.lint_errors == best.lint_errors && cur.composite > best.composite)
}

/// Rounds without progress at the end of `history`. A round makes progress when it beats the best before it,
/// or when it raises an axis that never scored above 2.
fn idle_rounds(history: &[Entry]) -> u8 {
    let mut idle = 0u8;
    for n in 1..history.len() {
        let (before, cur) = (&history[..n], &history[n]);
        let best = best_iter(before);
        let better = before
            .iter()
            .find(|e| Some(e.iter) == best)
            .is_none_or(|b| strictly_better(cur, b));
        let raised = cur
            .scores
            .each()
            .into_iter()
            .enumerate()
            .any(|(axis, (_, score))| {
                let top = before
                    .iter()
                    .map(|e| e.scores.each()[axis].1)
                    .max()
                    .unwrap_or(0);
                top <= 2 && score > top
            });
        idle = if better || raised {
            0
        } else {
            idle.saturating_add(1)
        };
    }
    idle
}

/// Pure decision table. First matching row wins.
///
/// ```
/// use kilnlight_studio::critic::gate::{decide, Entry, State, Verdict};
/// use kilnlight_studio::critic::report::Scores;
/// let scores = Scores::all(5);
/// let cur = Entry { iter: 1, blueprint_digest: 1, project_digest: 1, lint_errors: 0, lint_warnings: 0, stray: 0, scores: scores.clone(), composite: scores.composite() };
/// let state = State { max_iterations: 3, min_score: 4, patience: 2, history: vec![], best: None, malformed: 0 };
/// assert_eq!(decide(&state, &cur).verdict, Verdict::Pass);
/// ```
pub fn decide(state: &State, cur: &Entry) -> GateOut {
    let mut history = state.history.clone();
    history.push(cur.clone());
    let best = best_iter(&history).unwrap_or(cur.iter);
    let restore = |best: u8, cur: u8| (best != cur).then_some(best);
    let left = state.max_iterations.saturating_sub(cur.iter);

    if cur.lint_errors == 0 && cur.scores.all_at_least(state.min_score) {
        return GateOut {
            verdict: Verdict::Pass,
            reasons: vec!["lint clean and every score meets the minimum".into()],
            restore: None,
            best,
            iterations_left: left,
        };
    }
    if state
        .history
        .iter()
        .any(|e| e.blueprint_digest == cur.blueprint_digest)
    {
        return GateOut {
            verdict: Verdict::StopRepeat,
            reasons: vec!["blueprint digest matches an earlier iteration".into()],
            restore: restore(best, cur.iter),
            best,
            iterations_left: left,
        };
    }
    if cur.iter >= state.max_iterations {
        return GateOut {
            verdict: Verdict::StopMaxIter,
            reasons: vec![format!(
                "iteration {} reached the cap {}",
                cur.iter, state.max_iterations
            )],
            restore: restore(best, cur.iter),
            best,
            iterations_left: 0,
        };
    }
    let idle = idle_rounds(&history);
    if idle >= state.patience.max(1) {
        return GateOut {
            verdict: Verdict::StopNoProgress,
            reasons: vec![format!("{idle} rounds in a row without progress")],
            restore: restore(best, cur.iter),
            best,
            iterations_left: left,
        };
    }
    let fall_back = (best != cur.iter).then(|| {
        format!("round {best} is still the best: start again from it with `critic restore --iter {best}`")
    });
    if cur.lint_errors > 0 {
        return GateOut {
            verdict: Verdict::RepairLint,
            reasons: std::iter::once(format!("{} lint errors", cur.lint_errors))
                .chain(fall_back)
                .collect(),
            restore: None,
            best,
            iterations_left: left,
        };
    }
    GateOut {
        verdict: Verdict::Repair,
        reasons: std::iter::once(format!("scores below the minimum of {}", state.min_score))
            .chain(fall_back)
            .collect(),
        restore: None,
        best,
        iterations_left: left,
    }
}
