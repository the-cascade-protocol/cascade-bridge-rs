//! Checking a source document against the schema its format publishes. A caller asks for the
//! check; a conversion not asked for it does none of this, and an adapter made without its
//! schema's files holds nothing of it.
//!
//! What a document breaks is a finding at the place that breaks it, holding what the library
//! that checked it says of it. Every such finding has the one gap, `bridge:schemaRuleUnnamed`:
//! the rule is in the words, not in a name.

/// The gap of every finding of a source schema's check.
pub const RULE_BROKEN: &str = "https://ns.cascadeprotocol.org/bridge/v1-draft#schemaRuleUnnamed";

/// Something of the schema that a value breaks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Broken {
    /// Where the value stands, a JSON Pointer from what was checked.
    pub at: String,
    /// What the library that checked it says.
    pub message: String,
}
