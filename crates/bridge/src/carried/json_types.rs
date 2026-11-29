#![allow(dead_code)]
use crate::json::Node;

pub(crate) struct JsonTypes;

impl JsonTypes {
    pub(crate) fn of(_iri: &str, _document: &Node) -> Self {
        Self
    }

    pub(crate) fn member(&self, _of: &str, _name: &str) -> Option<&str> {
        None
    }

    pub(crate) fn root(&self, _node: &Node) -> Option<&str> {
        None
    }

    pub(crate) fn chosen<'a>(&'a self, _of: &'a str, _node: &Node) -> Option<&'a str> {
        None
    }
}
