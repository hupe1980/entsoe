//! Every scrambled guide answer reads, and reads right.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use entsoe::xml::{self, Flow, Measure, Response, Series};
use entsoe::{Area, BusinessType, Currency, Decimal, PsrType, Resolution, TimeRange, UnitOfMeasure};
use std::path::{Path, PathBuf};

fn fixtures() -> Vec<PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir("tests/fixtures/guide")
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "xml"))
        .collect();
    v.sort();
    v
}

fn series(path: &Path) -> Vec<Series> {
    let bytes = std::fs::read(path).unwrap();
    match xml::read(bytes.as_slice()).unwrap_or_else(|e| panic!("{}: {e}", path.display())) {
        Response::Series(r) => {
            r.collect::<Result<_, _>>().unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        }
        other => panic!("{}: {other:?}", path.display()),
    }
}

fn fixture(name: &str) -> Vec<Series> {
    series(&Path::new("tests/fixtures/guide").join(name))
}

#[test]
fn every_fixture_reads_and_every_period_is_complete() {
    let files = fixtures();
    assert_eq!(files.len(), 30, "the guide's 16 Publication and 14 GL answers");
    for f in files {
        if f.ends_with("12.1.E_Implicit_Auction_Net_Positions.xml") {
            // The guide's placeholder domain `REGION_CODE-----` is not an EIC; refused, by name.
            let bytes = std::fs::read(&f).unwrap();
            let err = xml::read(bytes.as_slice()).unwrap().into_series().unwrap_err();
            assert!(err.to_string().contains("in domain is not an EIC"), "{err}");
            continue;
        }
        let all = series(&f);
        assert!(!all.is_empty(), "{}", f.display());
        for s in &all {
            for p in &s.periods {
                let count = p.resolution().count(p.published_interval()).unwrap();
                let points = p.points().count() as u32;
                // A01 yields every position; A03 every position from the first published one.
                let first = p.published().first().unwrap().0;
                assert_eq!(points, count - first + 1, "{} series {}", f.display(), s.mrid);
                let mut last_end = None;
                for pt in p.points() {
                    assert!(pt.start < pt.end);
                    if let Some(e) = last_end {
                        assert_eq!(pt.start, e, "points abut");
                    }
                    last_end = Some(pt.end);
                }
                assert_eq!(last_end, Some(p.published_interval().end()));
            }
        }
    }
}

#[test]
fn at_prices_fill_position_14_from_13() {
    let all = fixture("12.1.D_Energy_Prices.xml");
    let s = &all[0];
    assert_eq!(s.in_domain, Some(Area::AT.eic()));
    assert_eq!(s.sequence, Some(2));
    assert_eq!(s.business_type, BusinessType::SpotPrice);
    assert_eq!(
        s.measure,
        Some(Measure::Price { currency: Currency::Euro, unit: UnitOfMeasure::MegawattHours })
    );
    assert_eq!(s.measure.unwrap().to_string(), "EUR/MWH");
    assert_eq!(s.resolution(), Some(Resolution::PT15M));
    let p = &s.periods[0];
    assert!(p.published().iter().all(|&(pos, _)| pos != 14), "position 14 is not published");
    let points: Vec<_> = s.points().collect();
    assert_eq!(points.len(), 96);
    assert_eq!(points[13].value, points[12].value);
    assert_eq!(points[13].start.to_string(), "2024-07-28T01:15:00Z");
}

#[test]
fn generation_has_flows_and_production_types() {
    let all = fixture("16.1.B_C_Actual_Generation_per_Production_Type.xml");
    assert!(all.iter().any(|s| s.flow() == Some(Flow::Generation)));
    assert!(all.iter().any(|s| s.flow() == Some(Flow::Consumption)));
    assert!(all.iter().all(|s| s.psr_type.is_some()));
    assert!(all.iter().any(|s| s.psr_type == Some(PsrType::Biomass)));
    assert!(all.iter().all(|s| s.measure == Some(Measure::Quantity { unit: UnitOfMeasure::Megawatt })));
}

#[test]
fn unknown_production_type_reads_as_other() {
    let text =
        std::fs::read_to_string("tests/fixtures/guide/16.1.B_C_Actual_Generation_per_Production_Type.xml")
            .unwrap()
            .replacen("<psrType>B01</psrType>", "<psrType>B99</psrType>", 1);
    let all = xml::read(text.as_bytes()).unwrap().into_series().unwrap();
    assert_eq!(all[0].psr_type.unwrap().to_string(), "B99");
    assert!(matches!(all[0].psr_type, Some(PsrType::Other(_))));
}

#[test]
fn values_keep_their_scale() {
    let all = fixture("12.1.D_Energy_Prices.xml");
    let first = all[0].points().next().unwrap().value;
    assert_eq!(first.to_string().split('.').nth(1).map(str::len), Some(2));
    let _: Decimal = first;
}

#[test]
fn clip_keeps_points_starting_in_range() {
    let all = fixture("12.1.D_Energy_Prices.xml");
    let s = all[0].clone();
    let start = s.periods[0].published_interval().start();
    let range = TimeRange::new(
        Resolution::PT15M.advance(start, 13).unwrap(),
        Resolution::PT15M.advance(start, 20).unwrap(),
    )
    .unwrap();
    let clipped = s.clone().clip(range).unwrap();
    let points: Vec<_> = clipped.points().collect();
    assert_eq!(points.len(), 7);
    assert_eq!(points[0].start, range.start());
    // Position 14 is not published; its value comes from position 13, before the range.
    assert_eq!(points[0].value, s.points().nth(12).unwrap().value);
    assert_eq!(clipped.periods[0].interval(), range);
    assert!(
        s.clip(TimeRange::new(range.end(), Resolution::PT15M.advance(range.end(), 1000).unwrap()).unwrap())
            .is_some()
    );
}

#[test]
fn scrambler_kept_the_structure() {
    // The NOTICE and the digests travel with the fixtures.
    let dir = Path::new("tests/fixtures/guide");
    assert!(dir.join("NOTICE").exists());
    let sums = std::fs::read_to_string(dir.join("SOURCE.sha256")).unwrap();
    assert_eq!(sums.lines().count(), 30);
}

/// Every recorded answer reads like a guide answer, and carries the query that produced it.
#[test]
fn every_recorded_fixture_reads_and_carries_its_query() {
    let dir = Path::new("tests/fixtures/recorded");
    let Ok(entries) = std::fs::read_dir(dir) else {
        eprintln!("no recorded fixtures yet: `just record` with a token writes them");
        return;
    };
    let mut files: Vec<_> =
        entries.map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "xml")).collect();
    files.sort();
    assert!(dir.join("NOTICE").exists() && dir.join("SOURCE.sha256").exists());
    for f in &files {
        let name = f.file_name().unwrap().to_string_lossy();
        assert!(name.contains("_recorded-"), "{name}: named by item, area, day and recording date");
        let query =
            std::fs::read_to_string(f.with_extension("query")).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(query.starts_with("query: ?documentType="), "{name}: {query}");
        assert!(query.lines().any(|l| l.starts_with("status: ")), "{name}: {query}");
        assert!(!query.to_ascii_lowercase().contains("securitytoken"), "{name}: a token parameter");
        let bytes = std::fs::read(f).unwrap();
        match xml::read(bytes.as_slice()).unwrap_or_else(|e| panic!("{name}: {e}")) {
            Response::Series(r) => {
                for s in r.collect::<Result<Vec<_>, _>>().unwrap_or_else(|e| panic!("{name}: {e}")) {
                    for p in &s.periods {
                        let count = p.resolution().count(p.published_interval()).unwrap();
                        let first = p.published().first().unwrap().0;
                        assert_eq!(p.points().count() as u32, count - first + 1, "{name} series {}", s.mrid);
                    }
                }
            }
            Response::NoData(_) => {
                assert!(name.contains("no-data"), "{name}: no data where series were planned")
            }
            Response::Refused(a) => {
                assert!(name.contains("period-too-long"), "{name}: refused: {a:?}");
                assert!(matches!(a.refusal, xml::Refusal::PeriodTooLong { max: Some(_) }), "{name}: {a:?}");
            }
        }
    }
}
