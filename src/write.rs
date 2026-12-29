//! What a version says in the same shape whatever the source: a time that was padded, why a
//! value is absent, a quantity, the bounds of a range. An adapter's rule reads its source's
//! form of each and writes it with these.

use crate::rule::{Object, Out, Subject};
use crate::term::{self, Term};

const ABSENT_REASON_CODE: &str = "https://ns.cascadeprotocol.org/cascade#absentReasonCode";
const ABSENT_VALUE_PROPERTY: &str = "https://ns.cascadeprotocol.org/cascade#absentValueProperty";
const DECIMAL_VALUE: &str = "https://ns.cascadeprotocol.org/cascade#decimalValue";
const PADDED_DATE_TIME: &str = "https://ns.cascadeprotocol.org/cascade#paddedDateTime";
const PADDED_DATE_TIME_PROPERTY: &str =
    "https://ns.cascadeprotocol.org/cascade#paddedDateTimeProperty";
const QUANTITY_COMPARATOR: &str = "https://ns.cascadeprotocol.org/cascade#quantityComparator";
const TIME_AS_WRITTEN: &str = "https://ns.cascadeprotocol.org/cascade#timeAsWritten";
const UCUM_UNIT: &str = "https://ns.cascadeprotocol.org/cascade#ucumUnit";
const UNIT_TEXT: &str = "https://ns.cascadeprotocol.org/cascade#unitText";
const VALUE_ABSENT_FOR_REASON: &str = "https://ns.cascadeprotocol.org/cascade#valueAbsentForReason";
const WRITTEN_VALUE: &str = "https://ns.cascadeprotocol.org/cascade#writtenValue";
const XSD_DECIMAL: &str = "http://www.w3.org/2001/XMLSchema#decimal";

/// What stands after the last `#` or `/` of an IRI.
pub fn local(iri: &str) -> &str {
    iri.rsplit(['#', '/']).next().unwrap_or(iri)
}

/// A time that was padded to the second, kept as it was written: a node of the version that
/// names the property and holds the source's text.
pub fn padded_time<'t>(predicate: &'t str, as_written: &str, out: &mut Out<'_, 't>) {
    let node = format!("padded-{}", local(predicate));
    out.write_on(
        Subject::Version,
        PADDED_DATE_TIME,
        Object::Node(node.clone()),
    );
    out.write_on(
        Subject::Node(node.clone()),
        PADDED_DATE_TIME_PROPERTY,
        term::iri(predicate),
    );
    out.write_on(Subject::Node(node), TIME_AS_WRITTEN, term::text(as_written));
}

/// A time of the document that was padded to the second, kept as it was written: a node of the
/// document that names the property and holds the source's text.
pub fn document_padded_time<'t>(predicate: &'t str, as_written: &str, out: &mut Out<'_, 't>) {
    let node = format!("padded-{}", local(predicate));
    out.write_on(
        Subject::Document,
        PADDED_DATE_TIME,
        Object::DocumentNode(node.clone()),
    );
    out.write_on(
        Subject::DocumentNode(node.clone()),
        PADDED_DATE_TIME_PROPERTY,
        term::iri(predicate),
    );
    out.write_on(
        Subject::DocumentNode(node),
        TIME_AS_WRITTEN,
        term::text(as_written),
    );
}

/// Why a property has no value: a node of the version that names the property and holds the
/// reason's code.
pub fn absent_reason<'t>(predicate: &'t str, reason: &str, out: &mut Out<'_, 't>) {
    let node = format!("absent-{}", local(predicate));
    out.write_on(
        Subject::Version,
        VALUE_ABSENT_FOR_REASON,
        Object::Node(node.clone()),
    );
    out.write_on(
        Subject::Node(node.clone()),
        ABSENT_VALUE_PROPERTY,
        term::iri(predicate),
    );
    out.write_on(Subject::Node(node), ABSENT_REASON_CODE, term::iri(reason));
}

/// A number with its unit, as a source wrote it.
pub struct Quantity<'a> {
    /// The number as the source wrote it.
    pub written: &'a str,
    /// The number as a canonical decimal.
    pub canonical: &'a str,
    /// `<`, `<=`, `>=` or `>`, where the source gives one.
    pub comparator: Option<&'a str>,
    /// The unit's UCUM code.
    pub ucum: Option<Term>,
    /// The unit as the source words it.
    pub unit: Option<Term>,
}

/// Writes a quantity on a node of the version.
pub fn quantity(node: &str, quantity: Quantity, out: &mut Out) {
    let on = || Subject::Node(node.to_owned());
    out.write_on(
        on(),
        DECIMAL_VALUE,
        term::typed(quantity.canonical, XSD_DECIMAL),
    );
    out.write_on(on(), WRITTEN_VALUE, term::text(quantity.written));
    if let Some(comparator) = quantity.comparator {
        out.write_on(on(), QUANTITY_COMPARATOR, term::text(comparator));
    }
    if let Some(code) = quantity.ucum {
        out.write_on(on(), UCUM_UNIT, code);
    }
    if let Some(unit) = quantity.unit {
        out.write_on(on(), UNIT_TEXT, unit);
    }
}

/// One end of a range: the number as the source wrote it, and whether the end is outside the
/// range.
pub type Bound<'a> = (&'a str, bool);

/// The bounds of a range as the source wrote them: `low-high`, else the one there is after
/// `>=` or `<=`, `>` or `<` where it is outside the range; then a space and the unit where
/// there is one.
pub fn bounds_text(low: Option<Bound>, high: Option<Bound>, unit: Option<&str>) -> Option<String> {
    let bounds = match (low, high) {
        (Some((low, _)), Some((high, _))) => format!("{low}-{high}"),
        (Some((low, outside)), None) => format!("{}{low}", if outside { ">" } else { ">=" }),
        (None, Some((high, outside))) => format!("{}{high}", if outside { "<" } else { "<=" }),
        (None, None) => return None,
    };
    Some(match unit {
        Some(unit) => format!("{bounds} {unit}"),
        None => bounds,
    })
}
