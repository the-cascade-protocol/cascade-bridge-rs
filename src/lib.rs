//! A document is converted by an adapter's tables. A table belongs to one kind of record; each of
//! its rows names a path in the source, a predicate, and the rule that reads the value there.

pub mod cli;
mod codes;
mod convert;
mod facts;
mod naming;
mod numbers;
pub mod package;
mod path;
mod rule;
pub mod rules;
pub mod schema;
mod table;
pub mod term;
pub mod vectors;
mod wasm;
pub mod write;
pub mod xml;

pub use codes::{exact_matches, labels, matched_notations, notations, CodeSystems, Scheme};
pub use convert::{accepts, convert, convert_asking, Asked, Converted, NotCarried};
pub use facts::{normalised_base_url, Facts, Supplied};
pub use naming::{ni_name, record_name};
pub use package::{load, Packaged};
pub use path::{literal, pointer_step};
pub use rule::{
    Adapter, Ctx, Finding, Held, Index, Object, Out, Reads, Record, Release, Rule, Source, Subject,
};
pub use table::{Make, Params, Table};
pub use term::Term;
