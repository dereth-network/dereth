//! Sets with sets in them: a row can hold others, which are drawn when it is, and a row says of itself
//! that it begins a set, or that it goes on with the one before those a row holds. A set that is full
//! ends as well. What a row holds ends where another begins a set: that one is drawn whatever was made.

/// A row, as far as what is drawn goes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Row {
    pub chance: f64,
    /// It begins a set.
    pub starts: bool,
    /// Those after it are drawn when it is.
    pub holds: bool,
    /// It goes on with the set that the one with the rows before it is in.
    pub goes_on: bool,
}

impl Row {
    /// Whether it begins a set of its own, for one that goes on is part of the set before.
    const fn begins(&self) -> bool {
        self.starts && !self.goes_on
    }
}

/// Where a row stands, and how likely it is there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stands {
    /// Its set, by its place among all of them in the order they begin.
    pub set: usize,
    /// How likely it is when its set is drawn, 0 to 1.
    pub chance: f64,
    /// The row it is drawn with.
    pub under: Option<usize>,
    /// It begins its set, and that isn't said of it: the set before is full.
    unsaid: bool,
}

/// How each of `rows` stands.
#[must_use]
pub fn stand(rows: &[Row]) -> Vec<Stands> {
    let (mut out, mut sets) = (Vec::with_capacity(rows.len()), 0);
    level(rows, None, &mut sets, &mut out);
    out
}

fn level(rows: &[Row], under: Option<usize>, sets: &mut usize, out: &mut Vec<Stands>) {
    let first = out.len();
    // Added up in single precision, as the server does.
    let (mut total, mut set) = (0.0f32, None);
    let mut held = false;
    while let Some(row) = rows.get(out.len()) {
        let ends = (row.begins() && out.len() != first) || (row.goes_on && !held);
        if under.is_some() && ends {
            return;
        }
        held &= !row.goes_on;
        let of = match set {
            Some(s) if !row.begins() && total < 1.0 => s,
            _ => {
                total = 0.0;
                *sets += 1;
                *sets - 1
            }
        };
        let unsaid = set.is_some_and(|s| s != of) && !row.begins();
        set = Some(of);
        let before = total.min(1.0);
        #[allow(clippy::cast_possible_truncation)] // the server's own single precision
        {
            total += row.chance as f32;
        }
        // To a ten-millionth, which single precision holds no closer.
        let chance = (f64::from((total.min(1.0) - before).max(0.0)) * 1e7).round() / 1e7;
        out.push(Stands {
            set: of,
            chance,
            under,
            unsaid,
        });
        if row.holds {
            level(rows, Some(out.len() - 1), sets, out);
            held = true;
        }
    }
}

/// Has every set that begins because the one before it is full say so: it begins there whatever
/// becomes of that. One that a row holds can't: a row that begins a set isn't held.
pub fn say_starts(rows: &mut [Row]) {
    let stand = stand(rows);
    let unsaid = |s: &Stands| s.unsaid && s.under.is_none();
    for (row, _) in rows.iter_mut().zip(stand).filter(|(_, s)| unsaid(s)) {
        row.starts = true;
        row.goes_on = false;
    }
}

/// Why a row can't be as likely as asked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refused {
    /// More than its set has room for besides the others: the most it can have, in percent.
    Most(f64),
    /// Its row holds another set after its own, which is one only while its own is full.
    Full,
}

/// Row `i` made as likely as `percent` in its set, the others left as they are.
///
/// # Errors
/// When it can't be: why not. Nothing is changed then.
pub fn set_chance(rows: &mut [Row], i: usize, percent: f64) -> Result<(), Refused> {
    let stand = stand(rows);
    let Some(own) = stand.get(i) else {
        return Ok(());
    };
    let others = rows.iter().zip(&stand).enumerate();
    let others = others.filter(|(j, (_, s))| *j != i && s.set == own.set);
    let room = 1.0 - others.map(|(_, (r, _))| r.chance).sum::<f64>();
    let want = percent / 100.0;
    if want > room + 1e-9 {
        return Err(Refused::Most((room * 100.0).max(0.0)));
    }
    let next = stand.iter().skip(i + 1);
    let mut next = next.filter(|s| s.under == own.under && s.set != own.set);
    if next.next().is_some_and(|s| s.unsaid) && own.under.is_some() && want < room - 1e-9 {
        return Err(Refused::Full);
    }
    say_starts(rows);
    rows[i].chance = want;
    Ok(())
}

/// What has to be said of the others when row `i`, which holds none, is taken out: where a set began
/// with it, it begins with the next, and where it ended what the row before holds, the next does.
pub fn give_start(rows: &mut [Row], i: usize) {
    say_starts(rows);
    let stand = stand(rows);
    let (row, Some(own)) = (rows[i], stand.get(i)) else {
        return;
    };
    let same = |s: &&Stands| s.under == own.under && s.set == own.set;
    if stand.get(i + 1).filter(same).is_none() {
        return;
    }
    let next = &mut rows[i + 1];
    if row.goes_on {
        next.goes_on = true;
    } else if row.starts {
        next.starts = true;
        next.goes_on = false;
    }
}
