# AGENTS.md

Guidance for coding agents (and people) working on `entsoe`.

## What this is

A Rust client for the ENTSO-E Transparency Platform's RESTful API: queries (sans-IO), a
streaming bounded reader for its IEC 62325-451 documents, and an async client; and the ESS 2.3
schedule writer a balancing-group manager sends its TSO. One published
crate at the repository root; `xtask/` holds maintainer tools; `fuzz/` is a separate cargo-fuzz
crate.

| Path | What |
|---|---|
| `src/time.rs`, `src/area/`, `src/code/` | Value types: `no_std`, no allocation |
| `src/code/generated.rs`, `src/area/generated.rs` | Written by `just codegen`, never by hand |
| `schemas/areas.toml` | Which EICs get an `Area` constant, with the short code users know |
| `src/query.rs` | `Query`, `Request`: parameters per data item, splitting by the longest period |
| `src/xml/` | The reader: bounded events, header, series and Periods, acknowledgements |
| `src/client/` | `Client`: limiter, retries, paging, re-split, clip, join |
| Features | `transparency` (default: queries, reader), `schedule` (the ESS writer), `client`, `std`, `serde`, `tracing`; none = `no_std` value types |
| `tests/fixtures/guide/` | The API guide's example answers, values scrambled; `NOTICE`, `SOURCE.sha256` |
| `tests/fixtures/recorded/` | Recorded answers of the live platform (`just record`), scrambled, with a `.query` file beside each (none yet) |
| `src/schedule.rs` | The ESS 2.3 schedule writer (feature `schedule`) |
| `tests/golden/schedule/` | Outputs of the writer it replaced, for the same inputs; `tests/schedule.rs` asserts byte equality |
| `tests/fixtures/hostile/` | Inputs the fuzzers found, kept as regression tests |
| `tests/hostile.rs` | Hostile and broken documents: bounds, strictness, escaping |
| `tests/client.rs` | The client against a local HTTP server |
| `oracle/` | entsoe-py 1.0.0 as a separate process, for `just oracle` |
| `site/` | The documentation site (Zola): landing page, docs, `llms.txt` |

## Commands

```sh
just doctor         # missing tools, with install commands
just test           # all tests
just lint           # fmt, clippy (each feature), rustdoc, warnings denied
just ci             # everything CI runs locally: test, lint, no-std, deny, msrv, codegen-check
just reference      # download ENTSO-E's XSDs, code list and EIC lists into reference/
just codegen        # regenerate the code lists and areas
just record         # record the release fixtures from the live platform (ENTSOE_TOKEN), scrambled
just fixtures-valid # validate the fixtures against the XSDs (xmllint)
just schedule-valid # the schedule writer's outputs against the ESS 2.3 DTD and XSD
just fuzz 60        # each fuzz target for 60 s (nightly)
just oracle         # every point against entsoe-py on the same bytes
just site           # the documentation site, with live reload
```

Live calls need a token in `ENTSOE_TOKEN`; no test needs one. `just record` sends nine requests,
5 s apart, through `curl` with the token on its standard input, keeps raw answers in
`reference/recorded/` (ignored) and writes only scrambled ones into `tests/fixtures/recorded/`.

## Rules

1. **The platform's answers win.** Every rule comes from a real answer, the API guide or the
   IEC 62325-451 schemas; when they disagree, the answer wins and the difference is written down
   with an example.
2. **Hostile input is normal.** Every input-controlled quantity has a limit; no panic on any
   input (`unwrap`, `expect`, indexing, `panic!` and unchecked arithmetic are linted outside
   tests); every parser has a fuzz target.
3. **The token never leaves the header.** Not in a URL, an error, `Debug`, or a log event.
4. **Nothing is merged, resampled or invented.** A series is what was published; strict where
   meaning is at stake.
5. **Dependencies are a cost.** `jiff`, `rust_decimal`, `quick-xml`; `reqwest` and `tokio` only
   with `client`. `cargo deny` bans `ring`, OpenSSL and native-tls.
6. Published text (code comments, README, the site) stands on its own: it never cites local
   working notes, their file paths or their identifiers.
7. MSRV is 1.86. Before 1.0 a breaking change is a hard cut with a CHANGELOG entry.

## Do not touch

- `tests/fixtures/guide/` by hand: regenerate with `just scramble` and commit the files,
  `NOTICE` and `SOURCE.sha256` together.
- `tests/golden/schedule/` by hand: they are the replaced writer's outputs; a change to the
  writer's bytes is a deliberate decision, made together with the test that compares them.
- `src/*/generated.rs` by hand: edit `schemas/areas.toml` or `xtask/src/codegen.rs` and run
  `just codegen`.
- `.github/workflows/release.yml` (trusted publishing).
- Paths listed in `.gitignore` as local working notes: they are not part of the repository and
  nothing published refers to them.
