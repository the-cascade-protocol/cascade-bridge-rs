//! Which kind an Observation is, and what its result holds.

use cascade_convert::rules::{as_text, items, member, read_decimal};
use cascade_convert::term;
use cascade_convert::{literal, CodeSystems, Ctx, Make, Object, Out, Params, Rule, Subject};
use serde_json::Value;

/// The list of LOINC codes that are vital signs.
pub(crate) const VITAL_SIGNS: &str = "vital-signs";

const LOINC: &str = "http://loinc.org";
const SNOMED: &str = "http://snomed.info/sct";
const UCUM: &str = "http://unitsofmeasure.org";
const CATEGORIES: &str = "http://terminology.hl7.org/CodeSystem/observation-category";
const GENOMICS: &str = "http://hl7.org/fhir/uv/genomics-reporting/CodeSystem/tbd-codes-cs";

const KIND: &str = "https://ns.cascadeprotocol.org/cascade#resultValueKind";
const QUANTITY_KIND: &str = "https://ns.cascadeprotocol.org/cascade#QuantityResultValue";
const RATIO_KIND: &str = "https://ns.cascadeprotocol.org/cascade#RatioResultValue";
const RANGE_KIND: &str = "https://ns.cascadeprotocol.org/cascade#RangeResultValue";
const CODED_KIND: &str = "https://ns.cascadeprotocol.org/cascade#CodedResultValue";
const TEXT_KIND: &str = "https://ns.cascadeprotocol.org/cascade#TextResultValue";
const VALUE_TEXT: &str = "https://ns.cascadeprotocol.org/cascade#resultValueText";
const UNIT_TEXT_OF_RESULT: &str = "https://ns.cascadeprotocol.org/cascade#resultUnitText";
const VALUE_CODE: &str = "https://ns.cascadeprotocol.org/cascade#resultValueCode";
const RESULT_QUANTITY: &str = "https://ns.cascadeprotocol.org/cascade#resultQuantity";
const NUMERATOR: &str = "https://ns.cascadeprotocol.org/cascade#resultRatioNumerator";
const DENOMINATOR: &str = "https://ns.cascadeprotocol.org/cascade#resultRatioDenominator";
const RANGE_LOW: &str = "https://ns.cascadeprotocol.org/cascade#resultValueRangeLow";
const RANGE_HIGH: &str = "https://ns.cascadeprotocol.org/cascade#resultValueRangeHigh";
const DECIMAL_VALUE: &str = "https://ns.cascadeprotocol.org/cascade#decimalValue";
const WRITTEN_VALUE: &str = "https://ns.cascadeprotocol.org/cascade#writtenValue";
const COMPARATOR: &str = "https://ns.cascadeprotocol.org/cascade#quantityComparator";
const UCUM_UNIT: &str = "https://ns.cascadeprotocol.org/cascade#ucumUnit";
const UNIT_TEXT: &str = "https://ns.cascadeprotocol.org/cascade#unitText";
const XSD_DECIMAL: &str = "http://www.w3.org/2001/XMLSchema#decimal";
const NUMBER_REFUSED: &str =
    "https://ns.cascadeprotocol.org/adapter/fhir-r4/v1-draft#labResultNumberRefused";
const BOUND_WITH_COMPARATOR: &str =
    "https://ns.cascadeprotocol.org/adapter/fhir-r4/v1-draft#labResultBoundWithComparator";
const UNIT_OUTSIDE_UCUM: &str =
    "https://ns.cascadeprotocol.org/adapter/fhir-r4/v1-draft#labResultUnitCodeOutsideUcum";
const VALUE_CODE_REFUSED: &str =
    "https://ns.cascadeprotocol.org/adapter/fhir-r4/v1-draft#labResultValueCode";
/// The comparators of a FHIR R4 Quantity.
const COMPARATORS: [&str; 4] = ["<", "<=", ">=", ">"];

pub(crate) fn named(name: &str) -> Option<Make> {
    Some(match name {
        "lab-value" => LabValue::make,
        "why-not-a-lab-result" => WhyNotALabResult::make,
        _ => return None,
    })
}

fn in_system(coding: &Value, system: &str) -> bool {
    member(coding, "system").and_then(Value::as_str) == Some(system)
}

fn is(coding: &Value, system: &str, code: &str) -> bool {
    in_system(coding, system) && member(coding, "code").and_then(Value::as_str) == Some(code)
}

fn codings<'v>(resource: &'v Value, concept: &str) -> &'v [Value] {
    items(member(resource, concept).and_then(|concept| member(concept, "coding")))
}

fn is_laboratory(resource: &Value) -> bool {
    items(member(resource, "category"))
        .iter()
        .flat_map(|category| items(member(category, "coding")))
        .any(|coding| is(coding, CATEGORIES, "laboratory"))
}

fn is_vital_sign(coding: &Value, codes: &CodeSystems) -> bool {
    in_system(coding, LOINC)
        && member(coding, "code")
            .and_then(Value::as_str)
            .is_some_and(|code| codes.is_listed(VITAL_SIGNS, code))
}

/// The kind of an Observation, as its table's `when` names it; none for a Variant or a Diagnostic
/// Implication of the Genomics Reporting IG, which this converter does not read yet.
///
/// A category of laboratory makes a lab result; another category makes none. With no category, a
/// LOINC code makes one unless a LOINC code it carries is a vital sign's. An Observation with
/// members is a panel, and no panel is a lab result.
pub(crate) fn kind(resource: &Value, codes: &CodeSystems) -> Option<&'static str> {
    let code = codings(resource, "code");
    if code.iter().any(|coding| {
        is(coding, LOINC, "69548-6") || is(coding, GENOMICS, "diagnostic-implication")
    }) {
        return None;
    }
    let lab = if member(resource, "category").is_some() {
        is_laboratory(resource)
    } else {
        code.iter().any(|coding| in_system(coding, LOINC))
            && !code.iter().any(|coding| is_vital_sign(coding, codes))
    };
    Some(if lab && member(resource, "hasMember").is_none() {
        "lab-result"
    } else {
        "not-a-lab-result"
    })
}

/// **why-not-a-lab-result.** An Observation that is no lab result is reported, at the resource,
/// once for each thing that decided it: the code of each category coding, and the text of a
/// category with no coding, where it has categories and none is laboratory; with no category,
/// each vital sign's LOINC code; with no category and no LOINC code, its type; and each member
/// of a panel that would otherwise be a lab result.
struct WhyNotALabResult {
    gap: String,
}

impl WhyNotALabResult {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(WhyNotALabResult { gap: row.gap()? }))
    }
}

impl Rule for WhyNotALabResult {
    fn apply<'t>(&'t self, resource: &Value, pointer: &str, ctx: &Ctx, out: &mut Out<'_, 't>) {
        let categories = member(resource, "category");
        let laboratory = is_laboratory(resource);
        let code = codings(resource, "code");
        let loinc = code.iter().any(|coding| in_system(coding, LOINC));
        let mut decided: Vec<&Value> = Vec::new();
        if categories.is_some() && !laboratory {
            for category in items(categories) {
                match member(category, "coding") {
                    Some(codings) => decided.extend(
                        items(Some(codings))
                            .iter()
                            .filter_map(|coding| member(coding, "code")),
                    ),
                    None => decided.extend(member(category, "text")),
                }
            }
        }
        if categories.is_none() {
            let vital_signs = code
                .iter()
                .filter(|coding| is_vital_sign(coding, ctx.codes));
            decided.extend(vital_signs.filter_map(|coding| member(coding, "code")));
            if !loinc {
                decided.extend(member(resource, "resourceType"));
            }
        }
        if laboratory || (categories.is_none() && loinc) {
            let members = items(member(resource, "hasMember")).iter();
            decided.extend(members.filter_map(|part| member(part, "reference")));
        }
        for held in decided.into_iter().filter_map(literal) {
            out.refuse(&self.gap, pointer, Some(held));
        }
    }
}

/// One number a result states.
struct Number<'v> {
    /// The Quantity that holds it, or a valueInteger itself.
    quantity: &'v Value,
    written: Option<String>,
    /// A bound of a range, which carries no comparator.
    bound: bool,
    /// What its node is named, and the predicate that links the version to it.
    role: &'static str,
    link: &'static str,
    /// Where the Quantity stands; none for a valueInteger, which the rule reports itself.
    place: Option<&'static str>,
}

impl Number<'_> {
    fn comparator(&self) -> Option<String> {
        member(self.quantity, "comparator").and_then(as_text)
    }

    /// A number that is no decimal, or carries a comparator it may not.
    fn is_refused(&self) -> bool {
        self.written.as_ref().is_some_and(|written| {
            read_decimal(written).is_none()
                || self.comparator().is_some_and(|comparator| {
                    self.bound || !COMPARATORS.contains(&comparator.as_str())
                })
        })
    }
}

/// Where a result may state a number.
struct Place {
    holder: &'static str,
    part: Option<&'static str>,
    bound: bool,
    role: &'static str,
    link: &'static str,
    at: &'static str,
}

const fn place(
    holder: &'static str,
    part: Option<&'static str>,
    bound: bool,
    role: &'static str,
    link: &'static str,
    at: &'static str,
) -> Place {
    Place {
        holder,
        part,
        bound,
        role,
        link,
        at,
    }
}

const QUANTITIES: [Place; 5] = [
    place(
        "valueQuantity",
        None,
        false,
        "value",
        RESULT_QUANTITY,
        "/valueQuantity",
    ),
    place(
        "valueRatio",
        Some("numerator"),
        false,
        "numerator",
        NUMERATOR,
        "/valueRatio/numerator",
    ),
    place(
        "valueRatio",
        Some("denominator"),
        false,
        "denominator",
        DENOMINATOR,
        "/valueRatio/denominator",
    ),
    place(
        "valueRange",
        Some("low"),
        true,
        "range-low",
        RANGE_LOW,
        "/valueRange/low",
    ),
    place(
        "valueRange",
        Some("high"),
        true,
        "range-high",
        RANGE_HIGH,
        "/valueRange/high",
    ),
];

fn numbers(resource: &Value) -> Vec<Number<'_>> {
    let mut numbers = Vec::new();
    for at in QUANTITIES {
        let quantity = member(resource, at.holder)
            .and_then(|holder| at.part.map_or(Some(holder), |part| member(holder, part)));
        if let Some(quantity) = quantity {
            numbers.push(Number {
                quantity,
                written: member(quantity, "value").and_then(as_text),
                bound: at.bound,
                role: at.role,
                link: at.link,
                place: Some(at.at),
            });
        }
    }
    if let Some(integer) = member(resource, "valueInteger") {
        numbers.push(Number {
            quantity: integer,
            written: as_text(integer),
            bound: false,
            role: "value",
            link: RESULT_QUANTITY,
            place: None,
        });
    }
    numbers
}

/// A refused value's numbers as the source wrote them.
fn as_written(resource: &Value) -> Option<String> {
    let value = |of: Option<&Value>| {
        of.and_then(|quantity| member(quantity, "value"))
            .and_then(as_text)
    };
    if let Some(quantity) = member(resource, "valueQuantity") {
        let comparator = member(quantity, "comparator")
            .and_then(as_text)
            .unwrap_or_default();
        return Some(format!("{comparator}{}", value(Some(quantity))?));
    }
    if let Some(integer) = member(resource, "valueInteger") {
        return as_text(integer);
    }
    if let Some(ratio) = member(resource, "valueRatio") {
        let part = |name: &str| value(member(ratio, name)).unwrap_or_default();
        return Some(format!("{}:{}", part("numerator"), part("denominator")));
    }
    let range = member(resource, "valueRange")?;
    let (low, high) = (member(range, "low"), member(range, "high"));
    let bounds = match (value(low), value(high)) {
        (Some(low), Some(high)) => format!("{low}-{high}"),
        (Some(low), None) => format!(">={low}"),
        (None, Some(high)) => format!("<={high}"),
        (None, None) => return None,
    };
    let unit = |of: Option<&Value>| {
        value(of)
            .and(of)
            .and_then(|quantity| member(quantity, "unit"))
            .and_then(as_text)
    };
    Some(match unit(low).or_else(|| unit(high)) {
        Some(unit) => format!("{bounds} {unit}"),
        None => bounds,
    })
}

/// **lab-value.** A result's value is of one of five kinds: a valueQuantity or a valueInteger is
/// a quantity, a valueRatio a ratio, a valueRange a range, each number a node of the version
/// named by its role; a valueCodeableConcept is coded, its SNOMED CT and LOINC codes as IRIs and
/// its text or first display as the value's text, a code in any other system refused; a
/// valueString is text.
///
/// A number is written twice: as the source wrote it, and as a canonical decimal. Its unit is a
/// UCUM unit only where its system is UCUM's; a unit code of another system is refused. A value
/// holding a number that is no decimal, a comparator that is none of FHIR's four, or a comparator
/// on a bound of a range, is text instead: its numbers as the source wrote them and a quantity's
/// unit as its text, no node written for any of its numbers, and what was wrong refused where it
/// stands.
struct LabValue;

impl LabValue {
    fn make(_: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(LabValue))
    }
}

impl Rule for LabValue {
    fn apply<'t>(&'t self, resource: &Value, pointer: &str, ctx: &Ctx, out: &mut Out<'_, 't>) {
        let numbers = numbers(resource);
        let refused = numbers.iter().any(Number::is_refused);
        let quantity = member(resource, "valueQuantity");
        let integer = member(resource, "valueInteger");
        let coded = member(resource, "valueCodeableConcept");
        let string = member(resource, "valueString");

        let kind = if refused {
            Some(TEXT_KIND)
        } else if quantity.is_some() || integer.is_some() {
            Some(QUANTITY_KIND)
        } else if member(resource, "valueRatio").is_some() {
            Some(RATIO_KIND)
        } else if member(resource, "valueRange").is_some() {
            Some(RANGE_KIND)
        } else if coded.is_some() {
            Some(CODED_KIND)
        } else {
            string.map(|_| TEXT_KIND)
        };
        if let Some(kind) = kind {
            out.write(KIND, term::iri(kind));
        }
        let text = if refused {
            as_written(resource).map(term::text)
        } else {
            string.and_then(literal).or_else(|| {
                let coded = coded?;
                member(coded, "text").and_then(literal).or_else(|| {
                    items(member(coded, "coding"))
                        .iter()
                        .find_map(|coding| member(coding, "display").and_then(literal))
                })
            })
        };
        if let Some(text) = text {
            out.write(VALUE_TEXT, text);
        }
        if let Some(quantity) = quantity.filter(|_| refused) {
            let unit = member(quantity, "unit").or_else(|| member(quantity, "code"));
            if let Some(unit) = unit.and_then(literal) {
                out.write(UNIT_TEXT_OF_RESULT, unit);
            }
        }
        if let Some(integer) = integer.filter(|_| refused) {
            out.refuse(
                NUMBER_REFUSED,
                &format!("{pointer}/valueInteger"),
                literal(integer),
            );
        }

        for (place, coding) in codings(resource, "valueCodeableConcept").iter().enumerate() {
            let Some(code) = member(coding, "code").and_then(as_text) else {
                continue;
            };
            let system = member(coding, "system")
                .and_then(Value::as_str)
                .filter(|system| [SNOMED, LOINC].contains(system));
            match system.and_then(|system| ctx.codes.code_iri(system, &code)) {
                Some(code) => out.write(VALUE_CODE, term::iri(code)),
                None => out.refuse(
                    VALUE_CODE_REFUSED,
                    &format!("{pointer}/valueCodeableConcept/coding/{place}/code"),
                    Some(term::text(code)),
                ),
            }
        }

        for number in &numbers {
            let decimal = number.written.as_deref().and_then(read_decimal);
            let comparator = number.comparator();
            let unit_code = member(number.quantity, "code");
            let ucum = unit_code.filter(|_| in_system(number.quantity, UCUM));
            if let (false, Some(decimal)) = (refused, &decimal) {
                let node = || Subject::Node(number.role.to_owned());
                out.write_on(
                    Subject::Version,
                    number.link,
                    Object::Node(number.role.to_owned()),
                );
                out.write_on(
                    node(),
                    DECIMAL_VALUE,
                    term::typed(decimal.as_str(), XSD_DECIMAL),
                );
                if let Some(written) = &number.written {
                    out.write_on(node(), WRITTEN_VALUE, term::text(written.as_str()));
                }
                if let Some(comparator) = &comparator {
                    out.write_on(node(), COMPARATOR, term::text(comparator.as_str()));
                }
                if let Some(unit) = ucum.and_then(literal) {
                    out.write_on(node(), UCUM_UNIT, unit);
                }
                if let Some(unit) = member(number.quantity, "unit").and_then(literal) {
                    out.write_on(node(), UNIT_TEXT, unit);
                }
            }
            let Some(place) = number.place else {
                continue;
            };
            if let (Some(written), None) = (&number.written, &decimal) {
                let held = Some(term::text(written.as_str()));
                out.refuse(NUMBER_REFUSED, &format!("{pointer}{place}/value"), held);
            }
            if let (Some(code), None) = (unit_code, ucum) {
                out.refuse(
                    UNIT_OUTSIDE_UCUM,
                    &format!("{pointer}{place}/code"),
                    literal(code),
                );
            }
            if let Some(comparator) = &comparator {
                let gap = if number.bound {
                    Some(BOUND_WITH_COMPARATOR)
                } else {
                    (!COMPARATORS.contains(&comparator.as_str())).then_some(NUMBER_REFUSED)
                };
                if let Some(gap) = gap {
                    let held = Some(term::text(comparator.as_str()));
                    out.refuse(gap, &format!("{pointer}{place}/comparator"), held);
                }
            }
        }
    }
}
