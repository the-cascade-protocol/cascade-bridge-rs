use super::json_types::{Defined, SchemaTypes};
use crate::error::Result;
use crate::validate::xsd::Xsd;
use std::collections::HashMap;
use std::convert::Infallible;
use xsd_schema::compiler::AuthoredKind;
use xsd_schema::parser::frames::AttributeUseKind;
use xsd_schema::validation::{
    AttributeView, ElementStartView, EndElementInfo, SchemaInfo, ValidationEventHandler,
};
use xsd_schema::{inspect_content_model, ComplexTypeKey, SchemaSet, TypeKey};

const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";
const XML: &str = "http://www.w3.org/XML/1998/namespace";
const XS: &str = "http://www.w3.org/2001/XMLSchema";

/// The one attribute of the `xsi:` namespace that is a field: every element may state its type.
pub(crate) const XSI_TYPE: &str = "@xsi:type";

/// An element of a document as a validation run found it: its step, the name of its schema type,
/// each attribute that is a field with its value, and its child elements, all in document order.
pub(crate) struct Element {
    pub(crate) step: String,
    pub(crate) of: Option<String>,
    pub(crate) attributes: Vec<(String, String)>,
    pub(crate) children: Vec<Element>,
}

impl Element {
    pub(crate) fn holds_one_untyped(&self) -> bool {
        self.of.is_none() || self.children.iter().any(Element::holds_one_untyped)
    }

    /// Types each element the run left untyped (one the schema's content model rejected, and each
    /// inside it) by its `xsi:type`, else by the type its parent's type gives its step.
    pub(crate) fn type_untyped(&mut self, types: &SchemaTypes, parent: Option<&str>) {
        if self.of.is_none() {
            let stated = self.attributes.iter().find(|(step, _)| step == XSI_TYPE);
            self.of = match stated {
                Some((_, of)) => Some(of.rsplit(':').next().unwrap_or(of).to_owned()),
                None => parent
                    .and_then(|parent| types.member(parent, &self.step))
                    .map(str::to_owned),
            };
        }
        for child in &mut self.children {
            child.type_untyped(types, self.of.as_deref());
        }
    }
}

/// An element in the schema's target namespace is its local name, one in another the prefix the
/// schema binds to that namespace (else the document's), then its local name.
fn step(xsd: &Xsd, namespace: &str, prefix: &str, local: &str) -> String {
    let target = xsd.target.as_deref().unwrap_or_default();
    if namespace == target {
        return local.to_owned();
    }
    let prefix = match namespace {
        XML => "xml",
        _ => xsd.prefixes.get(namespace).map_or(prefix, String::as_str),
    };
    match prefix {
        "" => local.to_owned(),
        prefix => format!("{prefix}:{local}"),
    }
}

fn type_name(set: &SchemaSet, key: TypeKey) -> Option<String> {
    let name = match key {
        TypeKey::Complex(key) => set.arenas.complex_types.get(key)?.name,
        TypeKey::Simple(key) => set.arenas.simple_types.get(key)?.name,
    };
    name.map(|name| set.name_table.resolve(name))
}

struct Typing<'x> {
    xsd: &'x Xsd,
    open: Vec<Element>,
    root: Option<Element>,
}

impl ValidationEventHandler for Typing<'_> {
    type Error = Infallible;

    fn after_element(
        &mut self,
        view: ElementStartView<'_>,
        info: &SchemaInfo,
    ) -> std::result::Result<(), Infallible> {
        let set = self.xsd.set();
        let of = info
            .schema_type
            .filter(|key| !set.is_any_type(*key))
            .map(|key| type_name(set, key).unwrap_or_else(|| view.local_name.to_owned()));
        self.open.push(Element {
            step: step(self.xsd, view.namespace_uri, view.prefix, view.local_name),
            of,
            attributes: Vec::new(),
            children: Vec::new(),
        });
        Ok(())
    }

    fn after_attribute(
        &mut self,
        view: AttributeView<'_>,
        _info: &SchemaInfo,
    ) -> std::result::Result<(), Infallible> {
        let field = match view.namespace_uri {
            XSI if view.local_name == "type" => XSI_TYPE.to_owned(),
            XSI => return Ok(()),
            "" => format!("@{}", view.local_name),
            namespace => format!(
                "@{}",
                step(self.xsd, namespace, view.prefix, view.local_name)
            ),
        };
        if let Some(element) = self.open.last_mut() {
            element.attributes.push((field, view.value.to_owned()));
        }
        Ok(())
    }

    fn after_end_element(
        &mut self,
        _info: &EndElementInfo,
        _depth: usize,
    ) -> std::result::Result<(), Infallible> {
        if let Some(element) = self.open.pop() {
            match self.open.last_mut() {
                Some(parent) => parent.children.push(element),
                None => self.root = Some(element),
            }
        }
        Ok(())
    }
}

/// The document's root element, each element typed as a validation run against `xsd` found it.
pub(crate) fn typed(xsd: &Xsd, xml: &str) -> Result<Option<Element>> {
    let mut typing = Typing {
        xsd,
        open: Vec::new(),
        root: None,
    };
    xsd.typing(xml, &mut typing)?;
    Ok(typing.root)
}

/// `{namespace}local`, `xs:local` or `local`, as the schema library writes a name.
fn expanded(name: &str) -> (&str, &str) {
    if let Some(local) = name.strip_prefix("xs:") {
        return (XS, local);
    }
    name.strip_prefix('{')
        .and_then(|rest| rest.split_once('}'))
        .unwrap_or(("", name))
}

/// Each named complex type of the compiled schema, with its child elements and attributes and the
/// type of each, read from its content model with no document.
pub(crate) fn types(xsd: &Xsd) -> SchemaTypes {
    let set = xsd.set();
    let mut types = HashMap::new();
    for (key, data) in set.arenas.complex_types.iter() {
        let Some(name) = data.name else { continue };
        let namespace = data
            .target_namespace
            .map(|namespace| set.name_table.resolve(namespace));
        if namespace.as_deref() == Some(XS) {
            continue;
        }
        let mut defined = Defined::default();
        if let Ok(report) = inspect_content_model(set, key) {
            for section in &report.authored.sections {
                let mut nodes: Vec<_> = section.root.iter().collect();
                while let Some(node) = nodes.pop() {
                    if let AuthoredKind::Element(term) = &node.kind {
                        let (namespace, local) = expanded(&term.name);
                        let of = term
                            .type_name
                            .as_deref()
                            .map(|of| expanded(of).1.to_owned());
                        let step = step(xsd, namespace, "", local);
                        if !defined.members.iter().any(|(named, _)| *named == step) {
                            defined.members.push((step, of));
                        }
                    }
                    nodes.extend(node.children.iter().rev());
                }
            }
        }
        attributes(set, xsd, key, &mut defined);
        defined.members.push((XSI_TYPE.to_owned(), None));
        defined.base = data
            .resolved_base_type
            .and_then(|base| type_name(set, base));
        types.entry(set.name_table.resolve(name)).or_insert(defined);
    }
    SchemaTypes::named(types)
}

/// The attributes of a complex type, its attribute groups' and its base types', each once.
fn attributes(set: &SchemaSet, xsd: &Xsd, key: ComplexTypeKey, into: &mut Defined) {
    let mut at = Some(key);
    while let Some(key) = at {
        let Some(data) = set.arenas.complex_types.get(key) else {
            return;
        };
        let mut uses: Vec<_> = data
            .attributes
            .iter()
            .zip(
                data.resolved_attributes
                    .iter()
                    .map(Some)
                    .chain(std::iter::repeat(None)),
            )
            .collect();
        let mut groups = data.resolved_attribute_groups.clone();
        let mut seen = Vec::new();
        while let Some(group) = groups.pop() {
            if seen.contains(&group) {
                continue;
            }
            seen.push(group);
            let Some(data) = set.arenas.attribute_groups.get(group) else {
                continue;
            };
            uses.extend(
                data.attributes.iter().zip(
                    data.resolved_attributes
                        .iter()
                        .map(Some)
                        .chain(std::iter::repeat(None)),
                ),
            );
            groups.extend(data.resolved_attribute_groups.iter().copied());
        }
        for (used, resolved) in uses {
            if used.use_kind == AttributeUseKind::Prohibited {
                continue;
            }
            let declared = resolved
                .and_then(|resolved| resolved.resolved_ref)
                .and_then(|key| set.arenas.attributes.get(key));
            let (name, namespace) = match (used.attribute.name, used.attribute.ref_name.is_none()) {
                (Some(name), true) => (name, used.attribute.target_namespace),
                _ => match declared
                    .and_then(|declared| Some((declared.name?, declared.target_namespace)))
                {
                    Some(named) => named,
                    None => continue,
                },
            };
            let namespace = namespace.map(|namespace| set.name_table.resolve(namespace));
            let local = set.name_table.resolve(name);
            let field = match namespace.as_deref() {
                None | Some("") => format!("@{local}"),
                Some(namespace) => format!("@{}", step(xsd, namespace, "", &local)),
            };
            let of = resolved
                .and_then(|resolved| resolved.resolved_type)
                .or_else(|| declared.and_then(|declared| declared.resolved_type))
                .and_then(|key| type_name(set, key));
            if !into.members.iter().any(|(named, _)| *named == field) {
                into.members.push((field, of));
            }
        }
        at = match data.resolved_base_type {
            Some(TypeKey::Complex(base)) if base != set.any_type_key() => Some(base),
            _ => None,
        };
    }
}
