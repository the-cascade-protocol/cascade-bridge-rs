# cascade-bridge-rs — Agent Context

The crate `cascade-convert`: it converts a source document by running an adapter's tables. The adapters are their own
repositories, and each builds this crate into its own module.

- **No comment or doc comment that restates a name, a signature, a test or another file.** Rename instead.
- **No reasoning in files.** Why a change was made, and the alternative it did not take, go in the commit message.
- **Deleting prose is always in scope**, in any change, and preferred to editing it.

## The rules

- **The crate knows no source format.** What only FHIR or only C-CDA needs is in that adapter's repository. A rule two
  adapters need is here, once, with its vectors.
- **A shared rule is specified by its vectors**, in `vectors/`: what it is given and what it must write.
  A change to a rule changes its vectors first.
- **The same document gives the same bytes, everywhere.** Nothing is fetched, nothing is random, and nothing reads a
  filesystem: a caller hands the crate the document's octets and the adapter its files' text. A clock is read only
  to time a conversion's stages, which are reported beside the graph and never written in it.
- **What a caller did not ask for costs nothing.** The places nothing carried and the schema check are asked for per
  conversion.
- **Every dependency is pinned exactly**, and `Cargo.lock` is committed.

[`CONTRIBUTING.md`](CONTRIBUTING.md) has the commands a change must pass and how a commit is written.

## Nightly runs

Some checks run only at night, and nobody is told when one fails. Look at the last nightly run of each workflow when you
start or plan an epic, and when a wave or other large part of one is done; not in between:
`gh run list --event schedule --limit 5`. A failure gets an issue, or a line on the one it has, before new work is
planned. Look also at when it last ran: a nightly run that has stopped shows no failure.
