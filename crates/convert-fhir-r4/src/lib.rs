//! The FHIR R4 adapter: its tables, which resources of a Bundle are records, and the rules FHIR
//! alone needs.

mod observation;
mod rules;

use cascade_convert::{notations, record_name, Adapter, CodeSystems, Held, Index, Record, Table};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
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
    /// The table of each `resourceType`, and of each kind the adapter tells apart within one.
    kinds: HashMap<(String, Option<String>), usize>,
}

/// A rule by its name: one of the adapter's own, else a shared one.
pub fn rule(name: &str) -> Option<cascade_convert::Make> {
    rules::named(name).or_else(|| cascade_convert::rules::shared(name))
}

impl FhirR4 {
    /// Reads the adapter from a folder: every `.yaml` and `.ttl` file in it.
    pub fn load(folder: &Path) -> Result<Self, String> {
        let mut files = BTreeMap::new();
        let listed =
            std::fs::read_dir(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        for path in listed.filter_map(|entry| Some(entry.ok()?.path())) {
            let ending = path.extension().and_then(|ending| ending.to_str());
            let name = path.file_name().and_then(|name| name.to_str());
            if let (Some("yaml" | "ttl"), Some(name)) = (ending, name) {
                let text = std::fs::read_to_string(&path)
                    .map_err(|error| format!("{}: {error}", path.display()))?;
                files.insert(name.to_owned(), text);
            }
        }
        Self::from_files(&files)
    }

    /// Makes the adapter from its files by name: `code-systems.ttl`, `vital-signs.ttl`, and one
    /// `.yaml` table per kind of record.
    pub fn from_files(files: &BTreeMap<String, String>) -> Result<Self, String> {
        let read = |name: &str| {
            files
                .get(name)
                .ok_or_else(|| format!("the adapter has no {name}"))
        };
        let mut codes = CodeSystems::from_turtle(
            read("code-systems.ttl")?,
            &format!("{GAPS}codeSystems"),
            &format!("{GAPS}absentReasonCodes"),
        )?;
        codes.list(
            observation::VITAL_SIGNS,
            notations(read("vital-signs.ttl")?, &format!("{GAPS}vitalSigns"))?,
        );
        let files: Vec<String> = files
            .iter()
            .filter(|(name, _)| name.ends_with(".yaml"))
            .map(|(_, text)| text.clone())
            .collect();
        let tables = Table::load(&files, &PREFIXES, &rule)?;
        let kinds = tables
            .iter()
            .enumerate()
            .filter_map(|(place, table)| {
                Some(((table.resource_type.clone()?, table.when.clone()), place))
            })
            .collect();
        Ok(FhirR4 {
            tables,
            codes,
            kinds,
        })
    }

    /// The table of a resource's kind. An Observation is one of several kinds.
    fn table_of(&self, resource: &Value, not_built: &mut BTreeMap<String, usize>) -> Option<usize> {
        let resource_type = text(resource, "resourceType")?;
        let when = match resource_type {
            "Observation" => match observation::kind(resource, &self.codes) {
                Some(kind) => Some(kind.to_owned()),
                None => {
                    *not_built
                        .entry("a genomics Observation".to_owned())
                        .or_default() += 1;
                    return None;
                }
            },
            _ => None,
        };
        self.kinds.get(&(resource_type.to_owned(), when)).copied()
    }

    /// A kind that is no record needs no name.
    fn named(&self, table: usize, name: impl FnOnce() -> String) -> String {
        if self.tables[table].class.is_some() {
            name()
        } else {
            String::new()
        }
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
    fn records<'d>(
        &self,
        document: &'d Value,
        named: &str,
        not_built: &mut BTreeMap<String, usize>,
    ) -> (Vec<Record<'d>>, Index<'d>) {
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
                    let Some(table) = self.table_of(held, not_built) else {
                        continue;
                    };
                    let step = format!("/resource/contained/{inside}");
                    let meta = resource.get("meta");
                    let version = meta
                        .and_then(|meta| text(meta, "versionId"))
                        .filter(|version| !version.is_empty())
                        .or_else(|| meta.and_then(|meta| text(meta, "lastUpdated")))
                        .unwrap_or_default();
                    let record = self.named(table, || match text(held, "id") {
                        Some(id) => record_name(CONTAINED, &[&name(), version, id]),
                        None => record_name(FROM_DOCUMENT, &[named, &format!("{selector}{step}")]),
                    });
                    records.push(Record {
                        table,
                        name: record,
                        selector: selector.clone(),
                        step,
                        envelope: entry,
                        resource: held,
                    });
                }
            }
            if let Some(table) = self.table_of(resource, not_built) {
                records.push(Record {
                    table,
                    name: self.named(table, name),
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
