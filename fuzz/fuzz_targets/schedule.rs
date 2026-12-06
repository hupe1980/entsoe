//! The schedule writer on arbitrary ids, revisions, codes, days and quantities. Never a panic;
//! what is written is well formed and carries no caller text but checked ids and codes.
#![no_main]

use entsoe::Eic;
use entsoe::Resolution;
use entsoe::jiff::Timestamp;
use entsoe::jiff::civil::Date;
use entsoe::schedule::{Quantity, ScheduleMessage, TradeSeries, delivery_window};
use libfuzzer_sys::fuzz_target;

fn take<'a>(data: &mut &'a [u8], n: usize) -> &'a [u8] {
    let (head, tail) = data.split_at(n.min(data.len()));
    *data = tail;
    head
}

fn u64_of(data: &mut &[u8]) -> u64 {
    take(data, 8).iter().fold(0, |acc, &b| acc << 8 | u64::from(b))
}

/// Mostly a valid id, sometimes arbitrary text.
fn text(data: &mut &[u8], valid: &str) -> String {
    let n = take(data, 1).first().copied().unwrap_or(0);
    if n < 200 {
        return format!("{valid}{}", n % 10);
    }
    String::from_utf8_lossy(take(data, usize::from(n % 40))).into_owned()
}

/// Mostly in 1..=9, sometimes anything.
fn revision(data: &mut &[u8]) -> u16 {
    let n = u64_of(data);
    if n % 8 == 0 { n as u16 } else { (n % 9 + 1) as u16 }
}

fn eic(data: &mut &[u8], fallback: &str) -> Eic {
    std::str::from_utf8(take(data, 16))
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| fallback.parse().unwrap())
}

fuzz_target!(|bytes: &[u8]| {
    let mut data = bytes;
    let d = &mut data;
    let wide = take(d, 1).first().is_some_and(|b| *b > 240);
    let day_offset = (u64_of(d) % if wide { 60_000 } else { 800 }) as i64 - if wide { 30_000 } else { 400 };
    let Ok(day) = Date::new(2026, 1, 1).unwrap().checked_add(entsoe::jiff::Span::new().days(day_offset))
    else {
        return;
    };
    let sender = eic(d, "11XSUEDWESTSTRO8");
    let mut message = ScheduleMessage {
        id: text(d, "Msg"),
        revision: 9,
        sender,
        receiver: eic(d, "10XDE-EON-NETZ-C"),
        area: eic(d, "10YDE-EON------1"),
        day,
        created_at: Timestamp::from_second(u64_of(d) as i64 % 253_402_300_799)
            .unwrap_or(Timestamp::UNIX_EPOCH),
        series: Vec::new(),
    };
    for _ in 0..(take(d, 1).first().copied().unwrap_or(1) % 4) {
        let day_len =
            delivery_window(day).ok().and_then(|w| Resolution::PT15M.count(w)).unwrap_or(96) as usize;
        let len = match take(d, 1).first().copied().unwrap_or(0) {
            0..=239 => day_len,
            n => usize::from(n - 230),
        };
        let receiving = eic(d, "11XENERGIE2----H");
        let quantities = (0..len).map(|_| Quantity::from_kw(u64_of(d)).unwrap_or(Quantity::ZERO)).collect();
        let reverse = take(d, 1).first().is_some_and(|b| b % 2 == 0);
        let (delivering, receiving) = if reverse { (receiving, sender) } else { (sender, receiving) };
        message.series.push(TradeSeries {
            id: text(d, "S"),
            revision: revision(d),
            delivering,
            receiving,
            quantities,
        });
    }
    message.revision = revision(d);
    if let Ok(xml) = message.to_xml() {
        // Only the fixed markup has tags: 14 in the header, 16 per series, 4 per quarter hour.
        let intervals: usize = message.series.iter().map(|s| s.quantities.len()).sum();
        assert_eq!(xml.matches('<').count(), 4 * intervals + 16 * message.series.len() + 14);
        assert_eq!(xml.matches('>').count(), xml.matches('<').count());
        assert!(!xml.contains('&'));
    }
});
