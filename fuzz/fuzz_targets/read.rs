//! Arbitrary bytes through the reader: every series, every point, clipping. Never a panic.
#![no_main]

use entsoe::xml::{self, Limits, Response};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let limits = Limits::default().max_points(100_000);
    let Ok(Response::Series(reader)) = xml::read_with(data, limits) else { return };
    for series in reader {
        let Ok(s) = series else { return };
        let _ = s.flow();
        let _ = s.gaps().count();
        let mut first = None;
        for p in s.points() {
            assert!(p.start < p.end);
            first.get_or_insert(p.start);
        }
        if let (Some(start), Some(r)) = (first, s.resolution()) {
            if let Some(end) = r.advance(start, 3) {
                if let Ok(range) = entsoe::TimeRange::new(start, end) {
                    if let Some(c) = s.clip(range) {
                        assert!(c.points().all(|p| range.contains(p.start)));
                    }
                }
            }
        }
    }
});
