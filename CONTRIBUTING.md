# Contributing to cascade-bridge-rs

[`CLAUDE.md`](CLAUDE.md) holds the rules a change here follows.

Report a security problem privately, by email to contact@cascadeprotocol.org, never in a public issue.

## Set up

You need git and Rust through `rustup`. [`rust-toolchain.toml`](rust-toolchain.toml) pins the Rust version with its
`rustfmt` and `clippy` components, and `rustup` installs them the first time you run `cargo`.

## Run the checks

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-features
```

## What a pull request must pass

The job names are required status checks, so do not rename a job in a pull request.

- `tests, format and lints`: the four commands above.
- `compatibility`: each adapter's own check, `sh check.sh` in its repository, with the adapter built on your checkout
  of this crate.
- `ready-to-merge`: holds a pull request until each one it depends on can merge.

## Commits and pull requests

Use conventional commits, in the impersonal voice: `feat(convert): ...`, `fix: ...`. Do not put a closing keyword
(`closes`, `fixes`, `resolves`) before an issue the pull request does not finish.

## A change that spans two repositories

A change that must land here and in an adapter is a pair of pull requests. This one merges first, since an adapter is
built on it. It names the adapter's pull request in its description on a line of its own, with the full URL:

```
Tested-With: https://github.com/the-cascade-protocol/cascade-bridge-adapter-fhir-r4/pull/123
```

The `compatibility` check then builds that pull request of the adapter, not its default branch, on your checkout. An
adapter names the commit of this repository it builds on in its `Cargo.toml`; a commit of a pull request here can be
named before it merges.

## Licence

Apache-2.0.
