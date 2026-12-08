//! An XML document as the tree the rows walk, and a place in that tree as XPath.
//!
//! An element is an object. Each attribute is a member `@name` holding its value. Each name of
//! child element is a member holding the list of the children of that name, in document order.
//! The text directly inside an element, where any of it is not white space, is the member
//! `#text`, as written. The tree's top holds the document element, in a list of one, under its
//! name.
//!
//! A name is written as the adapter's namespaces say: bare in the namespace whose prefix is
//! empty and where it has none, `prefix:name` in another the adapter lists, and `{uri}name` in
//! one it does not.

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

fn element(node: roxmltree::Node, namespaces: &Namespaces) -> Value {
    let mut made = Map::new();
    for attribute in node.attributes() {
        let name = named(attribute.namespace(), attribute.name(), namespaces);
        made.insert(format!("@{name}"), attribute.value().into());
    }
    let mut text = String::new();
    for child in node.children() {
        if child.is_element() {
            let tag = child.tag_name();
            let name = named(tag.namespace(), tag.name(), namespaces);
            let children = made.entry(name).or_insert_with(|| Value::Array(Vec::new()));
            if let Value::Array(children) = children {
                children.push(element(child, namespaces));
            }
        } else if let Some(written) = child.text().filter(|_| child.is_text()) {
            text.push_str(written);
        }
    }
    if text.contains(|character: char| !character.is_whitespace()) {
        made.insert("#text".to_owned(), text.into());
    }
    Value::Object(made)
}

/// Reads an XML document. One with a document type declaration is refused.
pub fn parse(bytes: &[u8], namespaces: &Namespaces) -> Result<Value, String> {
    let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
    let document = roxmltree::Document::parse(text).map_err(|error| error.to_string())?;
    let root = document.root_element();
    let name = named(
        root.tag_name().namespace(),
        root.tag_name().name(),
        namespaces,
    );
    let mut top = Map::new();
    top.insert(name, Value::Array(vec![element(root, namespaces)]));
    Ok(Value::Object(top))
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
pub fn xpath_within(pointer: &str, namespaces: &Namespaces) -> String {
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
/// text.
pub fn slashed(path: &str) -> String {
    let mut json = String::from("$");
    for step in path.split('/').filter(|step| !step.is_empty()) {
        if step == "text()" {
            json.push_str("['#text']");
        } else if step.starts_with('@') {
            json.push_str(&format!("['{step}']"));
        } else {
            json.push_str(&format!("['{step}'][*]"));
        }
    }
    json
}
