//! The rules FHIR alone needs.

use crate::FROM_DOCUMENT;
use cascade_convert::rules::{items, member};
use cascade_convert::term::{self, Term};
use cascade_convert::{literal, record_name, Ctx, Make, Out, Params, Rule};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

const CATEGORY_REPEATED: &str =
    "https://ns.cascadeprotocol.org/adapter/fhir-r4/v1-draft#conditionOrAllergyCategoryRepeated";
const NOT_TO_A_PATIENT: &str =
    "https://ns.cascadeprotocol.org/adapter/fhir-r4/v1-draft#referenceNotToAPatient";
const NOT_HELD: &str = "https://ns.cascadeprotocol.org/adapter/fhir-r4/v1-draft#referenceNotHeld";
const RELATIVE_UNDEFINED: &str =
    "https://ns.cascadeprotocol.org/adapter/fhir-r4/v1-draft#referenceRelativeUndefined";
const WITHOUT_SERVER: &str =
    "https://ns.cascadeprotocol.org/adapter/fhir-r4/v1-draft#referenceWithoutServer";

pub(crate) fn named(name: &str) -> Option<Make> {
    Some(match name {
        "first-category-in-system" => FirstCategoryInSystem::make,
        "patient-reference" => PatientReference::make,
        other => return crate::observation::named(other),
    })
}

/// **first-category-in-system.** The codings of the row's system in the first category that has
/// one are carried. Every other category is refused, holding the code of its first coding, else
/// its text: as repeated where some category was carried, and under the row's gap where none was.
struct FirstCategoryInSystem {
    predicate: String,
    system: String,
    /// The gap of a category where none is of the system.
    outside: String,
}

impl FirstCategoryInSystem {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(FirstCategoryInSystem {
            predicate: row.predicate()?,
            system: row.text("system")?,
            outside: row.gap()?,
        }))
    }

    fn codes(&self, category: &Value) -> Vec<Term> {
        items(member(category, "coding"))
            .iter()
            .filter(|coding| {
                member(coding, "system").and_then(Value::as_str) == Some(self.system.as_str())
            })
            .filter_map(|coding| member(coding, "code").and_then(literal))
            .collect()
    }
}

impl Rule for FirstCategoryInSystem {
    fn apply<'t>(&'t self, categories: &Value, pointer: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        let categories = items(Some(categories));
        let carried = categories
            .iter()
            .position(|category| !self.codes(category).is_empty());
        for (place, category) in categories.iter().enumerate() {
            if Some(place) == carried {
                for code in self.codes(category) {
                    out.write(&self.predicate, code);
                }
                continue;
            }
            let gap = if carried.is_some() {
                CATEGORY_REPEATED
            } else {
                &self.outside
            };
            let holding = items(member(category, "coding"))
                .first()
                .and_then(|coding| member(coding, "code"))
                .and_then(literal)
                .or_else(|| member(category, "text").and_then(literal));
            out.refuse(gap, &format!("{pointer}/{place}"), holding);
        }
    }
}

static HISTORY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/_history/[A-Za-z0-9.-]{1,64}$").expect("a regular expression"));
static RELATIVE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Patient/[A-Za-z0-9.-]{1,64}$").expect("a regular expression"));
static ABSOLUTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z][A-Za-z0-9+.-]*://[^/]+(/.*)?/Patient/[A-Za-z0-9.-]{1,64}$")
        .expect("a regular expression")
});
static TO_A_SERVER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Z][A-Za-z]+/[A-Za-z0-9.-]{1,64}(/_history/[A-Za-z0-9.-]{1,64})?$")
        .expect("a regular expression")
});

/// **patient-reference.** The patient a version is about, named as that Patient's record is
/// named: the one Patient this document holds under the reference's `urn:uuid:`. A reference that
/// names no Patient, names one this document does not hold, or is relative to a server where FHIR
/// gives that no meaning, is refused at the reference, holding it.
///
/// Not built yet: a server's base URL, so a reference relative to a server names nothing and is
/// reported as one without a server, and one by absolute URL is counted as not built.
struct PatientReference {
    predicate: String,
}

impl PatientReference {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(PatientReference {
            predicate: row.predicate()?,
        }))
    }
}

impl Rule for PatientReference {
    fn apply<'t>(&'t self, value: &Value, pointer: &str, ctx: &Ctx, out: &mut Out<'_, 't>) {
        let Some(reference) = value.as_str() else {
            return;
        };
        let holding = || Some(term::text(reference));
        if reference.starts_with("urn:uuid:") {
            let mut patients = ctx
                .index
                .at_url(reference)
                .filter(|held| held.resource_type == "Patient");
            match (patients.next(), patients.next()) {
                (Some(patient), None) => {
                    let name = record_name(FROM_DOCUMENT, &[ctx.document, &patient.selector]);
                    out.write(&self.predicate, term::iri(name));
                }
                _ if ctx.index.at_url(reference).next().is_some() => {
                    out.refuse(NOT_TO_A_PATIENT, pointer, holding())
                }
                _ => out.refuse(NOT_HELD, pointer, holding()),
            }
        } else {
            let unversioned = HISTORY.replace(reference, "");
            let relative = RELATIVE.is_match(&unversioned);
            let own_url = member(ctx.record.envelope, "fullUrl")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let undefined = relative
                && (own_url.starts_with("urn:uuid:")
                    || ctx
                        .index
                        .of_type_and_id("Patient", &unversioned["Patient/".len()..])
                        .any(|held| held.url.is_some_and(|url| url.starts_with("urn:uuid:"))));
            if undefined {
                out.refuse(RELATIVE_UNDEFINED, pointer, holding());
            } else if ABSOLUTE.is_match(&unversioned) {
                out.not_built("a reference to a Patient by absolute URL");
            } else if !relative {
                out.refuse(NOT_TO_A_PATIENT, pointer, holding());
            }
        }
        if TO_A_SERVER.is_match(reference) {
            out.refuse(WITHOUT_SERVER, pointer, holding());
        }
    }
}
