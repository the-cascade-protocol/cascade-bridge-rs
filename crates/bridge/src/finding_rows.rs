use crate::annotation::SelectorType;
use crate::error::Result;
use crate::terms::{
    CASCADE_OCCURRENCE_COUNT, CASCADE_SOURCE_PATH_NOT_ACCOUNTED, OA_ANNOTATION, OA_HAS_BODY,
    OA_HAS_SELECTOR, OA_HAS_TARGET, OA_MOTIVATED_BY, OA_REFINED_BY, RDF_TYPE, RDF_VALUE,
    SH_FOCUS_NODE, SH_INFO, SH_RESULT_PATH, SH_RESULT_SEVERITY, SH_VALUE,
};
use crate::validate::names_a_schema_rule;
use oxrdf::vocab::xsd;
use oxrdf::{BlankNode, GraphName, Literal, NamedNode, NamedOrBlankNode, Quad, Term};
use std::collections::{BTreeMap, HashMap};
use std::fmt::{self, Write as _};

const COLUMNS: [&str; 4] = ["?body", "?record", "?at", "?value"];
const COUNT_COLUMN: &str = "?count";

/// What a finding says besides its row, and what a row therefore does not hold: the
/// Bridge's own structure of a finding, and the two things a test about it is told apart by.
const BESIDE_THE_ROW: [&str; 9] = [
    RDF_TYPE,
    OA_HAS_TARGET,
    OA_HAS_BODY,
    OA_MOTIVATED_BY,
    SH_RESULT_SEVERITY,
    SH_VALUE,
    CASCADE_OCCURRENCE_COUNT,
    SH_RESULT_PATH,
    SH_FOCUS_NODE,
];

const SHACL: &str = "http://www.w3.org/ns/shacl#";
const BRIDGE: &str = "https://ns.cascadeprotocol.org/bridge/v1-draft#";

/// A finding's `sh:value`, as the term it is: a plain string never equals a typed one, an
/// integer a string, or an IRI a literal.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Value {
    Plain(String),
    Typed(String, String),
    Language(String, String),
    Iri(String),
}

impl fmt::Display for Value {
    /// In the form a cell is written: N-Triples.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Plain(text) => f.write_str(&escaped(text)),
            Value::Typed(text, datatype) => write!(f, "{}^^<{datatype}>", escaped(text)),
            Value::Language(text, tag) => write!(f, "{}@{tag}", escaped(text)),
            Value::Iri(iri) => write!(f, "<{iri}>"),
        }
    }
}

impl Value {
    fn of(term: &Term) -> std::result::Result<Self, String> {
        match term {
            Term::NamedNode(named) => Ok(Value::Iri(named.as_str().to_owned())),
            Term::Literal(literal) => Ok(match literal.language() {
                Some(tag) => Value::Language(literal.value().to_owned(), tag.to_owned()),
                None if literal.datatype() == xsd::STRING => {
                    Value::Plain(literal.value().to_owned())
                }
                None => Value::Typed(
                    literal.value().to_owned(),
                    literal.datatype().as_str().to_owned(),
                ),
            }),
            other => Err(format!("its sh:value {other} is no IRI and no literal")),
        }
    }

    fn term(&self) -> Result<Term> {
        Ok(match self {
            Value::Plain(text) => Literal::new_simple_literal(text).into(),
            Value::Typed(text, datatype) => {
                Literal::new_typed_literal(text, NamedNode::new(datatype)?).into()
            }
            Value::Language(text, tag) => Literal::new_language_tagged_literal(text, tag)
                .map_err(|why| crate::error::Error::adapter(format!("{tag:?}: {why}")))?
                .into(),
            Value::Iri(iri) => NamedNode::new(iri)?.into(),
        })
    }
}

/// What a finding says that a test about it compares.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Row {
    pub(crate) body: String,
    pub(crate) record: String,
    pub(crate) at: Option<String>,
    pub(crate) value: Option<Value>,
    pub(crate) count: Option<u64>,
}

impl fmt::Display for Row {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<{}> at record {:?}", self.body, self.record)?;
        match self.detail() {
            Some(detail) => write!(f, ", {detail}"),
            None => Ok(()),
        }
    }
}

impl Row {
    /// What the row says beyond its body and record.
    fn detail(&self) -> Option<String> {
        let parts: Vec<String> = [
            self.at.as_ref().map(|at| format!("within {at:?}")),
            self.value.as_ref().map(|value| format!("value {value}")),
            self.count.map(|count| format!("count {count}")),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!parts.is_empty()).then(|| parts.join(", "))
    }
}

/// A finding read from its quads: the row, where the finding can be said as one, and what
/// else it carries.
pub(crate) struct Finding {
    pub(crate) body: String,
    pub(crate) severity: Option<String>,
    pub(crate) value: Option<String>,
    pub(crate) path: Option<String>,
    pub(crate) focus: Option<String>,
    /// What it says that a row cannot hold: each predicate beyond [`BESIDE_THE_ROW`], and
    /// the severity where it is said more than once.
    pub(crate) beyond: Vec<String>,
    pub(crate) row: std::result::Result<Row, String>,
}

type Description<'a> = HashMap<&'a NamedOrBlankNode, Vec<(&'a str, &'a Term)>>;

fn described(quads: &[Quad]) -> Description<'_> {
    let mut description: Description<'_> = HashMap::new();
    for quad in quads {
        description
            .entry(&quad.subject)
            .or_default()
            .push((quad.predicate.as_str(), &quad.object));
    }
    description
}

fn subject_of(node: &Term) -> Option<NamedOrBlankNode> {
    match node {
        Term::NamedNode(named) => Some(NamedOrBlankNode::from(named.clone())),
        Term::BlankNode(blank) => Some(NamedOrBlankNode::from(blank.clone())),
        _ => None,
    }
}

fn objects_of<'a>(description: &Description<'a>, node: &Term, predicate: &str) -> Vec<&'a Term> {
    let Some(subject) = subject_of(node) else {
        return Vec::new();
    };
    description
        .get(&subject)
        .into_iter()
        .flatten()
        .filter(|(said, _)| *said == predicate)
        .map(|(_, object)| *object)
        .collect()
}

fn text(term: &Term) -> String {
    match term {
        Term::NamedNode(named) => named.as_str().to_owned(),
        Term::BlankNode(blank) => blank.as_str().to_owned(),
        Term::Literal(literal) => literal.value().to_owned(),
        Term::Triple(triple) => triple.to_string(),
    }
}

fn at_most_one<'a>(
    these: &[&'a Term],
    what: &str,
) -> std::result::Result<Option<&'a Term>, String> {
    match these {
        [] => Ok(None),
        [one] => Ok(Some(*one)),
        several => Err(format!("it has {} {what}", several.len())),
    }
}

fn exactly_one<'a>(these: &[&'a Term], what: &str) -> std::result::Result<&'a Term, String> {
    at_most_one(these, what)?.ok_or_else(|| format!("it has no {what}"))
}

/// Each finding of the quads, in the order its annotation is first met.
pub(crate) fn read(quads: &[Quad]) -> Vec<Finding> {
    let description = described(quads);
    let mut met: Vec<&NamedOrBlankNode> = Vec::new();
    for quad in quads {
        let annotation = quad.predicate.as_str() == RDF_TYPE
            && matches!(&quad.object, Term::NamedNode(n) if n.as_str() == OA_ANNOTATION);
        if annotation && !met.contains(&&quad.subject) {
            met.push(&quad.subject);
        }
    }
    met.into_iter()
        .map(|annotation| {
            let node = match annotation {
                NamedOrBlankNode::NamedNode(named) => Term::from(named.clone()),
                NamedOrBlankNode::BlankNode(blank) => Term::from(blank.clone()),
            };
            finding(&description, &node)
        })
        .collect()
}

fn finding(description: &Description<'_>, annotation: &Term) -> Finding {
    let said = |predicate: &str| objects_of(description, annotation, predicate);
    let kept = |predicate: &str| -> Option<String> {
        at_most_one(&said(predicate), predicate)
            .ok()
            .flatten()
            .map(text)
    };
    let row = row_of(description, annotation);
    let mut beyond: Vec<String> = Vec::new();
    let said_by = subject_of(annotation).and_then(|node| description.get(&node));
    for (predicate, _) in said_by.into_iter().flatten() {
        if !BESIDE_THE_ROW.contains(predicate) && !beyond.iter().any(|b| b == predicate) {
            beyond.push((*predicate).to_owned());
        }
    }
    if said(SH_RESULT_SEVERITY).len() > 1 {
        beyond.push(SH_RESULT_SEVERITY.to_owned());
    }
    Finding {
        beyond,
        body: kept(OA_HAS_BODY).unwrap_or_default(),
        severity: kept(SH_RESULT_SEVERITY),
        value: kept(SH_VALUE),
        path: kept(SH_RESULT_PATH),
        focus: kept(SH_FOCUS_NODE),
        row: row.map_err(|why| format!("a finding that cannot be said as a row: {why}")),
    }
}

fn row_of(description: &Description<'_>, annotation: &Term) -> std::result::Result<Row, String> {
    let said = |node: &Term, predicate: &str| objects_of(description, node, predicate);
    let body = text(exactly_one(&said(annotation, OA_HAS_BODY), "oa:hasBody")?);
    let target = exactly_one(&said(annotation, OA_HAS_TARGET), "oa:hasTarget")?;
    let selector = exactly_one(&said(target, OA_HAS_SELECTOR), "oa:hasSelector")?;
    let record = text(exactly_one(
        &said(selector, RDF_VALUE),
        "rdf:value on its selector",
    )?);
    let at = match at_most_one(&said(selector, OA_REFINED_BY), "oa:refinedBy")? {
        None => None,
        Some(refinement) => Some(text(exactly_one(
            &said(refinement, RDF_VALUE),
            "rdf:value on its refinement",
        )?)),
    };
    let value = at_most_one(&said(annotation, SH_VALUE), "sh:value")?
        .map(Value::of)
        .transpose()?;
    let count = match at_most_one(
        &said(annotation, CASCADE_OCCURRENCE_COUNT),
        "cascade:occurrenceCount",
    )?
    .map(text)
    {
        None => None,
        Some(written) => Some(
            written
                .parse::<u64>()
                .map_err(|_| format!("its cascade:occurrenceCount {written:?} is no count"))?,
        ),
    }
    .filter(|count| *count != 1);
    Ok(Row {
        body,
        record,
        at,
        value,
        count,
    })
}

/// Whether the Bridge itself, and no adapter's findings query, writes findings of the body.
fn written_by_the_bridge(body: &str) -> bool {
    body.starts_with(SHACL)
        || body.starts_with(BRIDGE)
        || body == CASCADE_SOURCE_PATH_NOT_ACCOUNTED
        || names_a_schema_rule(body)
}

/// The rows of findings, each finding sayable as one; otherwise why not. A finding is
/// sayable only where nothing it says goes uncompared: a row holds no predicate beyond
/// [`BESIDE_THE_ROW`], and no severity but the one its body declares (`declared`, by the
/// concepts of the adapter's gap scheme, else `sh:Info`) for a finding a findings query or
/// the gap scheme writes.
pub(crate) fn rows_of(
    findings: &[Finding],
    declared: &HashMap<String, String>,
) -> std::result::Result<Vec<Row>, String> {
    findings
        .iter()
        .map(|one| {
            let row = one.row.clone()?;
            let this = || format!("the finding {row}");
            if let Some(predicate) = one.beyond.first() {
                return Err(format!(
                    "{} carries <{predicate}>, which a row cannot hold",
                    this()
                ));
            }
            if let Some(severity) = one.severity.as_deref().filter(|_| !written_by_the_bridge(&one.body)) {
                let wanted = declared.get(&one.body).map_or(SH_INFO, String::as_str);
                if severity != wanted {
                    return Err(format!(
                        "{} is at <{severity}>, where its body declares <{wanted}>; a row cannot hold a severity other than the one its body declares",
                        this()
                    ));
                }
            }
            Ok(row)
        })
        .collect()
}

/// The findings the rows say, in the form a conversion writes them, so that the same
/// respelling of addresses reads both.
pub(crate) fn as_findings(rows: &[Row], selectors: SelectorType) -> Result<Vec<Quad>> {
    let about = |subject: &BlankNode, predicate: &str, object: Term| -> Result<Quad> {
        Ok(Quad::new(
            subject.clone(),
            NamedNode::new(predicate)?,
            object,
            GraphName::DefaultGraph,
        ))
    };
    let mut quads = Vec::new();
    for row in rows {
        let (annotation, target) = (BlankNode::default(), BlankNode::default());
        let selector = selectors.write_as(BlankNode::default(), &row.record, &mut quads)?;
        if let Some(at) = &row.at {
            let refinement = selectors.write_as(BlankNode::default(), at, &mut quads)?;
            quads.push(about(&selector, OA_REFINED_BY, Term::from(refinement))?);
        }
        let body = Term::from(NamedNode::new(&row.body)?);
        quads.push(about(
            &annotation,
            RDF_TYPE,
            Term::from(NamedNode::new(OA_ANNOTATION)?),
        )?);
        quads.push(about(
            &annotation,
            OA_HAS_TARGET,
            Term::from(target.clone()),
        )?);
        quads.push(about(&target, OA_HAS_SELECTOR, Term::from(selector))?);
        quads.push(about(&annotation, OA_HAS_BODY, body)?);
        if let Some(value) = &row.value {
            quads.push(about(&annotation, SH_VALUE, value.term()?)?);
        }
        if let Some(count) = row.count {
            let count = Literal::new_typed_literal(count.to_string(), xsd::INTEGER);
            quads.push(about(
                &annotation,
                CASCADE_OCCURRENCE_COUNT,
                Term::from(count),
            )?);
        }
    }
    Ok(quads)
}

fn unescaped(cell: &str) -> std::result::Result<String, String> {
    let inner = cell
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .filter(|_| cell.len() >= 2)
        .ok_or_else(|| format!("{cell:?} is not a quoted string"))?;
    let mut text = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Err(format!("{cell:?} holds a quote that is not written \\\"")),
            '\\' => {
                let escaped = chars
                    .next()
                    .ok_or_else(|| format!("{cell:?} ends in a lone backslash"))?;
                let digits = match escaped {
                    '\\' | '"' | '\'' => {
                        text.push(escaped);
                        continue;
                    }
                    't' => '\t',
                    'n' => '\n',
                    'r' => '\r',
                    'b' => '\u{8}',
                    'f' => '\u{c}',
                    'u' | 'U' => {
                        let length = if escaped == 'u' { 4 } else { 8 };
                        let hex: String = chars.by_ref().take(length).collect();
                        let decoded = u32::from_str_radix(&hex, 16)
                            .ok()
                            .filter(|_| {
                                hex.len() == length && hex.chars().all(|d| d.is_ascii_hexdigit())
                            })
                            .and_then(char::from_u32)
                            .ok_or_else(|| {
                                format!("{cell:?} holds \\{escaped}{hex}, no character")
                            })?;
                        text.push(decoded);
                        continue;
                    }
                    other => return Err(format!("{cell:?} holds the escape \\{other}")),
                };
                text.push(digits);
            }
            c => text.push(c),
        }
    }
    Ok(text)
}

/// An IRI as a cell holds it, without its angle brackets.
fn bracketed(cell: &str) -> Option<&str> {
    cell.strip_prefix('<')
        .and_then(|rest| rest.strip_suffix('>'))
        .filter(|iri| !iri.is_empty() && !iri.contains(['<', '>', '"', ' ', '\t']))
}

/// A value's cell: a quoted string is a plain string; any other term is written as N-Triples
/// writes it, `"text"^^<datatype>`, `"text"@language` or `<iri>`.
fn value_of_cell(cell: &str) -> std::result::Result<Value, String> {
    if cell.starts_with('<') {
        let iri =
            bracketed(cell).ok_or_else(|| format!("{cell:?} is not an IRI in angle brackets"))?;
        return NamedNode::new(iri)
            .map(|iri| Value::Iri(iri.into_string()))
            .map_err(|why| format!("{cell:?} is no absolute IRI: {why}"));
    }
    if !cell.starts_with('"') {
        return Err(format!(
            "{cell:?} is not a quoted string, an IRI in angle brackets, or a quoted string followed by ^^<datatype> or @language"
        ));
    }
    let mut closing = None;
    let mut chars = cell.char_indices().skip(1);
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '"' => {
                closing = Some(at);
                break;
            }
            _ => {}
        }
    }
    let closing = closing.ok_or_else(|| format!("{cell:?} has no closing quote"))?;
    let text = unescaped(&cell[..=closing])?;
    match &cell[closing + 1..] {
        "" => Ok(Value::Plain(text)),
        after if after.starts_with("^^") => bracketed(&after[2..])
            .ok_or_else(|| format!("{cell:?} holds {after:?} after its string, where a datatype is ^^<iri>"))
            .and_then(|datatype| {
                NamedNode::new(datatype)
                    .map_err(|why| format!("{cell:?} holds the datatype <{datatype}>, which is no absolute IRI: {why}"))
            })
            .map(|datatype| {
                if datatype.as_ref() == xsd::STRING {
                    Value::Plain(text)
                } else {
                    Value::Typed(text, datatype.into_string())
                }
            }),
        after
            if after.strip_prefix('@').is_some_and(|tag| {
                tag.starts_with(|c: char| c.is_ascii_alphabetic())
                    && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            }) =>
        {
            let tag = after[1..].to_ascii_lowercase();
            Literal::new_language_tagged_literal(&text, &tag)
                .map_err(|why| format!("{cell:?} holds the language tag {tag:?}, which is not well formed: {why}"))?;
            Ok(Value::Language(text, tag))
        }
        after => Err(format!(
            "{cell:?} holds a quote that is not written \\\", or {after:?} after its closing quote, where only ^^<datatype> or @language may follow"
        )),
    }
}

fn escaped(text: &str) -> String {
    let mut cell = String::from('"');
    for c in text.chars() {
        match c {
            '\\' => cell.push_str("\\\\"),
            '"' => cell.push_str("\\\""),
            '\t' => cell.push_str("\\t"),
            '\n' => cell.push_str("\\n"),
            '\r' => cell.push_str("\\r"),
            c => cell.push(c),
        }
    }
    cell.push('"');
    cell
}

fn header(with_count: bool) -> String {
    let mut columns = COLUMNS.to_vec();
    if with_count {
        columns.push(COUNT_COLUMN);
    }
    columns.join("\t")
}

/// The rows a file holds; otherwise the line that cannot be read and why.
pub(crate) fn parse(text: &str) -> std::result::Result<Vec<Row>, String> {
    let mut lines = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line));
    let first = lines.next().unwrap_or_default();
    let with_count = first == header(true);
    if !with_count && first != header(false) {
        return Err(format!(
            "line 1 is {first:?}, where the header is {:?}, with {COUNT_COLUMN:?} after it where a row says a count",
            header(false)
        ));
    }
    let width = COLUMNS.len() + usize::from(with_count);
    let mut lines: Vec<(usize, &str)> = lines.enumerate().map(|(n, line)| (n + 2, line)).collect();
    if lines.last().is_some_and(|(_, last)| last.is_empty()) {
        lines.pop();
    }
    lines
        .into_iter()
        .map(|(number, line)| {
            let cells: Vec<&str> = line.split('\t').collect();
            if cells.len() != width {
                return Err(format!(
                    "line {number} has {} cell(s) separated by tabs, where the header has {width}",
                    cells.len()
                ));
            }
            let said = |why: String| format!("line {number}: {why}");
            let body = bracketed(cells[0])
                .ok_or_else(|| said(format!("{:?} is not an IRI in angle brackets", cells[0])))?;
            let optional = |cell: &str| {
                if cell.is_empty() {
                    Ok(None)
                } else {
                    unescaped(cell).map(Some).map_err(said)
                }
            };
            let count = match cells.get(4).copied().unwrap_or_default() {
                "" => None,
                written => Some(
                    written
                        .parse::<u64>()
                        .ok()
                        .filter(|count| *count > 0 && written.chars().all(|c| c.is_ascii_digit()))
                        .ok_or_else(|| said(format!("{written:?} is no count")))?,
                ),
            }
            .filter(|count| *count != 1);
            Ok(Row {
                body: body.to_owned(),
                record: unescaped(cells[1]).map_err(said)?,
                at: optional(cells[2])?,
                value: Some(cells[3])
                    .filter(|cell| !cell.is_empty())
                    .map(value_of_cell)
                    .transpose()
                    .map_err(said)?,
                count,
            })
        })
        .collect()
}

/// The file the rows are written as, sorted so that a rewrite changes only what changed.
pub(crate) fn write(rows: &[Row]) -> String {
    let mut sorted = rows.to_vec();
    sorted.sort();
    let with_count = sorted.iter().any(|row| row.count.is_some());
    let mut file = header(with_count);
    file.push('\n');
    for row in &sorted {
        let _ = write!(
            file,
            "<{}>\t{}\t{}\t{}",
            row.body,
            escaped(&row.record),
            row.at.as_deref().map(escaped).unwrap_or_default(),
            row.value.as_ref().map(Value::to_string).unwrap_or_default()
        );
        if with_count {
            let _ = write!(
                file,
                "\t{}",
                row.count.map(|c| c.to_string()).unwrap_or_default()
            );
        }
        file.push('\n');
    }
    file
}

/// Rows the file wants and the conversion did not write, and rows it wrote and the file did
/// not want: a row written twice is two rows.
pub(crate) struct Difference {
    pub(crate) missing: Vec<Row>,
    pub(crate) extra: Vec<Row>,
}

pub(crate) fn difference(wanted: &[Row], got: &[Row]) -> Difference {
    let beyond = |these: &[Row], those: &[Row]| {
        let mut spare: BTreeMap<&Row, usize> = BTreeMap::new();
        for one in those {
            *spare.entry(one).or_default() += 1;
        }
        these
            .iter()
            .filter(|one| match spare.get_mut(one) {
                Some(count) if *count > 0 => {
                    *count -= 1;
                    false
                }
                _ => true,
            })
            .cloned()
            .collect::<Vec<Row>>()
    };
    Difference {
        missing: beyond(wanted, got),
        extra: beyond(got, wanted),
    }
}

impl Difference {
    pub(crate) fn is_empty(&self) -> bool {
        self.missing.is_empty() && self.extra.is_empty()
    }

    /// In the words of the rows themselves: for a missing row, what the output holds at its
    /// record and body; for a row both have, how many times each does.
    pub(crate) fn said(&self, wanted: &[Row], got: &[Row]) -> String {
        const SAID: usize = 3;
        let times = |rows: &[Row], row: &Row| rows.iter().filter(|one| *one == row).count();
        let mut said = Vec::new();
        for (lead, rows) in [("missing", &self.missing), ("extra", &self.extra)] {
            for row in rows.iter().take(SAID) {
                let mut line = format!("{lead} row {row}");
                let (listed, written) = (times(wanted, row), times(got, row));
                let _ = if listed > 0 && written > 0 {
                    write!(
                        line,
                        " (the rows list it {listed} time(s), the output writes it {written})"
                    )
                } else if lead == "missing" {
                    let beside: Vec<String> = got
                        .iter()
                        .filter(|one| one.body == row.body && one.record == row.record)
                        .map(|one| one.detail().unwrap_or_else(|| "nothing within".to_owned()))
                        .collect();
                    if beside.is_empty() {
                        write!(line, " (the output has nothing at that record and body)")
                    } else {
                        write!(
                            line,
                            " (the output has at that record and body: {})",
                            beside.join("; ")
                        )
                    }
                } else {
                    Ok(())
                };
                said.push(line);
            }
            if rows.len() > SAID {
                said.push(format!("and {} more {lead} row(s)", rows.len() - SAID));
            }
        }
        said.join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::{difference, parse, write, Row, Value};

    fn row(record: &str, at: Option<&str>, value: Option<&str>, count: Option<u64>) -> Row {
        Row {
            body: "urn:example:gap".to_owned(),
            record: record.to_owned(),
            at: at.map(str::to_owned),
            value: value.map(|text| Value::Plain(text.to_owned())),
            count,
        }
    }

    /// Running an adapter's test manifest · test(), TestOptions, TestReport
    mod running_an_adapter_s_test_manifest {
        use super::*;

        /// `test(adapter, vocabulary, options)`
        mod test {
            use super::*;

            /// Each file of the specification's table of rows files is read to its verdict: refused
            /// with the line its verdict names, or read as the rows it lists.
            // tests/finding-rows/ is a copy of fixtures/finding-rows/ in the-cascade-protocol/cascade-bridge-spec, the authority;
            // `holds_the_librarys_copy_of_the_table_byte_for_byte_to_the_specifications_folder` (bridge-cli's specification_vector.rs) fails when they differ.
            #[test]
            fn reads_each_rows_file_of_the_specifications_table_to_its_verdict() {
                use crate::fixtures::fixture;
                use serde_json::{json, Value as Json};

                let verdicts: Json =
                    serde_json::from_slice(&fixture("tests/finding-rows/verdicts.json"))
                        .expect("the verdicts");
                let verdicts = verdicts.as_object().expect("an object");
                let on_disk = crate::fixtures::fixture_names("tests/finding-rows");
                assert_eq!(
                    on_disk.len(),
                    verdicts.len() + 1,
                    "a file without a verdict"
                );
                let read_as = |row: &Row| {
                    let value = match &row.value {
                        None => Json::Null,
                        Some(Value::Plain(text)) => json!({ "plain": text }),
                        Some(Value::Typed(text, datatype)) => json!({ "typed": [text, datatype] }),
                        Some(Value::Language(text, tag)) => json!({ "language": [text, tag] }),
                        Some(Value::Iri(iri)) => json!({ "iri": iri }),
                    };
                    json!({
                        "body": row.body,
                        "record": row.record,
                        "at": row.at,
                        "value": value,
                        "count": row.count,
                    })
                };
                let mut wrong = Vec::new();
                for (name, verdict) in verdicts {
                    let bytes = fixture(&format!("tests/finding-rows/{name}"));
                    let read = String::from_utf8(bytes)
                        .map_err(|_| "is not UTF-8".to_owned())
                        .and_then(|text| parse(&text));
                    if let Some(line) = verdict.get("refused_at_line").and_then(Json::as_u64) {
                        let lead = format!("line {line}");
                        match read {
                            Err(said)
                                if said.strip_prefix(&lead).is_some_and(|rest| {
                                    !rest.starts_with(|c: char| c.is_ascii_digit())
                                }) => {}
                            other => wrong.push(format!(
                                "{name}: wanted a refusal at line {line}, got {other:?}"
                            )),
                        }
                    } else {
                        let wanted = verdict["reads_as"].clone();
                        match read {
                            Ok(rows)
                                if Json::Array(rows.iter().map(read_as).collect()) == wanted => {}
                            other => wrong.push(format!("{name}: wanted {wanted}, got {other:?}")),
                        }
                    }
                }
                assert!(
                    wrong.is_empty(),
                    "{} wrong:\n{}",
                    wrong.len(),
                    wrong.join("\n")
                );
            }

            #[test]
            fn reads_back_every_row_it_writes_whatever_the_characters_of_its_cells() {
                let rows = vec![
                    row("", None, None, None),
                    row(
                        "/a",
                        Some("b[1]"),
                        Some("a \"quoted\"\tvalue\nof \\ two lines\r"),
                        Some(3),
                    ),
                    row("/a", None, Some(""), None),
                    row("/ünï/😀", Some("x"), None, Some(2)),
                ];
                let mut sorted = rows.clone();
                sorted.sort();
                assert_eq!(parse(&write(&rows)).expect("the rows read back"), sorted);
            }

            #[test]
            fn reads_back_each_kind_of_value_as_the_term_it_is() {
                let all = [
                    Value::Plain("1234567893".to_owned()),
                    Value::Typed(
                        "1234567893".to_owned(),
                        "http://hl7.org/fhir/sid/us-npi".to_owned(),
                    ),
                    Value::Typed(
                        "tab\there \"quoted\" back\\slash".to_owned(),
                        "urn:ietf:rfc:3986".to_owned(),
                    ),
                    Value::Language("bonjour\n".to_owned(), "fr-ca".to_owned()),
                    Value::Iri("urn:example:somewhere".to_owned()),
                ];
                let rows: Vec<Row> = all
                    .iter()
                    .map(|value| Row {
                        value: Some(value.clone()),
                        ..row("/a", None, None, None)
                    })
                    .collect();
                let mut sorted = rows.clone();
                sorted.sort();
                let written = write(&rows);
                assert_eq!(
                    parse(&written).expect("the rows read back"),
                    sorted,
                    "{written}"
                );
                assert!(
                    written.contains("\t\"1234567893\"^^<http://hl7.org/fhir/sid/us-npi>\n"),
                    "{written}"
                );
                assert!(
                    written.contains(
                        "\"tab\\there \\\"quoted\\\" back\\\\slash\"^^<urn:ietf:rfc:3986>"
                    ),
                    "{written}"
                );
            }

            #[test]
            fn writes_a_count_column_only_where_a_row_has_a_count() {
                let plain = write(&[row("/a", None, None, None)]);
                assert_eq!(
                    plain,
                    "?body\t?record\t?at\t?value\n<urn:example:gap>\t\"/a\"\t\t\n"
                );
                let counted = write(&[row("/a", None, None, Some(2))]);
                assert!(
                    counted.starts_with("?body\t?record\t?at\t?value\t?count\n"),
                    "{counted}"
                );
            }

            #[test]
            fn reads_a_value_that_is_empty_apart_from_none() {
                let rows =
                    parse("?body\t?record\t?at\t?value\n<urn:example:gap>\t\"/a\"\t\t\"\"\n")
                        .expect("one row");
                assert_eq!(rows, [row("/a", None, Some(""), None)]);
            }

            #[test]
            fn names_the_line_and_the_cell_it_cannot_read() {
                let header = "?body\t?record\t?at\t?value\n";
                for (written, said) in [
                    ("", "line 1"),
                    ("?body\t?record\t?at\n", "line 1"),
                    ("?body\t?record\t?at\t?value\t?count\t?more\n", "line 1"),
                    (
                        &format!("{header}<urn:example:gap>\t\"/a\"\t\n") as &str,
                        "line 2 has 3 cell(s)",
                    ),
                    (
                        &format!("{header}urn:example:gap\t\"/a\"\t\t\n"),
                        "line 2: \"urn:example:gap\" is not an IRI",
                    ),
                    (
                        &format!("{header}<urn:example:gap>\t/a\t\t\n"),
                        "line 2: \"/a\" is not a quoted string",
                    ),
                    (
                        &format!("{header}<urn:example:gap>\t\"/a\"\t\t\"a\\q\"\n"),
                        "holds the escape \\q",
                    ),
                    (
                        &format!("{header}<urn:example:gap>\t\"/a\"\t\t\"a\"b\"\n"),
                        "holds a quote",
                    ),
                    (
                        &format!("{header}<urn:example:gap>\t\"/a\"\t\t\n\n"),
                        "line 3 has 1 cell(s)",
                    ),
                    (
                        &format!("{header}<urn:example:gap>\t\"/a\"\t\t\"a\"^^urn:x\n"),
                        "after its string, where a datatype is ^^<iri>",
                    ),
                    (
                        &format!("{header}<urn:example:gap>\t\"/a\"\t\t\"a\"@\n"),
                        "only ^^<datatype> or @language may follow",
                    ),
                    (
                        &format!("{header}<urn:example:gap>\t\"/a\"\t\t6\n"),
                        "line 2: \"6\" is not a quoted string",
                    ),
                    (
                        "?body\t?record\t?at\t?value\t?count\n<urn:example:gap>\t\"/a\"\t\t\t0\n",
                        "line 2: \"0\" is no count",
                    ),
                ] {
                    let refused = parse(written).expect_err(written);
                    assert!(refused.contains(said), "{written:?}: {refused}");
                }
            }

            #[test]
            fn refuses_when_the_file_is_read_what_cannot_be_a_term_naming_its_line() {
                let header = "?body\t?record\t?at\t?value\n";
                for (written, said) in [
                    (
                        format!("{header}<urn:example:gap>\t\"\\u+041\"\t\t\n"),
                        "line 2: ",
                    ),
                    (
                        format!("{header}<urn:example:gap>\t\"/a\"\t\t\"\\U+0000041\"\n"),
                        "line 2: ",
                    ),
                    (
                        format!("{header}<urn:example:gap>\t\"/a\"\t\t\"b\"@abcdefghi\n"),
                        "line 2: ",
                    ),
                    (
                        format!("{header}<urn:example:gap>\t\"/a\"\t\t\"b\"@en-a\n"),
                        "line 2: ",
                    ),
                    (
                        format!("{header}<urn:example:gap>\t\"/a\"\t\t\"1\"^^<int>\n"),
                        "line 2: ",
                    ),
                    (
                        "?body\t?record\t?at\t?value\t?count\n<urn:example:gap>\t\"/a\"\t\t\t18446744073709551616\n"
                            .to_owned(),
                        "line 2: \"18446744073709551616\" is no count",
                    ),
                ] {
                    let refused = parse(&written).expect_err(&written);
                    assert!(refused.contains(said), "{written:?}: {refused}");
                }
            }

            #[test]
            fn reads_a_unicode_escape_of_hex_digits_a_well_formed_tag_and_an_absolute_datatype() {
                let rows = parse(
                    "?body\t?record\t?at\t?value\n<urn:example:gap>\t\"\\u0041\"\t\t\"b\"@en-GB\n<urn:example:gap>\t\"/a\"\t\t\"1\"^^<urn:x:int>\n",
                )
                .expect("two rows");
                assert_eq!(rows[0].record, "A");
                assert_eq!(
                    rows[0].value,
                    Some(Value::Language("b".to_owned(), "en-gb".to_owned()))
                );
                assert_eq!(
                    rows[1].value,
                    Some(Value::Typed("1".to_owned(), "urn:x:int".to_owned()))
                );
            }

            #[test]
            fn counts_a_row_written_twice_and_listed_once_as_one_extra() {
                let once = [row("/a", None, None, None)];
                let twice = [row("/a", None, None, None), row("/a", None, None, None)];
                assert_eq!(difference(&once, &twice).extra, once);
                assert!(difference(&once, &twice).missing.is_empty());
                assert_eq!(difference(&twice, &once).missing, once);
                assert!(difference(&twice, &twice).is_empty());
            }
        }
    }
}
