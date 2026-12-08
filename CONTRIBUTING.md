# Contributing to cascade-bridge-rs

[`CLAUDE.md`](CLAUDE.md) holds the rules a change here follows.

Report a security problem privately, by email to contact@cascadeprotocol.org, never in a public issue.

## Set up

You need git and Rust through `rustup`. [`rust-toolchain.toml`](rust-toolchain.toml) pins the Rust version with its
`rustfmt` and `clippy` components, and `rustup` installs them the first time you run `cargo`.

## Run the checks

```sh
cargo fmt --all
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
```

## What a pull request must pass

The job names are required status checks, so do not rename a job in a pull request.

- `tests, format and lints`: the three commands above.
- `compatibility`: each adapter's own check, `sh check.sh` in its repository, with the adapter built on your checkout
  of this crate.
- `ready-to-merge`: holds a pull request until each one it depends on can merge.

Dependencies are pinned exactly and `Cargo.lock` is committed.

## Commits and pull requests

Use conventional commits, in the impersonal voice: `feat(convert): ...`, `fix: ...`. The commit message says why a
change was made and what alternative it did not take; no file does. Do not put a closing keyword (`closes`, `fixes`,
`resolves`) before an issue the pull request does not finish.

## A change that spans two repositories

A change that must land here and in an adapter is a pair of pull requests, each naming the other in its description on
a line of its own, with the full URL:

```
Depends-On: https://github.com/the-cascade-protocol/cascade-bridge-adapter-fhir-r4/pull/123
```

The `compatibility` check then builds that pull request of the adapter, not its default branch, on your checkout, and
`ready-to-merge` holds each until the other can merge. An adapter names the commit of this repository it builds on in
its `Cargo.toml`; once a change here is merged, the adapter's pull request moves that to the merged commit.

## Licence

Apache-2.0.
