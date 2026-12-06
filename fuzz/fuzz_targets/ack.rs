//! The acknowledgement classifier on arbitrary text and statuses. Never a panic.
#![no_main]

use entsoe::xml::{self, Response};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else { return };
    let doc = format!(
        "<Acknowledgement_MarketDocument><mRID>x</mRID><Reason><code>999</code><text>{}</text></Reason></Acknowledgement_MarketDocument>",
        text.replace('<', "&lt;").replace('&', "&amp;")
    );
    if let Ok(Response::Refused(a) | Response::NoData(a)) = xml::read(doc.as_bytes()) {
        assert!(a.text.len() <= 210);
    }
});
