use crate::carried::NotCarried;
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotRead {
    pub name: String,
    pub reason: String,
}

struct Row {
    documents: usize,
    count: usize,
    first_document: String,
}

/// What the documents of a folder, counted one by one, hold at each place the adapter's list of
/// carried fields does not carry.
#[derive(Default)]
pub struct Survey {
    rows: BTreeMap<String, Row>,
    not_read: Vec<NotRead>,
}

/// Text on one line of a report: a control character is a space.
fn cell(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

impl Survey {
    pub fn new() -> Self {
        Self::default()
    }

    /// A document that could not be read, by the name it goes by, and why.
    pub fn not_read(&mut self, name: &str, reason: &str) {
        self.not_read.push(NotRead {
            name: name.to_owned(),
            reason: reason.to_owned(),
        });
    }

    /// How many documents were listed as not read.
    pub fn not_read_count(&self) -> usize {
        self.not_read.len()
    }

    /// The places a document, by the name it goes by, holds that the list does not carry.
    pub(crate) fn read(&mut self, name: &str, rows: &[NotCarried]) {
        for row in rows {
            let held = self.rows.entry(row.place.clone()).or_insert_with(|| Row {
                documents: 0,
                count: 0,
                first_document: name.to_owned(),
            });
            held.documents += 1;
            held.count += row.count;
        }
    }

    /// The rows, most documents first, then the most nodes, then by place; then the documents
    /// not read.
    pub fn tsv(&self) -> String {
        let mut rows: Vec<(&String, &Row)> = self.rows.iter().collect();
        rows.sort_by_key(|(place, row)| (Reverse(row.documents), Reverse(row.count), *place));
        let mut said = String::from("?place\t?documents\t?count\t?firstDocument\n");
        for (place, row) in rows {
            let _ = writeln!(
                said,
                "{}\t{}\t{}\t{}",
                cell(place),
                row.documents,
                row.count,
                cell(&row.first_document)
            );
        }
        if !self.not_read.is_empty() {
            let _ = write!(said, "\nNot read: {} document(s)\n", self.not_read.len());
            for not_read in &self.not_read {
                let _ = writeln!(
                    said,
                    "  {}  {}",
                    cell(&not_read.name),
                    cell(&not_read.reason)
                );
            }
        }
        said
    }
}
