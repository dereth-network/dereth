//! How a thing stands to a month, by the months it stands in.

use lyceum_stage::{Edge, When};

#[test]
fn a_thing_is_later_then_new_then_there_then_gone_then_past() {
    let whens = |before, after| {
        let of = |month| When::of(month, (2, 4), before, after);
        (0..=6).map(of).collect::<Vec<_>>()
    };
    use When::{Before, Changed, Gone, Later, New, Past, Replaced};
    assert_eq!(
        whens(Edge::Nothing, Edge::Nothing),
        [Later, Later, New, Before, Before, Gone, Past]
    );
    assert_eq!(
        whens(Edge::Otherwise, Edge::Otherwise),
        [Later, Later, Changed, Before, Before, Replaced, Past]
    );
    // Where only what it is one of looks otherwise, nothing happens to it.
    assert_eq!(
        whens(Edge::Same, Edge::Same),
        [Later, Later, Before, Before, Before, Past, Past]
    );
}

#[test]
fn a_thing_that_stands_for_good_is_never_past() {
    let of = |month| When::of(month, (0, u16::MAX), Edge::Nothing, Edge::Nothing);
    for month in [1, 100, u16::MAX] {
        assert_eq!(of(month), When::Before);
    }
    assert_eq!(of(0), When::New);
}

#[test]
fn what_does_not_stand_in_the_month_is_a_ghost() {
    let ghosts: Vec<When> = When::ALL.into_iter().filter(|w| w.is_ghost()).collect();
    assert_eq!(
        ghosts,
        [When::Gone, When::Replaced, When::Later, When::Past]
    );
}
