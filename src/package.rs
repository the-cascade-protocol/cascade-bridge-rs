//! An adapter as it is shipped: the media type it reads, the files of its repository it is made
//! from, and how it is made from them. The command-line program and the module for JavaScript
//! are both built on this, so an adapter writes neither.

use crate::rule::Adapter;
use std::collections::BTreeMap;
use std::path::Path;

pub trait Packaged: Adapter + Sized {
    /// The media type of the documents the adapter reads.
    const MEDIA_TYPE: &'static str;
    /// What its command-line program is called.
    const PROGRAM: &'static str;
    /// Whether the adapter answers what a document holds that nothing carries.
    const TELLS_NOT_CARRIED: bool = true;

    /// The files of the adapter's repository it is made from: each a path, or a folder, ending
    /// `/`, for every file in it and its folders.
    fn files() -> Vec<String>;

    /// The files a caller also gives the adapter to have a document checked against the schema
    /// of its format. An adapter made without them converts as well, and checks nothing.
    fn schema_files() -> Vec<String>;

    /// Makes the adapter from its files, each file's text under its name.
    fn from_files(files: &BTreeMap<String, String>) -> Result<Self, String>;
}

/// Makes an adapter from its repository's folder, reading the files it names and its schema's.
pub fn load<A: Packaged>(folder: &Path) -> Result<A, String> {
    A::from_files(&files::<A>(folder, true)?)
}

/// The files an adapter is made from, read from its repository's folder, each file's text under
/// its name: with its schema's files, or without them.
pub fn files<A: Packaged>(folder: &Path, schema: bool) -> Result<BTreeMap<String, String>, String> {
    let mut files = BTreeMap::new();
    let schema_files = if schema {
        A::schema_files()
    } else {
        Vec::new()
    };
    for name in A::files().into_iter().chain(schema_files) {
        read(folder, name.trim_end_matches('/'), &mut files)?;
    }
    Ok(files)
}

/// Reads a file, or every file of a folder and its folders, each under its path from `folder`
/// with `/` between its steps.
fn read(folder: &Path, name: &str, into: &mut BTreeMap<String, String>) -> Result<(), String> {
    let path = folder.join(name);
    let failed = |error: std::io::Error| format!("{}: {error}", path.display());
    if !path.is_dir() {
        let text = std::fs::read_to_string(&path).map_err(failed)?;
        into.insert(name.to_owned(), text);
        return Ok(());
    }
    let mut entries: Vec<_> = std::fs::read_dir(&path)
        .map_err(failed)?
        .collect::<Result<_, _>>()
        .map_err(failed)?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let file = entry.file_name();
        let Some(file) = file.to_str() else {
            continue;
        };
        // What is not the adapter's own text: a note to contributors, an editor's file.
        if file.starts_with('.') || file.ends_with(".md") {
            continue;
        }
        read(folder, &format!("{name}/{file}"), into)?;
    }
    Ok(())
}
