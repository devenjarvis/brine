# brine-core

The library behind the `brine` command
([brine-cli](https://crates.io/crates/brine-cli)): the parser, linter, formatter,
resolver, generators, scaffold, seal and gate for
[Brine](https://github.com/devenjarvis/brine) behavior specs. Every front end uses
it, so they all read specs the same way.

Most projects want `brine-cli` (the command) and an SDK
([brine-test](https://crates.io/crates/brine-test) for `cargo test`), not this crate.

Licensed under either of [Apache-2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT) at your option.
