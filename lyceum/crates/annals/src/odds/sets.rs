//! Sets: entries drawn against each other, of which one at most is made. A set is full at 100%, and
//! the next entry that is drawn begins another; what a set leaves makes nothing.

/// A row of a list some of whose rows are drawn in sets.
pub trait Row: Clone {
    /// Whether it is left to chance; one that isn't is made always.
    fn is_drawn(&self) -> bool;
    /// How likely it is, 0 to 1.
    fn chance(&self) -> f64;
    /// Has it be drawn, and this likely.
    fn set_chance(&mut self, chance: f64);
    /// Has it be made always.
    fn set_always(&mut self);
    /// Whether it makes nothing.
    fn is_nothing(&self) -> bool;
    /// One that makes nothing, this likely, in a list this is a row of.
    fn nothing(&self, chance: f64) -> Self;
}

/// The set each row of `list` is drawn in, as the server draws them (`None` for a row made
/// always): a set closes once its chances reach 100%, counted as the server counts them.
#[must_use]
pub fn sets<R: Row>(list: &[R]) -> Vec<Option<usize>> {
    let mut total = 0.0f32;
    let mut set = 0usize;
    let mut out = Vec::with_capacity(list.len());
    for r in list {
        if !r.is_drawn() {
            out.push(None);
            continue;
        }
        if total >= 1.0 {
            total = 0.0;
            set += 1;
        }
        #[allow(clippy::cast_possible_truncation)] // the server's own single precision
        {
            total += r.chance() as f32;
        }
        out.push(Some(set));
    }
    out
}

/// Each set's chances together, 0 to 1, in order.
#[must_use]
pub fn set_totals<R: Row>(list: &[R]) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for (r, s) in list.iter().zip(sets(list)) {
        if let Some(s) = s {
            if out.len() <= s {
                out.resize(s + 1, 0.0);
            }
            out[s] += r.chance();
        }
    }
    out
}

/// A chance that cannot be had: the most the entry can have, in percent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TooLikely {
    pub most: f64,
}

/// Which rows of `list` set `s` has, by place.
fn members<R: Row>(list: &[R], s: usize) -> Vec<bool> {
    sets(list).iter().map(|x| *x == Some(s)).collect()
}

/// Whether set `s` is the last of `list`.
fn is_last<R: Row>(list: &[R], s: usize) -> bool {
    sets(list).iter().flatten().max().copied() == Some(s)
}

/// The set of the rows `mine` marks filled to 100% with nothing: its row of nothing (the first,
/// any other taken away) made what is left, or a row of nothing added after its last when it has
/// none, unless it is the last set (`last`), whose rest makes nothing as it is. Nothing at 0% is
/// taken away. A set before another then closes where it did, counted as the server counts it.
fn fill<R: Row>(list: &mut Vec<R>, mut mine: Vec<bool>, last: bool) {
    let Some(end) = mine.iter().rposition(|m| *m) else {
        return;
    };
    let like = list[end].clone();
    let made: f64 = (0..list.len())
        .filter(|j| mine[*j] && !list[*j].is_nothing())
        .map(|j| list[j].chance())
        .sum();
    let rest = (1.0 - made).max(0.0);
    let nothings: Vec<usize> = (0..list.len())
        .filter(|j| mine[*j] && list[*j].is_nothing())
        .collect();
    for j in nothings.iter().skip(1).rev() {
        list.remove(*j);
        mine.remove(*j);
    }
    match nothings.first() {
        Some(&j) if rest > 1e-7 => list[j].set_chance(rest),
        Some(&j) => {
            list.remove(j);
            mine.remove(j);
        }
        None if rest > 1e-7 && !last => {
            let at = mine.iter().rposition(|m| *m).map_or(list.len(), |e| e + 1);
            list.insert(at, like.nothing(rest));
            mine.insert(at, true);
        }
        None => {}
    }
    if !last {
        close(list, &mine);
    }
}

/// The set of the rows `mine` marks closing at its last row as the server adds its chances up, in
/// its own single precision: its last row made the millionths more likely it may need.
fn close<R: Row>(list: &mut [R], mine: &[bool]) {
    let Some(end) = mine.iter().rposition(|m| *m) else {
        return;
    };
    for _ in 0..10_000 {
        #[allow(clippy::cast_possible_truncation)] // the server's own single precision
        let total = (0..=end)
            .filter(|j| mine[*j] && list[*j].is_drawn())
            .fold(0.0f32, |t, j| t + list[j].chance() as f32);
        if total >= 1.0 {
            break;
        }
        let c = list[end].chance() + 1e-6;
        list[end].set_chance(c);
    }
}

/// Row `i` of `list` (one drawn by chance) set to chance `percent`; what its set makes nothing at
/// takes the difference, so its sets stay as they are. A chance of 0 changes nothing: the server
/// makes a row of no chance always.
///
/// # Errors
/// More than its set has room for besides its others: the most it can have.
pub fn set_chance<R: Row>(list: &mut Vec<R>, i: usize, percent: f64) -> Result<(), TooLikely> {
    let Some(s) = sets(list).get(i).copied().flatten() else {
        return Ok(());
    };
    let mine = members(list, s);
    let last = is_last(list, s);
    let others: f64 = (0..list.len())
        .filter(|j| *j != i && mine[*j] && !list[*j].is_nothing())
        .map(|j| list[j].chance())
        .sum();
    let want = percent / 100.0;
    if others + want > 1.0 + 1e-9 {
        return Err(TooLikely {
            most: ((1.0 - others) * 100.0).max(0.0),
        });
    }
    if want <= 0.0 {
        return Ok(());
    }
    list[i].set_chance(want);
    fill(list, mine, last);
    Ok(())
}

/// Row `i` of `list` taken away: one drawn by chance leaves its chance to nothing, so its set
/// stays as it is, and a set left making only nothing goes.
pub fn remove_from<R: Row>(list: &mut Vec<R>, i: usize) {
    if i >= list.len() {
        return;
    }
    let Some(s) = sets(list)[i] else {
        list.remove(i);
        return;
    };
    let mut mine = members(list, s);
    let last = is_last(list, s);
    list.remove(i);
    mine.remove(i);
    let left: Vec<usize> = (0..list.len()).filter(|j| mine[*j]).collect();
    if left.iter().all(|j| list[*j].is_nothing()) {
        for j in left.iter().rev() {
            list.remove(*j);
        }
        return;
    }
    fill(list, mine, last);
}

/// `row` added to set `s` of `list`, after its last entry: it takes what the set makes nothing
/// at, or when it makes nothing at nothing, an even share, the set's other entries made less
/// likely to give it room.
pub fn add_to_set<R: Row>(list: &mut Vec<R>, s: usize, mut row: R) {
    let mut mine = members(list, s);
    let last = is_last(list, s);
    let made: Vec<usize> = (0..list.len())
        .filter(|j| mine[*j] && !list[*j].is_nothing())
        .collect();
    let sum: f64 = made.iter().map(|j| list[*j].chance()).sum();
    let c = if 1.0 - sum > 1e-6 {
        1.0 - sum
    } else {
        #[allow(clippy::cast_precision_loss)] // a set's few entries
        let n = made.len() as f64;
        for j in &made {
            let scaled = list[*j].chance() * n / (n + 1.0);
            list[*j].set_chance(scaled);
        }
        1.0 / (n + 1.0)
    };
    row.set_chance(c);
    let at = made.last().map_or_else(
        || mine.iter().rposition(|m| *m).map_or(list.len(), |e| e + 1),
        |j| j + 1,
    );
    list.insert(at, row);
    mine.insert(at, true);
    fill(list, mine, last);
}

/// `row` added as a set of its own after the others, made always (100%); the last set before it
/// is filled with nothing first, so it does not take the new one in.
pub fn add_set<R: Row>(list: &mut Vec<R>, mut row: R) {
    if let Some(s) = sets(list).iter().flatten().max().copied() {
        let mine = members(list, s);
        fill(list, mine, false);
    }
    row.set_chance(1.0);
    list.push(row);
}

/// Whether rows `a` and `b` of `list` may change places: both made always, or both of one set.
#[must_use]
pub fn may_swap<R: Row>(list: &[R], a: usize, b: usize) -> bool {
    let s = sets(list);
    a < list.len() && b < list.len() && s[a] == s[b]
}

/// Rows `a` and `b` of `list` changed places (both made always, or of one set), the set closing
/// where it did.
pub fn reorder<R: Row>(list: &mut [R], a: usize, b: usize) {
    if !may_swap(list, a, b) {
        return;
    }
    let s = sets(list)[a];
    list.swap(a, b);
    if let Some(s) = s {
        if !is_last(list, s) {
            let mine = members(list, s);
            close(list, &mine);
        }
    }
}

/// Row `i` of `list`, which is made always, drawn from here on at `percent`: in the set it stands
/// in, or behind which it stands while that isn't full and has room, else in one of its own.
///
/// # Errors
/// More than the set it stands in has room for: the most it can have.
pub fn draw_in<R: Row>(list: &mut Vec<R>, i: usize, percent: f64) -> Result<(), TooLikely> {
    let all = sets(list);
    let want = percent / 100.0;
    if want <= 0.0 || all.get(i).is_none_or(Option::is_some) {
        return Ok(());
    }
    let before = all[..i].iter().rev().find_map(|s| *s);
    let after = all[i..].iter().find_map(|s| *s);
    let room = |s: usize| {
        let of = list
            .iter()
            .zip(&all)
            .filter(|(r, x)| **x == Some(s) && !r.is_nothing());
        1.0 - of.map(|(r, _)| r.chance()).sum::<f64>()
    };
    let full = |s: usize| set_totals(list).get(s).is_some_and(|t| *t >= 1.0 - 1e-6);
    let open = |s: usize| after.is_none() && !full(s) && room(s) + 1e-9 >= want;
    let joins = before.filter(|s| after == Some(*s) || open(*s));
    if let Some(s) = joins {
        let room = room(s);
        if want > room + 1e-9 {
            return Err(TooLikely {
                most: (room * 100.0).max(0.0),
            });
        }
        let mut mine = members(list, s);
        mine[i] = true;
        list[i].set_chance(want);
        fill(list, mine, after.is_none());
        return Ok(());
    }
    let mut mine = vec![false; list.len()];
    mine[i] = true;
    list[i].set_chance(want);
    fill(list, mine, after.is_none());
    if let (Some(s), None) = (before, after) {
        // It was the last, and what it left was written nowhere: this one would be drawn in it.
        let mine = all.iter().map(|x| *x == Some(s)).collect();
        fill(list, mine, false);
    }
    Ok(())
}

/// Row `i` of `list` made always from here on; what its set was left to make by it makes nothing.
pub fn make_always<R: Row>(list: &mut Vec<R>, i: usize) {
    let Some(s) = sets(list).get(i).copied().flatten() else {
        return;
    };
    let (mut mine, last) = (members(list, s), is_last(list, s));
    list[i].set_always();
    mine[i] = false;
    let left: Vec<usize> = (0..list.len()).filter(|j| mine[*j]).collect();
    if left.iter().all(|j| list[*j].is_nothing()) {
        for j in left.iter().rev() {
            list.remove(*j);
        }
        return;
    }
    fill(list, mine, last);
}

/// `row` put into `list` before row `at`: as likely as it is, where it stands in a set without that
/// much room an even share of it. The other rows stay in the sets they are in.
pub fn put_in<R: Row>(list: &mut Vec<R>, at: usize, mut row: R) {
    let at = at.min(list.len());
    if !row.is_drawn() {
        list.insert(at, row);
        return;
    }
    let want = row.chance();
    row.set_always();
    list.insert(at, row);
    if draw_in(list, at, want * 100.0).is_ok() {
        return;
    }
    let all = sets(list);
    let set = all[..at].iter().rev().find_map(|s| *s);
    let others: Vec<usize> = (0..list.len())
        .filter(|j| all[*j] == set && !list[*j].is_nothing())
        .collect();
    #[allow(clippy::cast_precision_loss)] // a set's few entries
    let share = 1.0 / (others.len() as f64 + 1.0);
    let sum: f64 = others.iter().map(|j| list[*j].chance()).sum();
    let set = set.unwrap_or_default();
    let mut mine: Vec<bool> = all.iter().map(|x| *x == Some(set)).collect();
    let last = is_last(list, set);
    for j in others {
        let scaled = list[j].chance() / sum * (1.0 - share);
        list[j].set_chance(scaled);
    }
    list[at].set_chance(share);
    mine[at] = true;
    fill(list, mine, last);
}
