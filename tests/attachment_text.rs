//! The text of an attachment given as base64.

use cascade_convert::rules::text_from_base64;

#[test]
fn base64_is_decoded_past_its_white_space_and_nothing_else_is() {
    assert_eq!(text_from_base64("SGVs\nbG8=").as_deref(), Some("Hello"));
    assert_eq!(text_from_base64(" \n"), None);
    assert_eq!(text_from_base64("SGVsbG8"), None);
    assert_eq!(text_from_base64("//79"), None);
}
