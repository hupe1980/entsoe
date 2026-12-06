//! Every `FromStr` of the value types, and the resolution arithmetic. Never a panic.
#![no_main]

use entsoe::jiff::Timestamp;
use entsoe::{Area, BusinessType, Code, DocumentType, Eic, PsrType, Resolution, TimeRange};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(s) = std::str::from_utf8(data) else { return };
    let _ = s.parse::<Code>();
    let _ = s.parse::<Eic>().map(|e| e.has_valid_check_char());
    let _ = s.parse::<Area>();
    let _ = s.parse::<PsrType>().map(|p| p.to_string());
    let _ = s.parse::<BusinessType>();
    let _ = s.parse::<DocumentType>();
    if let Ok(r) = s.parse::<Resolution>() {
        assert_eq!(r.to_string().parse::<Resolution>(), Ok(r));
        let n = u32::from(data.first().copied().unwrap_or(0));
        for seconds in [0, 1_767_222_000, -1_000_000_000_000, 253_402_300_000] {
            if let Ok(t) = Timestamp::from_second(seconds) {
                let _ = r.advance(t, n);
                if let Some(end) = r.advance(t, n.max(1)) {
                    if let Ok(range) = TimeRange::new(t, end) {
                        let _ = r.count(range);
                        let _ = range.split(r).take(1000).count();
                    }
                }
            }
        }
    }
});
