//! Numbers as they are typed and shown.

use lyceum_widgets::value::{Real, Whole};

#[test]
fn a_whole_number_is_read_as_people_type_it() {
    let any = Whole::new().unit("lb");
    for (typed, value) in [
        ("1250", 1250),
        (" 1,250 lb ", 1250),
        ("1 250", 1250),
        ("1250LB", 1250),
        ("-3", -3),
        ("+3", 3),
        ("0x10", 16),
        ("12.0", 12),
    ] {
        assert_eq!(any.read(typed), Ok(value), "{typed}");
    }
    for typed in [
        "",
        "lb",
        "1.5",
        "a lot",
        "12,50",
        "1,2500",
        "99999999999999999999",
    ] {
        assert!(any.read(typed).is_err(), "{typed}");
    }
}

#[test]
fn a_number_in_hex_comes_back_as_it_is_shown() {
    let hex = Whole::new().hex();
    assert_eq!(hex.show(0x0600_104E), "0x0600104E");
    assert_eq!(hex.read("0x0600104E"), Ok(0x0600_104E));
    assert_eq!(
        hex.read("600104e"),
        Ok(0x0600_104E),
        "the zeros and the 0x can be left out"
    );
    assert_eq!(hex.read("axe"), Err("enter a hex number".to_owned()));
    for value in [-1, i64::MIN, i64::MAX] {
        assert_eq!(hex.read(&hex.show(value)), Ok(value));
    }
    assert!(hex.read("-8000000000000000").is_err());
}

#[test]
fn a_number_out_of_its_limits_is_told_them() {
    let told = |w: Whole<'_>, typed| w.read(typed).unwrap_err();
    assert_eq!(
        told(Whole::new().within(0..=500), "900"),
        "must be from 0 to 500"
    );
    assert_eq!(
        told(Whole::new().within(0..=i64::MAX), "-1"),
        "must be at least 0"
    );
    assert_eq!(
        told(Whole::new().within(i64::MIN..=9), "10"),
        "can't be more than 9"
    );
    assert!(Real::new().within(0.0..=1.0).read("1.01").is_err());
}

#[test]
fn a_number_that_neednt_be_whole_takes_a_point_or_a_comma() {
    let any = Real::new().unit("s");
    for (typed, value) in [
        ("0.5", 0.5),
        ("0,5", 0.5),
        ("1,250.5 s", 1250.5),
        ("1,250,000", 1_250_000.0),
        ("0,125", 0.125),
        ("1250,125", 1250.125),
        (".25", 0.25),
        ("-2", -2.0),
    ] {
        assert_eq!(any.read(typed), Ok(value), "{typed}");
    }
    for typed in ["", "s", "inf", "NaN", "1.2.3", "1e999"] {
        assert!(any.read(typed).is_err(), "{typed}");
    }
    // Nobody can tell which of the two it is.
    assert_eq!(
        any.read("1,250"),
        Err("is that 1250 or 1.250? Enter it without the comma.".to_owned())
    );
    assert_eq!(any.show(0.1), "0.1");
    assert_eq!(any.read(&any.show(1.0 / 3.0)), Ok(1.0 / 3.0));
}
