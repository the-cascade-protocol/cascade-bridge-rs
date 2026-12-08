//! A FHIR decimal as a canonical `xsd:decimal`: no exponent, no leading or trailing zero, no sign
//! on zero. A value that is no decimal, or one whose exponent would add more than 20 zeros
//! either side of the point, gives none.

use cascade_convert::rules::read_decimal;

fn read(written: &str) -> Option<String> {
    read_decimal(written)
}

#[test]
fn a_trailing_zero_is_dropped() {
    assert_eq!(read("5.50").as_deref(), Some("5.5"));
    assert_eq!(read("5.0").as_deref(), Some("5"));
}

#[test]
fn a_leading_zero_is_dropped_but_one_before_the_point_is_kept() {
    assert_eq!(read("007").as_deref(), Some("7"));
    assert_eq!(read(".5").as_deref(), Some("0.5"));
}

#[test]
fn an_exponent_is_worked_out() {
    assert_eq!(read("1.5e3").as_deref(), Some("1500"));
    assert_eq!(read("1.5E-3").as_deref(), Some("0.0015"));
}

#[test]
fn zero_has_no_sign_and_another_number_keeps_its_minus() {
    assert_eq!(read("-0.0").as_deref(), Some("0"));
    assert_eq!(read("-2.50").as_deref(), Some("-2.5"));
    assert_eq!(read("+3").as_deref(), Some("3"));
}

#[test]
fn what_is_no_decimal_gives_none() {
    for written in ["", "5,5", "five", "1e", "--1", "0x10", " 5"] {
        assert_eq!(read(written), None, "{written:?}");
    }
}

#[test]
fn more_than_twenty_zeros_added_either_side_gives_none() {
    assert_eq!(read("1e20").as_deref(), Some("100000000000000000000"));
    assert_eq!(read("1e21"), None);
    assert_eq!(read("1e-21").as_deref(), Some("0.000000000000000000001"));
    assert_eq!(read("1e-22"), None);
}
