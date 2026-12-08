//! The text of an attachment given as base64.

use cascade_convert::rules::{names_text, text_from_base64};

#[test]
fn a_media_type_names_text_unless_its_charset_is_not_utf_8() {
    for (media_type, text) in [
        ("text/plain", true),
        (" TEXT/html ; charset=\"UTF-8\"", true),
        ("text/plain; charset=iso-8859-1", false),
        ("text/plain; charset=\"utf-8", false),
        ("application/pdf", false),
    ] {
        assert_eq!(names_text(media_type), text, "{media_type}");
    }
}

#[test]
fn base64_is_decoded_past_its_white_space_and_nothing_else_is() {
    assert_eq!(text_from_base64("SGVs\nbG8=").as_deref(), Some("Hello"));
    assert_eq!(text_from_base64(" \n"), None);
    assert_eq!(text_from_base64("SGVsbG8"), None);
    assert_eq!(text_from_base64("//79"), None);
}
