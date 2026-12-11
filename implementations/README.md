# Implementations

This folder holds two implementations of OpenAngel 0.2 and one shared data file. They are informative. Neither is the protocol. Where an implementation and [the specification](../spec/openangel.md) differ, the specification wins.

- [personal-agent/](personal-agent/README.md): the Rust reference personal agent.
- [bento/](bento/README.md): Bento, a TypeScript example company agent, a small lunch app.
- `clock-file-cases.json`: cases that the tests of both implementations read, so that the two keep one rule for the demo clock file.

## Toolchain

- The personal agent needs Rust 1.96.0 with rustfmt and clippy. [rust-toolchain.toml](../rust-toolchain.toml) pins it for rustup. From the repository root, `make test` runs its tests and `make serve` starts it.
- Bento needs Node.js 25 or newer, which runs its `.ts` files directly, and pnpm for its two development dependencies (TypeScript and the Node type definitions). Run `pnpm install --frozen-lockfile` in `implementations/bento`, then `make bento-check` from the root.

A Go personal agent, built from the documents by an independent AI implementer, is described in [INTEROPERABILITY.md](../INTEROPERABILITY.md). It is not in this repository.
