//! Every code in ENTSO-E's published EIC lists against `Eic`, when `just reference` has
//! downloaded them into `reference/api/` (CI's reference job does; otherwise this test skips).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use entsoe::Eic;
use std::path::Path;

/// Active codes whose 16th character is not the computed check character (2026-12-06). The
/// published code wins: `Eic` accepts them and `has_valid_check_char` reports them. Ten have a
/// prefix whose check computes to `-`, which is never issued; their publishers wrote `0`.
const KNOWN_WRONG_CHECK: [&str; 13] = [
    "10T1001C--001410",
    "10T1001A1001A110",
    "14VAPGCOREIDCCP0",
    "44V0000000000940",
    "48WSTN0000MLBRK0",
    "21X000000001109G",
    "33XINFINITENERG0",
    "44X-000000002400",
    "27XWARPENERGYAS0",
    "10YSE-4C-------R",
    "44Y-000000005710",
    "10Z-AT-CZ-00004V",
    "59Z50200701FCHN0",
];

#[test]
fn every_published_code_parses_and_the_check_character_holds_but_for_known_ones() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("reference/api");
    let mut total = 0usize;
    let mut new_wrong = Vec::new();
    for t in ["X", "Y", "Z", "W", "V", "T", "A"] {
        let Ok(text) = std::fs::read_to_string(dir.join(format!("{t}_eicCodes.csv"))) else {
            eprintln!("skipped {t}: run `just reference`");
            continue;
        };
        for line in text.lines().skip(1) {
            let code = line.split(';').next().unwrap_or_default().trim_start_matches('\u{feff}');
            let eic: Eic = code.parse().unwrap_or_else(|e| panic!("{t} list: {code:?}: {e}"));
            total += 1;
            if !eic.has_valid_check_char() && !KNOWN_WRONG_CHECK.contains(&code) {
                new_wrong.push(code.to_string());
            }
        }
    }
    eprintln!("{total} published codes checked");
    assert!(new_wrong.is_empty(), "newly published codes with a wrong check character: {new_wrong:?}");
}
