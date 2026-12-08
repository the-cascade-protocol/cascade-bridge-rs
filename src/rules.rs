//! The rules that know no source format: each reads a plain value. A name, one sentence and
//! its vectors. With them, what an adapter's own rules read a value with.

use crate::path::literal;
use crate::rule::{Ctx, Out, Reads, Rule};
use crate::table::{Make, Params};
use crate::term::{self, Term};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

const XSD: &str = "http://www.w3.org/2001/XMLSchema#";
const XSD_BOOLEAN: &str = "http://www.w3.org/2001/XMLSchema#boolean";

/// A shared rule by its name.
pub fn shared(name: &str) -> Option<Make> {
    Some(match name {
        "text" => Text::make,
        "said" => Said::make,
        "first" => First::make,
        "whole-number" => WholeNumber::make,
        "one-of" => OneOf::make,
        "read-as" => ReadAs::make,
        "boolean" => Boolean::make,
        "stated" => Stated::make,
        "not-carried" => NotCarried::make,
        _ => return None,
    })
}

pub const SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

/// A code or a label as the key it is compared by: without the white space around it, in
/// lower case.
pub fn label(written: &str) -> String {
    written.trim_matches(SPACE).to_lowercase()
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
        if let Some(written) = as_text(value).filter(|text| !text.trim().is_empty()) {
            out.write(&self.predicate, term::text(written));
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

/// **read-as.** What the row's `values` read the value as: each a word written and the word it
/// is read as, with `=` between, words apart by spaces. Any other value writes nothing.
struct ReadAs {
    predicate: String,
    values: Vec<(String, String)>,
}

impl ReadAs {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        let values = row
            .text("values")?
            .split_whitespace()
            .map(|value| {
                value
                    .split_once('=')
                    .map(|(written, read)| (written.to_owned(), read.to_owned()))
                    .ok_or_else(|| format!("`values` gives each as `written=read`, not `{value}`"))
            })
            .collect::<Result<_, _>>()?;
        Ok(Box::new(ReadAs {
            predicate: row.predicate()?,
            values,
        }))
    }
}

impl Rule for ReadAs {
    fn apply<'t>(&'t self, value: &Value, _: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        let read = value.as_str().and_then(|written| {
            self.values
                .iter()
                .find(|(listed, _)| listed == written)
                .map(|(_, read)| read.as_str())
        });
        if let Some(read) = read {
            out.write(&self.predicate, term::text(read));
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

/// What stands in a value at a path of member names and places in lists, joined by `/`.
fn reach<'v>(value: &'v Value, path: &str) -> Option<&'v Value> {
    path.split('/')
        .try_fold(value, |within, step| match within {
            Value::Array(items) => items.get(step.parse::<usize>().ok()?),
            _ => member(within, step),
        })
}

/// **not-carried.** Nothing is written; the value, or the first it has of those the row names
/// as `holding`, is reported under the row's gap. Each is a member's name, or a path of
/// members and places in lists joined by `/`: `coding/0/code`. With `beside`, only where the
/// resource also has that member.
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
                .find_map(|path| reach(value, path))
                .and_then(literal),
            None => literal(value),
        };
        out.refuse(&self.gap, pointer, holding);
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
