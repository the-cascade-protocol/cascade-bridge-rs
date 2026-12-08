//! The organizations a document names: which element gives a record's version.

use cascade_convert::organization::duplicates;
use std::collections::BTreeSet;

fn content(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn the_least_in_order_gives_the_version_whatever_its_place() {
    let elements = [(2, content(&["name A"])), (1, content(&["name A"]))];
    assert_eq!(duplicates(&elements), Some((1, vec![])));
}

#[test]
fn another_element_holds_more_where_it_holds_what_the_version_does_not_carry() {
    let elements = [
        (1, content(&["name A", "address X"])),
        (2, content(&["name A"])),
        (3, content(&["name A", "identifier 7"])),
    ];
    assert_eq!(duplicates(&elements), Some((0, vec![2])));
}

#[test]
fn no_element_gives_none() {
    assert_eq!(duplicates::<u8>(&[]), None);
}
