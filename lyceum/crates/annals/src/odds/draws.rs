//! Running totals: each entry of the list says how likely it and those before it are together, and
//! what an entry's own share is follows from the one before.

/// A generator entry's chance: always, or a step of the draw in a set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Draw {
    Always,
    Chance { set: usize, step: f64 },
}

/// The draw a generator's running totals write, as the server reads them: each entry's step is
/// its total less the one before it, a lower total starting a new set, -1 always.
#[must_use]
pub fn draws(totals: &[f64]) -> Vec<Draw> {
    let mut last = 0.0f64;
    let mut set = 0usize;
    let mut seen = false;
    totals
        .iter()
        .map(|t| {
            if *t < 0.0 {
                return Draw::Always;
            }
            if seen && *t < last {
                last = 0.0;
                set += 1;
            }
            seen = true;
            let step = t - last;
            last = *t;
            Draw::Chance { set, step }
        })
        .collect()
}

/// The running totals that write `d`: each set's steps added up in turn, -1 always.
#[must_use]
pub fn totals(d: &[Draw]) -> Vec<f64> {
    let mut sum = 0.0;
    let mut set = None;
    d.iter()
        .map(|x| match x {
            Draw::Always => -1.0,
            Draw::Chance { set: s, step } => {
                if set != Some(*s) {
                    sum = 0.0;
                    set = Some(*s);
                }
                sum += step;
                sum
            }
        })
        .collect()
}

/// Each entry's share of the draw, in percent (`None` for always).
#[must_use]
pub fn percents(d: &[Draw]) -> Vec<Option<f64>> {
    let total: f64 = d
        .iter()
        .map(|x| match x {
            Draw::Chance { step, .. } => *step,
            Draw::Always => 0.0,
        })
        .sum();
    d.iter()
        .map(|x| match x {
            Draw::Always => None,
            Draw::Chance { step, .. } => Some(if total > 0.0 {
                step / total * 100.0
            } else {
                0.0
            }),
        })
        .collect()
}

/// A change of a generator's draw that is not made: one of its sets would read back as part of
/// the set before it (its first entry as likely as all of that set), and the server would draw
/// the two as one, at other shares than those set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JoinsSets {
    /// The set that would join the one before it, and that one, counted from 1.
    pub set: usize,
    pub before: usize,
}

/// `d`'s sets numbered from 0 in the order they come, one left empty gone.
fn compact(d: &mut [Draw]) {
    let mut seen: Vec<usize> = Vec::new();
    for x in d.iter_mut() {
        if let Draw::Chance { set, .. } = x {
            let at = seen.iter().position(|s| s == set).unwrap_or_else(|| {
                seen.push(*set);
                seen.len() - 1
            });
            *set = at;
        }
    }
}

/// Whether `d` (its sets numbered in order) reads back as written: each set's first step below
/// what the set before it adds up to.
///
/// # Errors
/// The first set that would read back as part of the one before it.
fn readable(d: &[Draw]) -> Result<(), JoinsSets> {
    let mut sums: Vec<f64> = Vec::new();
    let mut firsts: Vec<f64> = Vec::new();
    for x in d {
        if let Draw::Chance { set, step } = x {
            if sums.len() <= *set {
                sums.resize(set + 1, 0.0);
                firsts.resize(set + 1, *step);
            }
            sums[*set] += step;
        }
    }
    match (1..sums.len()).find(|s| firsts[*s] >= sums[s - 1] - 1e-6) {
        Some(s) => Err(JoinsSets {
            set: s + 1,
            before: s,
        }),
        None => Ok(()),
    }
}

/// `next` written over `d` when it reads back as written, its sets numbered in order.
///
/// # Errors
/// A set of `next` that would read back as part of the one before it; `d` is as it was.
fn commit(d: &mut Vec<Draw>, mut next: Vec<Draw>) -> Result<(), JoinsSets> {
    compact(&mut next);
    readable(&next)?;
    *d = next;
    Ok(())
}

/// The total of `d`'s steps, or 1 for none: what new steps add up to.
fn scale_of(d: &[Draw]) -> f64 {
    let t: f64 = d
        .iter()
        .map(|x| match x {
            Draw::Chance { step, .. } => *step,
            Draw::Always => 0.0,
        })
        .sum();
    if t > 0.0 {
        t
    } else {
        1.0
    }
}

/// Entry `i` of `d` given share `percent` of the draw; the others keep their shares among them
/// in the rest. An entry made always joins the set of the entry before it.
///
/// # Errors
/// A set that would then read back as part of the one before it; nothing is changed.
pub fn set_share(d: &mut Vec<Draw>, i: usize, percent: f64) -> Result<(), JoinsSets> {
    if i >= d.len() {
        return Ok(());
    }
    let mut next = d.clone();
    let p = percent.clamp(0.0, 100.0);
    let scale = scale_of(&next);
    let shares = percents(&next);
    let old = shares[i].unwrap_or(0.0);
    let others: Vec<usize> = (0..next.len())
        .filter(|j| *j != i && shares[*j].is_some())
        .collect();
    let set = match next[i] {
        Draw::Chance { set, .. } => set,
        Draw::Always => (0..i)
            .rev()
            .find_map(|j| match next[j] {
                Draw::Chance { set, .. } => Some(set),
                Draw::Always => None,
            })
            .or_else(|| {
                (i + 1..next.len()).find_map(|j| match next[j] {
                    Draw::Chance { set, .. } => Some(set),
                    Draw::Always => None,
                })
            })
            .unwrap_or(0),
    };
    #[allow(clippy::cast_precision_loss)] // a generator's few entries
    let n = others.len() as f64;
    for j in &others {
        let q = shares[*j].unwrap_or(0.0);
        let new = if old < 100.0 - 1e-9 {
            q * (100.0 - p) / (100.0 - old)
        } else {
            (100.0 - p) / n
        };
        if let Draw::Chance { step, .. } = &mut next[*j] {
            *step = new / 100.0 * scale;
        }
    }
    next[i] = Draw::Chance {
        set,
        step: p / 100.0 * scale,
    };
    commit(d, next)
}

/// Entry `i` of `d` made always; the others' shares grow to fill the draw.
///
/// # Errors
/// As [`set_share`].
pub fn set_always(d: &mut Vec<Draw>, i: usize) -> Result<(), JoinsSets> {
    let mut next = d.clone();
    if let Some(x) = next.get_mut(i) {
        *x = Draw::Always;
    }
    commit(d, next)
}

/// A new entry at the end of `d`: the whole draw when it has no other by chance, else an even
/// share, in the last set.
///
/// # Errors
/// As [`set_share`].
pub fn add_draw(d: &mut Vec<Draw>) -> Result<(), JoinsSets> {
    let chances = d
        .iter()
        .filter(|x| matches!(x, Draw::Chance { .. }))
        .count();
    let set = d
        .iter()
        .rev()
        .find_map(|x| match x {
            Draw::Chance { set, .. } => Some(*set),
            Draw::Always => None,
        })
        .unwrap_or(0);
    let mut next = d.clone();
    next.push(Draw::Chance {
        set,
        step: if chances == 0 { 1.0 } else { 0.0 },
    });
    if chances > 0 {
        #[allow(clippy::cast_precision_loss)] // a generator's few entries
        let even = 100.0 / (chances as f64 + 1.0);
        let i = next.len() - 1;
        set_share(&mut next, i, even)?;
    }
    commit(d, next)
}

/// Entry `i` of `d` taken away; the others' shares grow to fill the draw.
///
/// # Errors
/// As [`set_share`].
pub fn remove_draw(d: &mut Vec<Draw>, i: usize) -> Result<(), JoinsSets> {
    let mut next = d.clone();
    if i < next.len() {
        next.remove(i);
    }
    commit(d, next)
}

/// Entries `a` and `b` of `d` changed places.
///
/// # Errors
/// As [`set_share`].
pub fn swap_draws(d: &mut Vec<Draw>, a: usize, b: usize) -> Result<(), JoinsSets> {
    let mut next = d.clone();
    if a < next.len() && b < next.len() {
        next.swap(a, b);
    }
    commit(d, next)
}

/// Which set each entry of `d` is drawn in, counted from 0 (`None`: made always), and each set's
/// share of the draw in all, in percent.
#[must_use]
pub fn set_shares(d: &[Draw]) -> (Vec<Option<usize>>, Vec<f64>) {
    let shares = percents(d);
    let mut totals: Vec<f64> = Vec::new();
    let of: Vec<Option<usize>> = d
        .iter()
        .zip(&shares)
        .map(|(x, p)| match x {
            Draw::Chance { set, .. } => {
                if totals.len() <= *set {
                    totals.resize(set + 1, 0.0);
                }
                totals[*set] += p.unwrap_or(0.0);
                Some(*set)
            }
            Draw::Always => None,
        })
        .collect();
    (of, totals)
}

/// A new entry put into `d` before entry `at`: made always, or at an even share in the set it comes
/// to stand in.
///
/// # Errors
/// As [`set_share`].
pub fn put_draw(d: &mut Vec<Draw>, at: usize, always: bool) -> Result<(), JoinsSets> {
    let at = at.min(d.len());
    let mut next = d.clone();
    next.insert(at, Draw::Always);
    if !always {
        let others = next.iter().filter(|x| matches!(x, Draw::Chance { .. }));
        #[allow(clippy::cast_precision_loss)] // a generator's few entries
        let even = 100.0 / (others.count() as f64 + 1.0);
        set_share(&mut next, at, even)?;
    }
    commit(d, next)
}
