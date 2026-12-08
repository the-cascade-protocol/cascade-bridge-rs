//! The rules every adapter shares. Each is a name, one sentence and its vectors.

use crate::path::literal;
use crate::rule::{Ctx, Object, Out, Reads, Rule, Subject};
use crate::table::{Make, Params};
use crate::term::{self, Term};
use oxsdatatypes::DateTime;
use regex::Regex;
use serde_json::Value;
use std::str::FromStr;
use std::sync::LazyLock;

const XSD: &str = "http://www.w3.org/2001/XMLSchema#";
const PADDED_DATE_TIME: &str = "https://ns.cascadeprotocol.org/cascade#paddedDateTime";
const PADDED_DATE_TIME_PROPERTY: &str =
    "https://ns.cascadeprotocol.org/cascade#paddedDateTimeProperty";
const TIME_AS_WRITTEN: &str = "https://ns.cascadeprotocol.org/cascade#timeAsWritten";
const VALUE_ABSENT_FOR_REASON: &str = "https://ns.cascadeprotocol.org/cascade#valueAbsentForReason";
const ABSENT_VALUE_PROPERTY: &str = "https://ns.cascadeprotocol.org/cascade#absentValueProperty";
const ABSENT_REASON_CODE: &str = "https://ns.cascadeprotocol.org/cascade#absentReasonCode";
const XSD_BOOLEAN: &str = "http://www.w3.org/2001/XMLSchema#boolean";
const DATA_ABSENT_REASON: &str = "http://terminology.hl7.org/CodeSystem/data-absent-reason";
const NULL_FLAVOR: &str = "http://terminology.hl7.org/CodeSystem/v3-NullFlavor";
const DATA_ABSENT_REASON_EXTENSION: &str =
    "http://hl7.org/fhir/StructureDefinition/data-absent-reason";

/// A shared rule by its name.
pub fn shared(name: &str) -> Option<Make> {
    Some(match name {
        "text" => Text::make,
        "said" => Said::make,
        "first" => First::make,
        "amount-and-unit" => AmountAndUnit::make,
        "iri-in-systems" => IriInSystems::make,
        "coding-not-carried" => CodingNotCarried::make,
        "label" => Label::make,
        "date" => Date::make,
        "day" => Day::make,
        "not-a-date" => NotADate::make,
        "whole-number" => WholeNumber::make,
        "one-of" => OneOf::make,
        "boolean" => Boolean::make,
        "stated" => Stated::make,
        "instant" => Instant::make,
        "coding" => Coding::make,
        "code-in-system" => CodeInSystem::make,
        "absent-reason" => AbsentReason::make,
        "not-carried" => NotCarried::make,
        "not-built" => NotBuilt::make,
        _ => return None,
    })
}

/// A member that is there: JSON null is no value.
pub fn member<'v>(of: &'v Value, name: &str) -> Option<&'v Value> {
    of.get(name).filter(|value| !value.is_null())
}

pub fn items(of: Option<&Value>) -> &[Value] {
    match of {
        Some(Value::Array(items)) => items,
        _ => &[],
    }
}

/// A string, number or boolean as its text.
pub fn as_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(truth) => Some(truth.to_string()),
        _ => None,
    }
}

/// A coding's system as it is read and its code without the blanks around it, where it has both.
fn read_coding(coding: &Value, ctx: &Ctx) -> (Option<String>, Option<String>) {
    let system = member(coding, "system")
        .and_then(as_text)
        .and_then(|written| ctx.codes.read(&written));
    let code = member(coding, "code").and_then(as_text).and_then(|code| {
        let code = code.trim_matches([' ', '\t', '\n', '\r']);
        (!code.is_empty()).then(|| code.to_owned())
    });
    (system, code)
}

fn is_absence(system: &str) -> bool {
    system == DATA_ABSENT_REASON || system == NULL_FLAVOR
}

fn local(iri: &str) -> &str {
    iri.rsplit_once('#').map_or(iri, |(_, local)| local)
}

/// **text.** The value as written.
struct Text {
    predicate: String,
}

impl Text {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(Text {
            predicate: row.predicate()?,
        }))
    }
}

impl Rule for Text {
    fn apply<'t>(&'t self, value: &Value, _: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        if let Some(written) = literal(value) {
            out.write(&self.predicate, written);
        }
    }
}

/// **said.** The value as written, where it is more than white space.
struct Said {
    predicate: String,
}

impl Said {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(Said {
            predicate: row.predicate()?,
        }))
    }
}

impl Rule for Said {
    fn apply<'t>(&'t self, value: &Value, _: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        if as_text(value).is_some_and(|text| !text.trim().is_empty()) {
            if let Some(written) = literal(value) {
                out.write(&self.predicate, written);
            }
        }
    }
}

/// **first.** Of a list, the first value as written; each later one is refused at itself.
struct First {
    predicate: String,
    gap: String,
}

impl First {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(First {
            predicate: row.predicate()?,
            gap: row.gap()?,
        }))
    }
}

impl Rule for First {
    fn apply<'t>(&'t self, value: &Value, pointer: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        for (place, item) in items(Some(value)).iter().enumerate() {
            match (place, literal(item)) {
                (0, Some(first)) => out.write(&self.predicate, first),
                (0, None) => {}
                (_, holding) => out.refuse(&self.gap, &format!("{pointer}/{place}"), holding),
            }
        }
    }
}

/// **amount-and-unit.** A Quantity as text: its value, then a space and its unit where it has
/// one. One with no value writes nothing.
struct AmountAndUnit {
    predicate: String,
}

impl AmountAndUnit {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(AmountAndUnit {
            predicate: row.predicate()?,
        }))
    }
}

impl Rule for AmountAndUnit {
    fn reads(&self) -> Reads<'_> {
        Reads::Members(&["value", "unit"])
    }

    fn apply<'t>(&'t self, value: &Value, _: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        let Some(amount) = member(value, "value").and_then(as_text) else {
            return;
        };
        let text = match member(value, "unit").and_then(as_text) {
            Some(unit) => format!("{amount} {unit}"),
            None => amount,
        };
        out.write(&self.predicate, term::text(text));
    }
}

/// **iri-in-systems.** A coding in one of the row's `systems`, written exactly, as its code's
/// IRI. A code in any other system, or in none, is refused at the code under the row's
/// `outside`, and a coding with a system and no code at its system under the row's `no-code`,
/// where the row names them.
struct IriInSystems {
    predicate: String,
    systems: Vec<String>,
    outside: Option<String>,
    no_code: Option<String>,
}

impl IriInSystems {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(IriInSystems {
            predicate: row.predicate()?,
            systems: row
                .text("systems")?
                .split_whitespace()
                .map(str::to_owned)
                .collect(),
            outside: row.optional_iri("outside"),
            no_code: row.optional_iri("no-code"),
        }))
    }
}

impl Rule for IriInSystems {
    fn reads(&self) -> Reads<'_> {
        Reads::Members(&["system", "code"])
    }

    fn apply<'t>(&'t self, value: &Value, pointer: &str, ctx: &Ctx, out: &mut Out<'_, 't>) {
        let system = member(value, "system");
        let Some(code) = member(value, "code") else {
            if let (Some(system), Some(gap)) = (system, &self.no_code) {
                out.refuse(gap, &format!("{pointer}/system"), literal(system));
            }
            return;
        };
        let read = system
            .and_then(Value::as_str)
            .filter(|system| self.systems.iter().any(|one| one == system))
            .zip(as_text(code))
            .and_then(|(system, code)| ctx.codes.code_iri(system, code.trim()));
        match (read, &self.outside) {
            (Some(code), _) => out.write(&self.predicate, term::iri(code)),
            (None, Some(gap)) => out.refuse(gap, &format!("{pointer}/code"), literal(code)),
            (None, None) => {}
        }
    }
}

/// **coding-not-carried.** Nothing is written; a coding is reported at its code, holding it,
/// else at its system.
struct CodingNotCarried {
    gap: String,
}

impl CodingNotCarried {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(CodingNotCarried { gap: row.gap()? }))
    }
}

impl Rule for CodingNotCarried {
    fn reads(&self) -> Reads<'_> {
        Reads::Nothing
    }

    fn apply<'t>(&'t self, value: &Value, pointer: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        for name in ["code", "system"] {
            if let Some(held) = member(value, name) {
                out.refuse(&self.gap, &format!("{pointer}/{name}"), literal(held));
                return;
            }
        }
    }
}

/// **label.** A CodeableConcept's text, else the display of its first coding that has one; an
/// empty one is no label.
struct Label {
    predicate: String,
}

impl Label {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(Label {
            predicate: row.predicate()?,
        }))
    }
}

impl Rule for Label {
    fn reads(&self) -> Reads<'_> {
        Reads::Members(&["text", "coding/display"])
    }

    fn apply<'t>(&'t self, value: &Value, _: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        let label = member(value, "text").or_else(|| {
            items(member(value, "coding"))
                .iter()
                .find_map(|coding| member(coding, "display"))
        });
        if let Some(label) = label.filter(|label| label.as_str() != Some("")) {
            if let Some(label) = literal(label) {
                out.write(&self.predicate, label);
            }
        }
    }
}

static DATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(([0-9]{3}[1-9]|[0-9]{2}[1-9]0|[0-9][1-9]00|[1-9]000)(-(0[1-9]|1[0-2])|-((0[13578]|1[02])-(0[1-9]|[12][0-9]|3[01])|(0[469]|11)-(0[1-9]|[12][0-9]|30)|02-(0[1-9]|1[0-9]|2[0-8]))(T([01][0-9]|2[0-3]):[0-5][0-9](:[0-5][0-9]([.][0-9]+)?)?(Z|[+-]((0[0-9]|1[0-3]):[0-5][0-9]|14:00)))?)?|([0-9]{2}(0[48]|[2468][048]|[13579][26])|(0[48]|[2468][048]|[13579][26])00)-02-29(T([01][0-9]|2[0-3]):[0-5][0-9](:[0-5][0-9]([.][0-9]+)?)?(Z|[+-]((0[0-9]|1[0-3]):[0-5][0-9]|14:00)))?)$")
        .expect("a regular expression")
});

/// A FHIR date or dateTime as a value typed by how precisely it was written, and whether a time
/// written to the minute was padded to the second. A time is written in its canonical form.
pub fn read_date(written: &str) -> Option<(Term, bool)> {
    if !DATE.is_match(written) {
        return None;
    }
    let of = |datatype: &str| term::typed(written, format!("{XSD}{datatype}"));
    Some(match written.len() {
        4 => (of("gYear"), false),
        7 => (of("gYearMonth"), false),
        10 => (of("date"), false),
        _ => {
            let padded = written.as_bytes()[16] != b':';
            let read = if padded {
                format!("{}:00{}", &written[..16], &written[16..])
            } else {
                written.to_owned()
            };
            let canonical = DateTime::from_str(&read).ok()?.to_string();
            (term::typed(canonical, format!("{XSD}dateTime")), padded)
        }
    })
}

/// **date.** A FHIR date or dateTime as a value typed by how precisely it was written; a time
/// without seconds is padded and what was written is kept; anything else is refused.
struct Date {
    predicate: String,
    gap: String,
    /// The node that keeps a padded time as it was written.
    padded: String,
}

impl Date {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        let predicate = row.predicate()?;
        Ok(Box::new(Date {
            padded: format!("padded-{}", local(&predicate)),
            predicate,
            gap: row.gap()?,
        }))
    }
}

impl Rule for Date {
    fn apply<'t>(&'t self, value: &Value, pointer: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        match value.as_str().and_then(read_date) {
            Some((read, padded)) => {
                out.write(&self.predicate, read);
                if padded {
                    let node = || Subject::Node(self.padded.clone());
                    out.write_on(
                        Subject::Version,
                        PADDED_DATE_TIME,
                        Object::Node(self.padded.clone()),
                    );
                    out.write_on(
                        node(),
                        PADDED_DATE_TIME_PROPERTY,
                        term::iri(self.predicate.as_str()),
                    );
                    out.write_on(
                        node(),
                        TIME_AS_WRITTEN,
                        term::text(value.as_str().unwrap_or_default()),
                    );
                }
            }
            None => {
                if let Some(written) = literal(value) {
                    out.refuse(&self.gap, pointer, Some(written));
                }
            }
        }
    }
}

/// **day.** A FHIR date: a year, a year and month, or a day. A value with a time, or that is no
/// date, is refused.
struct Day {
    predicate: String,
    gap: String,
}

impl Day {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(Day {
            predicate: row.predicate()?,
            gap: row.gap()?,
        }))
    }
}

impl Rule for Day {
    fn apply<'t>(&'t self, value: &Value, pointer: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        let read = value
            .as_str()
            .filter(|written| written.len() <= 10)
            .and_then(read_date);
        match read {
            Some((read, _)) => out.write(&self.predicate, read),
            None => {
                if let Some(written) = literal(value) {
                    out.refuse(&self.gap, pointer, Some(written));
                }
            }
        }
    }
}

/// **not-a-date.** Nothing is written; a value that is no FHIR date or dateTime is refused.
struct NotADate {
    gap: String,
}

impl NotADate {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(NotADate { gap: row.gap()? }))
    }
}

impl Rule for NotADate {
    fn reads(&self) -> Reads<'_> {
        Reads::Nothing
    }

    fn apply<'t>(&'t self, value: &Value, pointer: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        if value.as_str().and_then(read_date).is_none() {
            if let Some(written) = literal(value) {
                out.refuse(&self.gap, pointer, Some(written));
            }
        }
    }
}

/// **whole-number.** Digits alone as an `xsd:integer`, where the number is at least the row's
/// `least`, 0 where the row names none; anything else is refused.
struct WholeNumber {
    predicate: String,
    gap: String,
    least: u64,
}

impl WholeNumber {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        let least = match row.optional("least") {
            Some(least) => least
                .parse()
                .map_err(|_| format!("`least` is a whole number, not `{least}`"))?,
            None => 0,
        };
        Ok(Box::new(WholeNumber {
            predicate: row.predicate()?,
            gap: row.gap()?,
            least,
        }))
    }
}

/// Digits alone as an `xsd:integer`, where the number is at least `least`.
pub fn read_whole_number(written: &str, least: u64) -> Option<Term> {
    let digits = !written.is_empty() && written.bytes().all(|byte| byte.is_ascii_digit());
    let significant = written.trim_start_matches('0');
    let large_enough = match significant.parse::<u64>() {
        Ok(number) => number >= least,
        // More digits than a u64 holds is more than any `least`; no digits left is zero.
        Err(_) => !significant.is_empty() || least == 0,
    };
    (digits && large_enough).then(|| {
        let canonical = if significant.is_empty() {
            "0"
        } else {
            significant
        };
        term::typed(canonical, format!("{XSD}integer"))
    })
}

impl Rule for WholeNumber {
    fn apply<'t>(&'t self, value: &Value, pointer: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        let Some(written) = as_text(value) else {
            return;
        };
        match read_whole_number(&written, self.least) {
            Some(number) => out.write(&self.predicate, number),
            None => out.refuse(&self.gap, pointer, literal(value)),
        }
    }
}

/// **one-of.** The value as written where it is one of the row's `among`, words apart by
/// spaces; any other is refused.
struct OneOf {
    predicate: String,
    gap: String,
    among: Vec<String>,
}

impl OneOf {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(OneOf {
            predicate: row.predicate()?,
            gap: row.gap()?,
            among: row
                .text("among")?
                .split_whitespace()
                .map(str::to_owned)
                .collect(),
        }))
    }
}

impl Rule for OneOf {
    fn apply<'t>(&'t self, value: &Value, pointer: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        let Some(written) = literal(value) else {
            return;
        };
        if value
            .as_str()
            .is_some_and(|written| self.among.iter().any(|one| one == written))
        {
            out.write(&self.predicate, written);
        } else {
            out.refuse(&self.gap, pointer, Some(written));
        }
    }
}

/// **boolean.** `true` or `false` as an `xsd:boolean`; anything else writes nothing.
struct Boolean {
    predicate: String,
}

impl Boolean {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(Boolean {
            predicate: row.predicate()?,
        }))
    }
}

impl Rule for Boolean {
    fn apply<'t>(&'t self, value: &Value, _: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        let read = match value {
            Value::Bool(read) => Some(*read),
            Value::String(written) if written == "true" => Some(true),
            Value::String(written) if written == "false" => Some(false),
            _ => None,
        };
        if let Some(read) = read {
            out.write(&self.predicate, term::typed(read.to_string(), XSD_BOOLEAN));
        }
    }
}

/// **stated.** `true`, as an `xsd:boolean`, where the source has a value at the path at all.
struct Stated {
    predicate: String,
}

impl Stated {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(Stated {
            predicate: row.predicate()?,
        }))
    }
}

impl Rule for Stated {
    fn apply<'t>(&'t self, _: &Value, _: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        out.write(&self.predicate, term::typed("true", XSD_BOOLEAN));
    }
}

/// **instant.** A FHIR instant as an `xsd:dateTime`, its fraction and offset as written; with
/// `form: canonical`, in its canonical form. A value that holds no time to the second is
/// refused.
struct Instant {
    predicate: String,
    canonical: bool,
    gap: String,
}

impl Instant {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        let form = row.optional("form");
        if form.as_deref().is_some_and(|form| form != "canonical") {
            return Err("`form` is canonical, or is left out".to_owned());
        }
        Ok(Box::new(Instant {
            predicate: row.predicate()?,
            canonical: form.is_some(),
            gap: row.gap()?,
        }))
    }
}

impl Rule for Instant {
    fn apply<'t>(&'t self, value: &Value, pointer: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        match value
            .as_str()
            .filter(|written| written.len() > 10)
            .and_then(|written| Some((written, read_date(written)?)))
        {
            Some((_, (read, false))) if self.canonical => out.write(&self.predicate, read),
            Some((written, (_, false))) => {
                out.write(
                    &self.predicate,
                    term::typed(written, format!("{XSD}dateTime")),
                );
            }
            _ => {
                if let Some(written) = literal(value) {
                    out.refuse(&self.gap, pointer, Some(written));
                }
            }
        }
    }
}

/// **coding.** A coding as an IRI where its system has an IRI form, else as a literal typed by its
/// system on the row's `other` predicate. One with no system, or a code of blanks, is refused at
/// its code; one with no code, at its system; one whose system is no absolute URI, at its system
/// and at its code. A coding that says why a value is absent is not a code.
///
/// A row may narrow this. With `iris`, only the systems it lists are written as IRIs. With no
/// `other`, a code in a system that is not written as an IRI is refused at its code. With
/// `reasons: as-codes`, a coding that says why a value is absent is read as any other; with
/// `reasons` a gap, it is refused at its code under that gap.
struct Coding {
    predicate: String,
    iris: Option<Vec<String>>,
    other: Option<String>,
    reasons_are_codes: bool,
    /// The gap a coding that says why a value is absent is refused under.
    reasons_refused: Option<String>,
    gap: String,
}

impl Coding {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        let reasons = row.optional_iri("reasons");
        let reasons_are_codes = reasons.as_deref() == Some("as-codes");
        Ok(Box::new(Coding {
            predicate: row.predicate()?,
            iris: row
                .optional("iris")
                .map(|systems| systems.split_whitespace().map(str::to_owned).collect()),
            other: row.optional_iri("other"),
            reasons_are_codes,
            reasons_refused: reasons.filter(|_| !reasons_are_codes),
            gap: row.gap()?,
        }))
    }
}

impl Rule for Coding {
    fn reads(&self) -> Reads<'_> {
        Reads::Members(&["system", "code"])
    }

    fn apply<'t>(&'t self, value: &Value, pointer: &str, ctx: &Ctx, out: &mut Out<'_, 't>) {
        let system = member(value, "system");
        let code = member(value, "code");
        let (read, code_read) = read_coding(value, ctx);
        if let (Some(system), Some(code)) = (&read, &code_read) {
            if is_absence(system) && !self.reasons_are_codes {
                if let Some(gap) = &self.reasons_refused {
                    let code = member(value, "code").and_then(literal);
                    out.refuse(gap, &format!("{pointer}/code"), code);
                }
                return;
            }
            let as_iri = self
                .iris
                .as_ref()
                .is_none_or(|systems| systems.contains(system));
            match (
                ctx.codes.code_iri(system, code).filter(|_| as_iri),
                &self.other,
            ) {
                (Some(code), _) => out.write(&self.predicate, term::iri(code)),
                (None, Some(other)) => out.write(other, term::typed(code.clone(), system.clone())),
                (None, None) => out.refuse(
                    &self.gap,
                    &format!("{pointer}/code"),
                    member(value, "code").and_then(literal),
                ),
            }
            return;
        }
        if system.is_none() && code.is_none() {
            return;
        }
        if system.is_none() || (read.is_some() && code.is_some()) {
            out.refuse(
                &self.gap,
                &format!("{pointer}/code"),
                code.and_then(literal),
            );
        } else {
            out.refuse(
                &self.gap,
                &format!("{pointer}/system"),
                system.and_then(literal),
            );
            if code_read.is_some() {
                out.refuse(
                    &self.gap,
                    &format!("{pointer}/code"),
                    code.and_then(literal),
                );
            }
        }
    }
}

/// **code-in-system.** The code of a coding of the row's system; a code of another system, or of
/// none, is refused.
struct CodeInSystem {
    predicate: String,
    system: String,
    gap: String,
}

impl CodeInSystem {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(CodeInSystem {
            predicate: row.predicate()?,
            system: row.text("system")?,
            gap: row.gap()?,
        }))
    }
}

impl Rule for CodeInSystem {
    fn reads(&self) -> Reads<'_> {
        Reads::Members(&["system", "code"])
    }

    fn apply<'t>(&'t self, value: &Value, pointer: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        let Some(code) = member(value, "code").and_then(literal) else {
            return;
        };
        if member(value, "system").and_then(Value::as_str) == Some(self.system.as_str()) {
            out.write(&self.predicate, code);
        } else {
            out.refuse(&self.gap, &format!("{pointer}/code"), Some(code));
        }
    }
}

/// **absent-reason.** Why the row's predicate has no value: a data-absent-reason or NullFlavor
/// code its system defines, read only where the concept has no other coding; else refused.
/// With `beside`, the names of the members that would hold the value, a reason is also refused
/// where the resource has one of them.
struct AbsentReason {
    /// The members of the resource that hold the value the reason stands for.
    beside: Vec<String>,
    /// The property whose value is absent.
    property: String,
    gap: String,
    node: String,
}

impl AbsentReason {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        let property = row.predicate()?;
        Ok(Box::new(AbsentReason {
            node: format!("absent-{}", local(&property)),
            property,
            beside: row
                .optional("beside")
                .map(|names| names.split_whitespace().map(str::to_owned).collect())
                .unwrap_or_default(),
            gap: row.gap()?,
        }))
    }

    /// Writes the reason where it is one and the concept holds no value beside it.
    fn carried<'t>(
        &'t self,
        system: &str,
        code: &str,
        with_value: bool,
        ctx: &Ctx,
        out: &mut Out<'_, 't>,
    ) -> bool {
        match ctx.codes.code_iri(system, code) {
            Some(reason) if !with_value && ctx.codes.is_absent_reason(&reason) => {
                let node = || Subject::Node(self.node.clone());
                out.write_on(
                    Subject::Version,
                    VALUE_ABSENT_FOR_REASON,
                    Object::Node(self.node.clone()),
                );
                out.write_on(
                    node(),
                    ABSENT_VALUE_PROPERTY,
                    term::iri(self.property.as_str()),
                );
                out.write_on(node(), ABSENT_REASON_CODE, term::iri(reason));
                true
            }
            _ => false,
        }
    }
}

impl Rule for AbsentReason {
    fn reads(&self) -> Reads<'_> {
        Reads::Members(&["extension", "coding/system", "coding/code"])
    }

    fn apply<'t>(&'t self, value: &Value, pointer: &str, ctx: &Ctx, out: &mut Out<'_, 't>) {
        let codings = items(member(value, "coding"));
        let both = |coding: &Value| match read_coding(coding, ctx) {
            (Some(system), Some(code)) => Some((system, code)),
            _ => None,
        };
        let with_value = codings
            .iter()
            .filter_map(both)
            .any(|(system, _)| !is_absence(&system))
            || self
                .beside
                .iter()
                .any(|name| member(ctx.record.resource, name).is_some());
        for (place, coding) in codings.iter().enumerate() {
            let Some((system, code)) = both(coding).filter(|(system, _)| is_absence(system)) else {
                continue;
            };
            if !self.carried(&system, &code, with_value, ctx, out) {
                out.refuse(
                    &self.gap,
                    &format!("{pointer}/coding/{place}/code"),
                    Some(term::text(code)),
                );
                out.refuse(
                    &self.gap,
                    &format!("{pointer}/coding/{place}/system"),
                    member(coding, "system").and_then(literal),
                );
            }
        }
        for (place, extension) in items(member(value, "extension")).iter().enumerate() {
            if member(extension, "url").and_then(Value::as_str)
                != Some(DATA_ABSENT_REASON_EXTENSION)
            {
                continue;
            }
            let Some(code) = member(extension, "valueCode") else {
                continue;
            };
            let carried = as_text(code)
                .is_some_and(|code| self.carried(DATA_ABSENT_REASON, &code, with_value, ctx, out));
            if !carried {
                out.refuse(
                    &self.gap,
                    &format!("{pointer}/extension/{place}/valueCode"),
                    literal(code),
                );
            }
        }
    }
}

/// **not-carried.** Nothing is written; the value, or the first member it has of those the row
/// names as `holding`, is reported under the row's gap. With `beside`, only where the resource
/// also has that member.
struct NotCarried {
    gap: String,
    holding: Option<String>,
    beside: Option<String>,
}

impl NotCarried {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(NotCarried {
            gap: row.gap()?,
            holding: row.optional("holding"),
            beside: row.optional("beside"),
        }))
    }
}

impl Rule for NotCarried {
    fn reads(&self) -> Reads<'_> {
        Reads::Nothing
    }

    fn apply<'t>(&'t self, value: &Value, pointer: &str, ctx: &Ctx, out: &mut Out<'_, 't>) {
        if self
            .beside
            .as_ref()
            .is_some_and(|name| member(ctx.record.resource, name).is_none())
        {
            return;
        }
        let holding = match &self.holding {
            Some(names) => names
                .split_whitespace()
                .find_map(|name| member(value, name))
                .and_then(literal),
            None => literal(value),
        };
        out.refuse(&self.gap, pointer, holding);
    }
}

/// **not-built.** A member today's adapter reads and this converter does not yet: counted, so
/// that a run says so. Not a rule of the specification.
struct NotBuilt {
    what: String,
}

impl NotBuilt {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(NotBuilt {
            what: row.text("what")?,
        }))
    }
}

impl Rule for NotBuilt {
    fn reads(&self) -> Reads<'_> {
        Reads::Nothing
    }

    fn apply<'t>(&'t self, _: &Value, _: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        out.not_built(&self.what);
    }
}

static DECIMAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[+-]?([0-9]+(\.[0-9]*)?|\.[0-9]+)([eE][+-]?[0-9]+)?$")
        .expect("a regular expression")
});

/// A FHIR decimal as a canonical `xsd:decimal`: no exponent, no leading or trailing zero, no sign
/// on zero. A value that is no decimal, or one whose exponent would add more than 20 zeros
/// either side of the point, gives none.
pub fn read_decimal(written: &str) -> Option<String> {
    if !DECIMAL.is_match(written) {
        return None;
    }
    let negative = written.starts_with('-');
    let unsigned = written.trim_start_matches(['+', '-']);
    let (mantissa, exponent) = match unsigned.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, exponent.parse::<i64>().ok()?),
        None => (unsigned, 0),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = format!("{whole}{fraction}");
    let places = i64::try_from(digits.len()).ok()?;
    let point = i64::try_from(whole.len()).ok()?.checked_add(exponent)?;
    if point + 20 < 0 || point - places > 20 {
        return None;
    }
    let zeros = |count: i64| "0".repeat(usize::try_from(count).unwrap_or_default());
    let (whole, fraction) = if point <= 0 {
        (String::new(), format!("{}{digits}", zeros(-point)))
    } else if point >= places {
        (format!("{digits}{}", zeros(point - places)), String::new())
    } else {
        let (whole, fraction) = digits.split_at(usize::try_from(point).ok()?);
        (whole.to_owned(), fraction.to_owned())
    };
    let whole = whole.trim_start_matches('0');
    let fraction = fraction.trim_end_matches('0');
    let mut magnitude = if whole.is_empty() {
        "0".to_owned()
    } else {
        whole.to_owned()
    };
    if !fraction.is_empty() {
        magnitude = format!("{magnitude}.{fraction}");
    }
    Some(if negative && magnitude != "0" {
        format!("-{magnitude}")
    } else {
        magnitude
    })
}

const SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

/// An NDC as Cascade's 11 digits: the 10-digit label code with its hyphens, in one of the
/// three segmentings the missing digit tells apart, or 11 digits. Ten digits with no hyphens,
/// or anything else, are no code.
pub fn ndc_digits(code: &str) -> Option<String> {
    let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    let parts: Vec<&str> = code.split('-').collect();
    match parts.as_slice() {
        [whole] if whole.len() == 11 && digits(whole) => Some((*whole).to_owned()),
        [labeler, product, package] if digits(labeler) && digits(product) && digits(package) => {
            match (labeler.len(), product.len(), package.len()) {
                (5, 4, 2) => Some(format!("{labeler}{product}{package}")),
                (4, 4, 2) => Some(format!("0{labeler}{product}{package}")),
                (5, 3, 2) => Some(format!("{labeler}0{product}{package}")),
                (5, 4, 1) => Some(format!("{labeler}{product}0{package}")),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether a media type names the type `text`, with no `charset` parameter other than UTF-8.
pub fn names_text(media_type: &str) -> bool {
    let utf_8 = |charset: &str| {
        let value = charset.trim_matches(SPACE);
        let unquoted = match value.strip_prefix('"') {
            Some(inside) => inside.strip_suffix('"'),
            None => Some(value),
        };
        unquoted.is_some_and(|charset| charset.eq_ignore_ascii_case("utf-8"))
    };
    let mut parts = media_type.split(';');
    let essence = parts.next().unwrap_or_default().trim_matches(SPACE);
    essence
        .split_once('/')
        .is_some_and(|(kind, _)| kind.eq_ignore_ascii_case("text"))
        && parts.all(|parameter| match parameter.split_once('=') {
            Some((name, value)) if name.trim_matches(SPACE).eq_ignore_ascii_case("charset") => {
                utf_8(value)
            }
            _ => true,
        })
}

/// The text that padded base64 holds as UTF-8, white space in it passed over; none where it
/// holds nothing, or is not base64 of UTF-8.
pub fn text_from_base64(written: &str) -> Option<String> {
    use base64::Engine;
    let base64: String = written.chars().filter(|c| !SPACE.contains(c)).collect();
    if base64.is_empty() {
        return None;
    }
    let octets = base64::engine::general_purpose::STANDARD
        .decode(base64)
        .ok()?;
    String::from_utf8(octets).ok()
}
