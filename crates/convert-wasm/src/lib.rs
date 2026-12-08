//! The converter for JavaScript: an adapter made from its files, and `convert` on it.

#[cfg(target_arch = "wasm32")]
mod allocator;

use cascade_convert::convert;
use js_sys::{Array, Map, Object, Reflect, Uint8Array};
use std::collections::BTreeMap;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
export interface Finding {
  /** The gap the value fell in, an IRI. */
  gap: string;
  /** The record's selector in the document, and the value's JSON Pointer from there. */
  record: string;
  at: string;
  /** What was found there, as an N-Triples term. */
  value?: string;
}

export interface Conversion {
  /** The graph as N-Triples. */
  graph: Uint8Array;
  triples: number;
  records: number;
  findings: Finding[];
  /** Behaviour the converter does not have yet that the document called for, and how often. */
  notBuilt: Map<string, number>;
  /** Each stage and the seconds it took. */
  timings: Map<string, number>;
}
"#;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "Map<string, string>")]
    pub type Files;
    #[wasm_bindgen(typescript_type = "Conversion")]
    pub type Conversion;
}

fn failed(why: String) -> JsError {
    JsError::new(&why)
}

fn set(object: &Object, name: &str, value: impl Into<JsValue>) {
    Reflect::set(object, &name.into(), &value.into()).expect("a plain object takes any member");
}

/// The FHIR R4 adapter.
#[wasm_bindgen]
pub struct FhirR4(cascade_convert_fhir_r4::FhirR4);

#[wasm_bindgen]
impl FhirR4 {
    /// Makes the adapter from its files, each file's text under its name.
    #[wasm_bindgen(constructor)]
    pub fn new(files: Files) -> Result<FhirR4, JsError> {
        let given: &Map = files
            .dyn_ref()
            .ok_or_else(|| failed("the adapter's files are a Map of name to text".to_owned()))?;
        let mut files = BTreeMap::new();
        let mut not_text = None;
        given.for_each(
            &mut |text, name| match (name.as_string(), text.as_string()) {
                (Some(name), Some(text)) => {
                    files.insert(name, text);
                }
                _ => not_text = Some(name),
            },
        );
        if not_text.is_some() {
            return Err(failed(
                "the adapter's files are a Map of name to text".to_owned(),
            ));
        }
        cascade_convert_fhir_r4::FhirR4::from_files(&files)
            .map(FhirR4)
            .map_err(failed)
    }

    /// Converts one document.
    pub fn convert(&self, document: &[u8]) -> Result<Conversion, JsError> {
        let converted = convert(document, &self.0).map_err(failed)?;
        let findings = Array::new();
        for finding in &converted.findings {
            let row = Object::new();
            set(&row, "gap", finding.gap.as_str());
            set(&row, "record", finding.record.as_str());
            set(&row, "at", finding.at.as_str());
            if let Some(value) = &finding.value {
                set(&row, "value", value.to_string());
            }
            findings.push(&row);
        }
        let not_built = Map::new();
        for (what, times) in &converted.not_built {
            not_built.set(&what.as_str().into(), &(*times as f64).into());
        }
        let timings = Map::new();
        for (stage, took) in &converted.timings {
            timings.set(&(*stage).into(), &took.as_secs_f64().into());
        }
        let conversion = Object::new();
        set(
            &conversion,
            "graph",
            Uint8Array::from(converted.graph.as_bytes()),
        );
        set(&conversion, "triples", converted.triples as f64);
        set(&conversion, "records", converted.records as f64);
        set(&conversion, "findings", findings);
        set(&conversion, "notBuilt", not_built);
        set(&conversion, "timings", timings);
        Ok(conversion.unchecked_into())
    }
}
