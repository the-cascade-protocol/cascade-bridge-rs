//! A document is converted by an adapter's tables. A table belongs to one kind of record; each of
//! its rows names a path in the source, a predicate, and the rule that reads the value there.

mod codes;
mod convert;
mod naming;
mod path;
mod rule;
pub mod rules;
mod table;
pub mod term;
pub mod vectors;

pub use codes::{notations, CodeSystems};
pub use convert::{convert, Converted};
pub use naming::{ni_name, record_name};
pub use path::{literal, Path};
pub use rule::{Adapter, Ctx, Finding, Held, Index, Object, Out, Record, Rule, Subject};
pub use table::{Make, On, Params, Row, Table};
pub use term::Term;
