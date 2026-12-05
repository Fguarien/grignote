# Contributing

Thanks for your interest. Grignote is alpha software maintained on a best-effort basis.

## Layout

| Path | What |
|---|---|
| `web/` | web dashboard (Rust, no framework, hand-written HTTP/1.1) |
| `menu/` | macOS menu bar app (Rust, hand-written AppKit FFI; builds and tests on Linux except the AppKit parts) |
| `collector/` | generic collector: LiteLLM and OpenRouter to `vue.json` (Rust, `curl` for HTTP, one dependency) |
| `docs/` | data schema and HTTP API |

## Build and test

```bash
cargo test --workspace --locked        # Linux or macOS
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --release -p grignote --locked                 # web
cargo build --release -p grignote-menu --locked            # menu (macOS)
```

Rust 1.99 or newer. `Cargo.lock` is committed: keep every dependency pinned to an exact version
(`=x.y.z`), and prefer no new dependency (the project writes its own HTTP, base64 and scrypt on purpose).
A crate version published less than 7 days ago will not be accepted (supply-chain quarantine).

## Local trial (no login)

```bash
GRIGNOTE_AUTH=none GRIGNOTE_BIND=127.0.0.1 GRIGNOTE_VUE=web/examples/vue.json \
  GRIGNOTE_PARAMS=/tmp/grignote-params.json PORT=8080 ./target/release/grignote
```

## Versioning

Semantic Versioning, **one version for the web app, the menu app and the collector**, written in `web/Cargo.toml`,
`menu/Cargo.toml` and `collector/Cargo.toml` (a test fails if the menu bundle version differs from its `Cargo.toml` or if its changelog has
no section for it). While the major version is 0, the API (`/api/barre`, `/api/vue`, `vue.json`) may still change:

- **minor** +1: a batch of user-visible features, or any change to the data schema;
- **patch** +1: a fix only;
- **1.0.0**: when the CodexBar-style interface is complete and the schema is frozen.

Every bump is written in `CHANGELOG.md` (and the component changelog) in the same pull request, then tagged
`vX.Y.Z` on the merge commit; the GitHub release notes are the changelog section.

## Pull requests

- One topic per PR, tests for behaviour changes (the code base is test-first for pure logic).
- Never commit real usage data, keys, cookies or screenshots with personal information. Screenshots use the
  fictitious data of `web/examples/vue.json`.
- Be kind: see [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md). Security issues: see [SECURITY.md](SECURITY.md), not a public issue.
- Code comments are partly in French (historical); English is welcome for new code.
