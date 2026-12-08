//! An adapter as a module for JavaScript. An adapter's crate for `wasm32-unknown-unknown` is
//! one line, `cascade_convert::wasm_module!(its::Adapter);`, and depends on `wasm-bindgen`,
//! `js-sys` and `dlmalloc` at the versions this repository's `adapter/` scripts build with.
//!
//! The module exports one class, `Adapter`: `mediaType()`, `files()`, `schemaFiles()`, a
//! constructor from a `Map` of file name to text, `accepts(bytes)` and `convert(...)`.

/// The module of an adapter that is `Packaged`.
#[macro_export]
macro_rules! wasm_module {
    ($adapter:ty) => {
        /// Memory asked of the host 16 MiB at a time. Left to itself the allocator asks for a
        /// little at each step, and a first conversion of a large document spends most of its
        /// time asking.
        #[cfg(target_arch = "wasm32")]
        mod allocator {
            #[cfg(target_feature = "atomics")]
            compile_error!(
                "the global allocator is shared without a lock, which is sound only while wasm32 runs one thread: build without the atomics target feature"
            );

            use ::core::alloc::{GlobalAlloc, Layout};
            use ::core::cell::UnsafeCell;
            use ::dlmalloc::Dlmalloc;

            const GROWTH_AT_LEAST: usize = 16 * 1024 * 1024;

            struct GrowingInLargeSteps(UnsafeCell<Dlmalloc>);

            unsafe impl Sync for GrowingInLargeSteps {}

            #[global_allocator]
            static ALLOCATOR: GrowingInLargeSteps = GrowingInLargeSteps(UnsafeCell::new(
                const {
                    let mut dlmalloc = Dlmalloc::new();
                    assert!(dlmalloc.set_granularity(GROWTH_AT_LEAST));
                    dlmalloc
                },
            ));

            unsafe impl GlobalAlloc for GrowingInLargeSteps {
                unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
                    (*self.0.get()).malloc(layout.size(), layout.align())
                }

                unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
                    (*self.0.get()).calloc(layout.size(), layout.align())
                }

                unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
                    (*self.0.get()).free(ptr, layout.size(), layout.align())
                }

                unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
                    (*self.0.get()).realloc(ptr, layout.size(), layout.align(), new_size)
                }
            }
        }

        use ::js_sys::{Array, Map, Object, Reflect, Uint8Array};
        use ::wasm_bindgen::prelude::*;
        use $crate::Packaged as _;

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
  findings: Finding[];
  /**
   * Where the convert asked and the adapter answers: each place of the document nothing carries, how many values
   * stand there, and the JSON Pointer of the first.
   */
  notCarried?: { place: string; count: number; first: string }[];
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

        fn set(object: &Object, name: &str, value: impl Into<JsValue>) {
            Reflect::set(object, &name.into(), &value.into())
                .expect("a plain object takes any member");
        }

        /// The adapter, under the name every adapter's module gives its own.
        #[wasm_bindgen]
        pub struct Adapter($adapter);

        #[wasm_bindgen]
        impl Adapter {
            /// The media type of the documents the adapter reads.
            #[wasm_bindgen(js_name = mediaType)]
            pub fn media_type() -> String {
                <$adapter>::MEDIA_TYPE.to_owned()
            }

            /// The files of the adapter's repository it is made from: each a path, or a
            /// folder, ending `/`, for every file in it.
            pub fn files() -> Vec<String> {
                <$adapter>::files()
            }

            /// The files a caller also gives the adapter to have a document checked against
            /// the schema of its format. An adapter made without them converts as well, and
            /// checks nothing.
            #[wasm_bindgen(js_name = schemaFiles)]
            pub fn schema_files() -> Vec<String> {
                <$adapter>::schema_files()
            }

            /// Makes the adapter from its files, each file's text under its name.
            #[wasm_bindgen(constructor)]
            pub fn new(files: Files) -> Result<Adapter, JsError> {
                const NOT_A_MAP: &str = "the adapter's files are a Map of name to text";
                let given: &Map = files.dyn_ref().ok_or_else(|| JsError::new(NOT_A_MAP))?;
                let mut files = ::std::collections::BTreeMap::new();
                let mut all_text = true;
                given.for_each(
                    &mut |text, name| match (name.as_string(), text.as_string()) {
                        (Some(name), Some(text)) => {
                            files.insert(name, text);
                        }
                        _ => all_text = false,
                    },
                );
                if !all_text {
                    return Err(JsError::new(NOT_A_MAP));
                }
                <$adapter>::from_files(&files)
                    .map(Adapter)
                    .map_err(|why| JsError::new(&why))
            }

            /// Whether the adapter reads a document.
            pub fn accepts(&self, document: &[u8]) -> bool {
                $crate::accepts(document, &self.0)
            }

            /// Converts one document. `facts` is what the caller says of it beside its octets,
            /// as Turtle about `bridge:thisDocument` and `bridge:thisImport`, read against
            /// `facts_iri`. `not_carried` asks for the places of the document nothing carries.
            /// `source_schema` asks for the rules of the format's schema that the document
            /// breaks, as findings.
            ///
            /// A failure is thrown as an `Error` named `AdapterError` whose `kind` is
            /// `document` where the adapter does not read the document, and `facts` otherwise.
            pub fn convert(
                &self,
                document: &[u8],
                facts: Option<String>,
                facts_iri: Option<String>,
                not_carried: Option<bool>,
                source_schema: Option<bool>,
            ) -> Result<Conversion, JsValue> {
                let supplied = facts.as_deref().map(|turtle| $crate::Supplied {
                    iri: facts_iri.as_deref().unwrap_or("urn:cascade:facts"),
                    turtle,
                });
                let asked = $crate::Asked {
                    not_carried: <$adapter>::TELLS_NOT_CARRIED && not_carried.unwrap_or(false),
                    source_schema: source_schema.unwrap_or(false),
                };
                let converted = $crate::convert_asking(document, &self.0, supplied, asked)
                    .map_err(|why| {
                        let error = ::js_sys::Error::new(&why);
                        error.set_name("AdapterError");
                        let kind = if $crate::accepts(document, &self.0) {
                            "facts"
                        } else {
                            "document"
                        };
                        set(&error, "kind", kind);
                        JsValue::from(error)
                    })?;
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
                set(&conversion, "findings", findings);
                if asked.not_carried {
                    let places = Array::new();
                    for place in &converted.not_carried {
                        let row = Object::new();
                        set(&row, "place", place.place.as_str());
                        set(&row, "count", place.count as f64);
                        set(&row, "first", place.first.as_str());
                        places.push(&row);
                    }
                    set(&conversion, "notCarried", places);
                }
                set(&conversion, "timings", timings);
                Ok(conversion.unchecked_into())
            }
        }
    };
}
