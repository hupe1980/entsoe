# CI sets this for every job. A local gate that does not deny warnings cannot
# reproduce a CI failure.
export RUSTFLAGS := "-D warnings"

# ENTSO-E's published files for `codegen` and `fixtures-valid`, downloaded by `just reference`
# into reference/ (ignored by git).
reference := "reference"

default: ci

# Everything CI gates on, runnable locally.
ci: test lint no-std deny msrv codegen-check

# Missing tools, each with the command that installs it.
doctor:
    #!/usr/bin/env bash
    missing=0
    check() { if ! eval "$2" >/dev/null 2>&1; then echo "missing: $1 — install with: $3"; missing=1; fi; }
    check "Rust (stable)"         "cargo --version"                     "https://rustup.rs"
    check "Rust 1.86 (MSRV)"      "rustup run 1.86 cargo --version"     "rustup toolchain install 1.86"
    check "nightly (fuzzing)"     "rustup run nightly cargo --version"  "rustup toolchain install nightly"
    check "thumbv7em target"      "rustup target list --installed | grep -q thumbv7em-none-eabihf" "rustup target add thumbv7em-none-eabihf"
    check "cargo-deny"            "cargo deny --version"                "cargo install --locked cargo-deny"
    check "cargo-fuzz"            "cargo +nightly fuzz --version"       "cargo install --locked cargo-fuzz"
    check "xmllint (fixtures)"    "xmllint --version"                   "apt install libxml2-utils / brew install libxml2"
    check "zola (docs site)"      "zola --version"                      "https://www.getzola.org/documentation/getting-started/installation/"
    check "uv (entsoe-py oracle)" "uv --version"                        "https://docs.astral.sh/uv/"
    [ $missing = 0 ] && echo "all tools present"

test:
    cargo test --workspace --all-features
    cargo test --release --test memory

lint:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets --all-features
    for f in "" std serde std,serde transparency schedule client tracing; do cargo clippy -p entsoe --no-default-features --features "$f" || exit 1; done
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features

fmt:
    cargo fmt --all

# The value types build without std and without an allocator.
no-std:
    cargo build --no-default-features --target thumbv7em-none-eabihf
    cargo build --no-default-features --features serde --target thumbv7em-none-eabihf

# Licences, advisories, sources; and no `ring` anywhere in the client's tree.
deny:
    cargo deny --all-features check
    test -z "$(cargo tree --all-features -e normal -i ring 2>/dev/null)"

# The declared minimum toolchain builds the library with every feature.
msrv:
    cargo +1.86 build -p entsoe --all-features
    cargo +1.86 build -p entsoe --no-default-features

# Download ENTSO-E's XSD package, code lists and the ESS 2.3 grammar (pinned by digest) and the
# live EIC lists (all types).
reference:
    #!/usr/bin/env bash
    set -euo pipefail
    mkdir -p reference/xsd reference/codelist reference/api
    curl -sSfL -o reference/xsd.zip https://www.entsoe.eu/Documents/EDI/Library/CIM_xsd_package_v2026.zip
    echo "d02ea1bfd99a4ea110bc27677fcc3f63ca160d71f7d1dcd5787696e0fc03f1bf  reference/xsd.zip" | shasum -a 256 -c
    unzip -q -o reference/xsd.zip -d reference/xsd
    curl -sSfL -o reference/codelist.zip https://eepublicdownloads.blob.core.windows.net/public-cdn-container/clean-documents/EDI/Library/CodelistV96.zip
    echo "498907783228b00c6696a350f836f538ba901dce1a28fb9bb6e5f3d41bef13c9  reference/codelist.zip" | shasum -a 256 -c
    unzip -q -o reference/codelist.zip -d reference/codelist
    # The ESS 2.3 schedule grammar and the ETSO core components it imports (for schedule-valid).
    curl -sSfL -o reference/ess.zip https://www.entsoe.eu/Documents/EDI/Library/cim_based/archive/ESS_V4R1_and_older.zip
    echo "f3cbf27d2eca111dec9ee1eb93b5f9d123b02d120a72e661f2abefe3cccfb178  reference/ess.zip" | shasum -a 256 -c
    unzip -q -o reference/ess.zip -d reference/ess
    curl -sSfL -o reference/codelist89.zip https://www.entsoe.eu/Documents/EDI/Library/CodelistV89.zip
    echo "42f23ca13e4ef5a0bc5590e09655d45afa3528519ca01129449cfb3ef0d72804  reference/codelist89.zip" | shasum -a 256 -c
    unzip -q -o reference/codelist89.zip -d reference/codelist89
    for t in X Y Z W V T A; do
        curl -sSfL -o "reference/api/${t}_eicCodes.csv" "https://eepublicdownloads.blob.core.windows.net/cio-lio/csv/${t}_eicCodes.csv"
    done

# The generated code lists and areas, from the reference files.
codegen:
    cargo xtask codegen

# The committed generated files are what the generator makes (needs the reference files).
codegen-check:
    #!/usr/bin/env bash
    if [ -d "{{reference}}/codelist" ]; then cargo xtask codegen --check; else echo "skipped: no reference files at {{reference}}"; fi

# Scramble the API guide's example answers (from its Postman collection, saved as .xml files in
# `dir`) into tests/fixtures/guide.
scramble dir=(reference + "/api/examples"):
    cargo xtask scramble {{dir}} tests/fixtures/guide

# Record the release fixtures from the live platform (token in ENTSOE_TOKEN): nine requests, 5 s
# apart, raw into reference/recorded (ignored by git), then scrambled into tests/fixtures/recorded.
# `just record 2026-12-05` records another market day than yesterday's.
record day="":
    cargo xtask record {{ if day == "" { "" } else { "--day " + day } }} {{reference}}/recorded
    cargo xtask scramble --recorded {{reference}}/recorded tests/fixtures/recorded

# Every fixture is valid against ENTSO-E's XSDs.
fixtures-valid xsd=(reference + "/xsd/CIM_2026-10-12"):
    cargo xtask validate {{xsd}} tests/fixtures/guide
    if [ -d tests/fixtures/recorded ]; then cargo xtask validate {{xsd}} tests/fixtures/recorded; fi

# The schedule writer's outputs are valid against ENTSO-E's ESS 2.3 DTD and XSD.
schedule-valid:
    cargo xtask schedule-valid {{reference}} tests/golden/schedule

# Fuzz each target (nightly + cargo-fuzz): `just fuzz 1800` for half an hour each.
fuzz seconds="60":
    cd fuzz && for t in read values ack schedule; do cargo +nightly fuzz run "$t" -- -max_total_time={{seconds}} -timeout=20 || exit 1; done

# Compare every point with entsoe-py 1.0.0 (MIT) on the same bytes, run as a separate process.
oracle:
    #!/usr/bin/env bash
    set -euo pipefail
    rm -rf target/oracle && mkdir -p target/oracle
    for f in tests/fixtures/guide/*.xml tests/fixtures/recorded/*.xml; do
        [ -e "$f" ] || continue
        # Acknowledgements hold no points; tests/fixtures.rs checks their classification.
        grep -q '<Acknowledgement_MarketDocument' "$f" && continue
        n=$(basename "$f" .xml)
        cargo run -q --release --example dump -- "$f" > "target/oracle/$n.entsoe.csv" 2> "target/oracle/$n.entsoe.err" || true
        uv run --quiet --locked --script oracle/entsoe_py.py "$f" > "target/oracle/$n.py.csv" 2> "target/oracle/$n.py.err" || true
    done
    python3 oracle/compare.py target/oracle oracle/EXPECTED.md

# The documentation site, served with live reload.
site:
    zola --root site serve

# The site built with its internal links checked, as the Pages workflow builds it.
site-build:
    zola --root site build
