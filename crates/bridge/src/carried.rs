use crate::error::Result;
use crate::json::Node;
use crate::resolver::Resolver;
use crate::validate::json_schema::JsonSchema;

pub(crate) mod json_types;

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotCarried {
    pub(crate) place: String,
    pub(crate) count: usize,
    pub(crate) first: String,
}

#[allow(dead_code)]
pub(crate) struct Carried;

#[allow(dead_code)]
impl Carried {
    pub(crate) fn read(
        _resolver: &dyn Resolver,
        _iri: &str,
        _stating: &[String],
        _schema: Option<&JsonSchema>,
    ) -> Result<Self> {
        Ok(Self)
    }

    pub(crate) fn not_carried(&self, _document: &Node) -> Vec<NotCarried> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
