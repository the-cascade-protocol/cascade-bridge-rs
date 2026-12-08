//! An XML document as the tree the rows walk, and a place in that tree as XPath.
//!
//! An element is an object. Each attribute is a member `@name` holding its value. Each name of
//! child element is a member holding the list of the children of that name, in document order.
//! The text directly inside an element, where any of it is not white space, is the member
//! `#text`, as written. The tree's top holds the document element, in a list of one, under its
//! name.
//!
//! The tree keeps no order between an element's text and its children of different names. An
//! element the adapter names as prose, and each element inside one, holds that order too, as the
//! member `#runs`: what the element holds, in document order, each run of text as written, white
//! space alone included, and each child as its name and its place among the children of that
//! name.
//!
//! A name is written as the adapter's namespaces say: bare in the namespace whose prefix is
//! empty and where it has none, `prefix:name` in another the adapter lists, and `{uri}name` in
//! one it does not.

use crate::rules::SPACE;
use serde_json::{Map, Value};

/// A namespace of the source and the prefix its names are written with: `""` for none.
pub type Namespaces = [(&'static str, &'static str)];

fn named(uri: Option<&str>, local: &str, namespaces: &Namespaces) -> String {
    let Some(uri) = uri else {
        return local.to_owned();
    };
    match namespaces.iter().find(|(listed, _)| *listed == uri) {
        Some((_, "")) => local.to_owned(),
        Some((_, prefix)) => format!("{prefix}:{local}"),
        None => format!("{{{uri}}}{local}"),
    }
}

fn element(
    node: roxmltree::Node,
    namespaces: &Namespaces,
    prose: &[&str],
    in_prose: bool,
) -> Value {
    let mut made = Map::new();
    let mut runs = Vec::new();
    for attribute in node.attributes() {
        let name = named(attribute.namespace(), attribute.name(), namespaces);
        made.insert(format!("@{name}"), attribute.value().into());
    }
    let mut text = String::new();
    for child in node.children() {
        if child.is_element() {
            let tag = child.tag_name();
            let name = named(tag.namespace(), tag.name(), namespaces);
            let child_in_prose = in_prose || prose.contains(&name.as_str());
            let children = made
                .entry(name.clone())
                .or_insert_with(|| Value::Array(Vec::new()));
            if let Value::Array(children) = children {
                if in_prose {
                    runs.push(Value::Array(vec![name.into(), children.len().into()]));
                }
                children.push(element(child, namespaces, prose, child_in_prose));
            }
        } else if let Some(written) = child.text().filter(|_| child.is_text()) {
            text.push_str(written);
            if in_prose {
                runs.push(written.into());
            }
        }
    }
    if !runs.is_empty() {
        made.insert("#runs".to_owned(), Value::Array(runs));
    }
    if text.contains(|character: char| !character.is_whitespace()) {
        made.insert("#text".to_owned(), text.into());
    }
    Value::Object(made)
}

/// Reads an XML document, `prose` the names of the elements that keep the order of what they
/// hold. One with a document type declaration is refused.
pub fn parse(bytes: &[u8], namespaces: &Namespaces, prose: &[&str]) -> Result<Value, String> {
    let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
    let document = roxmltree::Document::parse(text).map_err(|error| error.to_string())?;
    let root = document.root_element();
    let name = named(
        root.tag_name().namespace(),
        root.tag_name().name(),
        namespaces,
    );
    let mut top = Map::new();
    let in_prose = prose.contains(&name.as_str());
    top.insert(
        name,
        Value::Array(vec![element(root, namespaces, prose, in_prose)]),
    );
    Ok(Value::Object(top))
}

/// All the text inside an element of prose, in document order, as lines: a new line at each
/// start and end tag of an element `breaks` names, each line's runs of white space one space
/// and its edges trimmed, and no line left empty. An element that keeps no order gives its own
/// text as one line.
pub fn lines(element: &Value, breaks: &[&str]) -> String {
    fn walk(element: &Value, breaks: &[&str], text: &mut String, cuts: &mut Vec<usize>) {
        let Some(Value::Array(runs)) = element.get("#runs") else {
            text.push_str(element.get("#text").and_then(Value::as_str).unwrap_or(""));
            return;
        };
        for run in runs {
            match run {
                Value::String(written) => text.push_str(written),
                Value::Array(child) => {
                    let name = child.first().and_then(Value::as_str).unwrap_or("");
                    let place = child.get(1).and_then(Value::as_u64).unwrap_or(0) as usize;
                    let Some(held) = element.get(name).and_then(|list| list.get(place)) else {
                        continue;
                    };
                    let breaking = breaks.contains(&name);
                    if breaking {
                        cuts.push(text.len());
                    }
                    walk(held, breaks, text, cuts);
                    if breaking {
                        cuts.push(text.len());
                    }
                }
                _ => {}
            }
        }
    }
    let (mut text, mut cuts) = (String::new(), Vec::new());
    walk(element, breaks, &mut text, &mut cuts);
    cuts.push(text.len());
    let mut lines = String::new();
    let mut start = 0;
    for end in cuts {
        let mut words = text[start..end]
            .split(SPACE)
            .filter(|word| !word.is_empty());
        if let Some(first) = words.next() {
            if !lines.is_empty() {
                lines.push('\n');
            }
            lines.push_str(first);
            for word in words {
                lines.push(' ');
                lines.push_str(word);
            }
        }
        start = end;
    }
    lines
}

/// The runs of text directly inside an element, in document order: of an element of prose,
/// each run as written; of another, its text as one run.
pub fn runs(element: &Value) -> Vec<&str> {
    match element.get("#runs") {
        Some(Value::Array(runs)) => runs.iter().filter_map(Value::as_str).collect(),
        _ => element
            .get("#text")
            .and_then(Value::as_str)
            .into_iter()
            .collect(),
    }
}

/// A name of the tree as an XPath name test: its local name and its namespace.
fn name_test(name: &str, namespaces: &Namespaces) -> String {
    let (uri, local) =
        if let Some((uri, local)) = name.strip_prefix('{').and_then(|rest| rest.split_once('}')) {
            (uri, local)
        } else if let Some((prefix, local)) = name.split_once(':') {
            let uri = namespaces
                .iter()
                .find(|(_, listed)| *listed == prefix)
                .map_or("", |(uri, _)| *uri);
            (uri, local)
        } else {
            let uri = namespaces
                .iter()
                .find(|(_, prefix)| prefix.is_empty())
                .map_or("", |(uri, _)| *uri);
            (uri, name)
        };
    format!("*[local-name()='{local}' and namespace-uri()='{uri}']")
}

/// A JSON Pointer into the tree, from its top, as XPath 1.0: each element step by its local name,
/// its namespace and its place, from one, among its siblings of that name, the document element
/// with no place: `/*[local-name()='ClinicalDocument' and namespace-uri()='urn:hl7-org:v3']
/// /*[local-name()='id' and namespace-uri()='urn:hl7-org:v3'][1]/@root`. An attribute with no
/// namespace is `@name`, and an element's text `text()`. The pointer of the tree's top is the
/// empty path.
pub fn xpath(pointer: &str, namespaces: &Namespaces) -> String {
    steps(pointer, namespaces, true)
}

/// A JSON Pointer from one element of the tree to a place inside it, as XPath from that element:
/// `xpath`'s steps, every one with its place, and no slash before the first.
pub(crate) fn xpath_within(pointer: &str, namespaces: &Namespaces) -> String {
    let path = steps(pointer, namespaces, false);
    path.strip_prefix('/').unwrap_or(&path).to_owned()
}

fn steps(pointer: &str, namespaces: &Namespaces, from_top: bool) -> String {
    let mut path = String::new();
    let mut steps = pointer.split('/').skip(1);
    while let Some(step) = steps.next() {
        let step = step.replace("~1", "/").replace("~0", "~");
        let is_document_element = from_top && path.is_empty();
        path.push('/');
        if step == "#text" {
            path.push_str("text()");
        } else if let Some(attribute) = step.strip_prefix('@') {
            if attribute.contains([':', '{']) {
                path.push('@');
                path.push_str(&name_test(attribute, namespaces));
            } else {
                path.push_str(&step);
            }
        } else {
            let place: usize = steps.next().and_then(|at| at.parse().ok()).unwrap_or(0);
            path.push_str(&name_test(&step, namespaces));
            if !is_document_element {
                path.push_str(&format!("[{}]", place + 1));
            }
        }
    }
    path
}

/// A path written with slashes as the JSONPath it stands for: `patient/birthTime/@value` is
/// every `birthTime` of every `patient`, and its `value` attribute; `text()` is an element's
/// text. A name followed by `[]` is the children of that name together, as one list, for a rule
/// that reads them as one: `value[]`. A name followed by a condition in brackets is the children
/// of that name that have the value at the condition's path: `observation[templateId/@root=1.2.3]`
/// is every `observation` with a `templateId` whose `root` is `1.2.3`.
pub(crate) fn slashed(path: &str) -> String {
    let mut json = String::from("$");
    for step in steps_of(path) {
        if step == "text()" {
            json.push_str("['#text']");
        } else if let Some(together) = step.strip_suffix("[]") {
            json.push_str(&format!("['{together}']"));
        } else if step.starts_with('@') {
            json.push_str(&format!("['{step}']"));
        } else if let Some((name, condition)) =
            step.strip_suffix(']').and_then(|step| step.split_once('['))
        {
            let (within, value) = condition.split_once('=').unwrap_or((condition, ""));
            json.push_str(&format!("['{name}'][?{}]", held(within, value)));
        } else {
            json.push_str(&format!("['{step}'][*]"));
        }
    }
    json
}

/// The steps of a path written with slashes: a slash inside brackets is part of its step.
fn steps_of(path: &str) -> Vec<&str> {
    let mut steps = Vec::new();
    let (mut depth, mut start) = (0, 0);
    for (at, character) in path.char_indices() {
        match character {
            '[' => depth += 1,
            ']' => depth -= 1,
            '/' if depth == 0 => {
                steps.push(&path[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    steps.push(&path[start..]);
    steps.retain(|step| !step.is_empty());
    steps
}

/// A JSONPath test that an element has `value` at a path of names within it, the last an
/// attribute or `text()`.
fn held(within: &str, value: &str) -> String {
    match within.split_once('/') {
        Some((name, rest)) => format!("@['{name}'][?{}]", held(rest, value)),
        None => {
            let member = if within == "text()" { "#text" } else { within };
            format!("@['{member}']=='{value}'")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMESPACES: &Namespaces = &[("urn:hl7-org:v3", ""), ("urn:hl7-org:sdtc", "sdtc")];

    #[test]
    fn a_place_within_an_element_has_no_slash_first_and_every_step_its_position() {
        assert_eq!(xpath_within("", NAMESPACES), "");
        assert_eq!(
            xpath_within("/sdtc:deceasedInd/0/#text", NAMESPACES),
            "*[local-name()='deceasedInd' and namespace-uri()='urn:hl7-org:sdtc'][1]/text()"
        );
    }

    #[test]
    fn a_path_written_with_slashes_reaches_every_element_of_each_name() {
        assert_eq!(
            slashed("patient/sdtc:deceasedInd/@value"),
            "$['patient'][*]['sdtc:deceasedInd'][*]['@value']"
        );
        assert_eq!(slashed("name/text()"), "$['name'][*]['#text']");
    }

    #[test]
    fn a_name_with_a_condition_is_its_children_that_have_the_value_at_the_conditions_path() {
        assert_eq!(
            slashed("observation[templateId/@root=1.2.3]/value/@code"),
            "$['observation'][?@['templateId'][?@['@root']=='1.2.3']]['value'][*]['@code']"
        );
        assert_eq!(
            slashed("code[@codeSystem=1.2]/@code"),
            "$['code'][?@['@codeSystem']=='1.2']['@code']"
        );
    }

    #[test]
    fn a_name_followed_by_brackets_is_its_children_together_as_one_list() {
        assert_eq!(slashed("code[]"), "$['code']");
        assert_eq!(
            slashed("component/observation[]"),
            "$['component'][*]['observation']"
        );
    }
}
