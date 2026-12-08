//! The FHIR R4 adapter: its tables, which resources of a Bundle are records, and the rules FHIR
//! alone needs.

mod rules;

use cascade_convert::{record_name, Adapter, CodeSystems, Held, Index, Record, Table};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

const PREFIXES: [(&str, &str); 4] = [
    ("cascade", "https://ns.cascadeprotocol.org/cascade#"),
    ("pav", "http://purl.org/pav/"),
    ("prov", "http://www.w3.org/ns/prov#"),
    ("fhirr4", GAPS),
];
const GAPS: &str = "https://ns.cascadeprotocol.org/adapter/fhir-r4/v1-draft#";
pub(crate) const FROM_DOCUMENT: &str =
    "https://ns.cascadeprotocol.org/cascade#RecordFromDocumentNamingRule";
const CONTAINED: &str = "https://ns.cascadeprotocol.org/cascade#ContainedRecordNamingRule";

pub struct FhirR4 {
    tables: Vec<Table>,
    codes: CodeSystems,
    /// The table of each `resourceType` one is from.
    kinds: HashMap<String, usize>,
}

/// A rule by its name: one of the adapter's own, else a shared one.
pub fn rule(name: &str) -> Option<cascade_convert::Make> {
    rules::named(name).or_else(|| cascade_convert::rules::shared(name))
}

impl FhirR4 {
    /// Reads the adapter from a folder: its code systems, and one table per kind of record.
    pub fn load(folder: &Path) -> Result<Self, String> {
        let read = |path: &Path| {
            std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
        };
        let codes = CodeSystems::from_turtle(
            &read(&folder.join("code-systems.ttl"))?,
            &format!("{GAPS}codeSystems"),
            &format!("{GAPS}absentReasonCodes"),
        )?;
        let mut files: Vec<_> = std::fs::read_dir(folder)
            .map_err(|error| format!("{}: {error}", folder.display()))?
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| path.extension().is_some_and(|ending| ending == "yaml"))
            .collect();
        files.sort();
        let files: Vec<String> = files
            .iter()
            .map(|file| read(file))
            .collect::<Result<_, _>>()?;
        let tables = Table::load(&files, &PREFIXES, &rule)?;
        let kinds = tables
            .iter()
            .enumerate()
            .filter_map(|(place, table)| Some((table.resource_type.clone()?, place)))
            .collect();
        Ok(FhirR4 {
            tables,
            codes,
            kinds,
        })
    }
}

fn text<'d>(of: &'d Value, name: &str) -> Option<&'d str> {
    of.get(name).and_then(Value::as_str)
}

impl Adapter for FhirR4 {
    fn accepts(&self, document: &Value) -> bool {
        text(document, "resourceType") == Some("Bundle")
    }

    /// Each Bundle entry's resource of a kind a table is from, and each such resource it contains.
    /// A record is named by where it stands in the document; a contained one that has an id, by
    /// its container's name and source version.
    fn records<'d>(&self, document: &'d Value, named: &str) -> (Vec<Record<'d>>, Index<'d>) {
        let mut index = Index::default();
        let mut records = Vec::new();
        let entries = match document.get("entry") {
            Some(Value::Array(entries)) => entries.as_slice(),
            _ => &[],
        };
        for (place, entry) in entries.iter().enumerate() {
            let Some(resource) = entry.get("resource") else {
                continue;
            };
            let Some(resource_type) = text(resource, "resourceType") else {
                continue;
            };
            let selector = format!("/entry/{place}");
            index.hold(Held {
                selector: selector.clone(),
                resource_type,
                id: text(resource, "id"),
                url: text(entry, "fullUrl"),
            });
            let name = || record_name(FROM_DOCUMENT, &[named, &selector]);
            if let Some(Value::Array(contained)) = resource.get("contained") {
                for (inside, held) in contained.iter().enumerate() {
                    let Some(table) =
                        text(held, "resourceType").and_then(|stated| self.kinds.get(stated))
                    else {
                        continue;
                    };
                    let step = format!("/resource/contained/{inside}");
                    let meta = resource.get("meta");
                    let version = meta
                        .and_then(|meta| text(meta, "versionId"))
                        .filter(|version| !version.is_empty())
                        .or_else(|| meta.and_then(|meta| text(meta, "lastUpdated")))
                        .unwrap_or_default();
                    records.push(Record {
                        table: *table,
                        name: match text(held, "id") {
                            Some(id) => record_name(CONTAINED, &[&name(), version, id]),
                            None => {
                                record_name(FROM_DOCUMENT, &[named, &format!("{selector}{step}")])
                            }
                        },
                        selector: selector.clone(),
                        step,
                        envelope: entry,
                        resource: held,
                    });
                }
            }
            if let Some(table) = self.kinds.get(resource_type) {
                records.push(Record {
                    table: *table,
                    name: name(),
                    selector: selector.clone(),
                    step: "/resource".to_owned(),
                    envelope: entry,
                    resource,
                });
            }
        }
        (records, index)
    }

    fn tables(&self) -> &[Table] {
        &self.tables
    }

    fn codes(&self) -> &CodeSystems {
        &self.codes
    }
}
