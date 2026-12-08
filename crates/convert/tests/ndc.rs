//! An NDC is carried as 11 digits. A 10-digit label code is written in three segments, and
//! which segment is a digit short says where the zero goes.

use cascade_convert::rules::ndc_digits;

#[test]
fn eleven_digits_are_the_code() {
    assert_eq!(ndc_digits("00093101101").as_deref(), Some("00093101101"));
}

#[test]
fn a_label_code_gains_a_zero_in_the_segment_that_is_a_digit_short() {
    assert_eq!(ndc_digits("0093-1011-01").as_deref(), Some("00093101101"));
    assert_eq!(ndc_digits("12345-678-90").as_deref(), Some("12345067890"));
    assert_eq!(ndc_digits("12345-6789-0").as_deref(), Some("12345678900"));
}

#[test]
fn eleven_digits_in_three_segments_are_the_code_without_its_hyphens() {
    assert_eq!(ndc_digits("12345-6789-01").as_deref(), Some("12345678901"));
}

#[test]
fn ten_digits_with_no_hyphens_and_anything_else_are_no_code() {
    assert_eq!(ndc_digits("0093101101"), None);
    assert_eq!(ndc_digits("0093-1011"), None);
    assert_eq!(ndc_digits("0093-10A1-01"), None);
}
