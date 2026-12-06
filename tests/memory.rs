//! The reader holds one series at a time: reading a document of 100 series keeps peak
//! allocation below two series plus 1 MiB, whatever the document's size.
#![allow(unsafe_code, reason = "a global allocator is an unsafe trait")]
#![allow(clippy::unwrap_used, clippy::arithmetic_side_effects, clippy::panic)]

use entsoe::xml::{self, Response};
use std::alloc::{GlobalAlloc, Layout, System};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Counting;
static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let now = CURRENT.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
        PEAK.fetch_max(now, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        CURRENT.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

const POINTS: usize = 2_976; // 31 days at PT15M

fn write_document(path: &std::path::Path) {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    write!(
        f,
        "<GL_MarketDocument xmlns=\"urn:iec62325.351:tc57wg16:451-6:generationloaddocument:3:0\">\
         <mRID>m</mRID><type>A65</type>"
    )
    .unwrap();
    for i in 0..100 {
        write!(
            f,
            "<TimeSeries><mRID>{i}</mRID><businessType>A04</businessType>\
             <outBiddingZone_Domain.mRID codingScheme=\"A01\">10YFR-RTE------C</outBiddingZone_Domain.mRID>\
             <Period><timeInterval><start>2025-12-31T23:00Z</start><end>2026-01-31T23:00Z</end></timeInterval>\
             <resolution>PT15M</resolution>"
        )
        .unwrap();
        for p in 1..=POINTS {
            write!(f, "<Point><position>{p}</position><quantity>{}.25</quantity></Point>", 40_000 + p)
                .unwrap();
        }
        write!(f, "</Period></TimeSeries>").unwrap();
    }
    write!(f, "</GL_MarketDocument>").unwrap();
}

#[test]
fn peak_memory_is_one_series_not_the_document() {
    let path = std::env::temp_dir().join(format!("entsoe-memory-{}.xml", std::process::id()));
    write_document(&path);
    let size = std::fs::metadata(&path).unwrap().len();
    assert!(size > 20_000_000, "the document is large: {size}");

    let base = CURRENT.load(Ordering::Relaxed);
    PEAK.store(base, Ordering::Relaxed);
    let file = std::io::BufReader::new(std::fs::File::open(&path).unwrap());
    let Response::Series(reader) = xml::read(file).unwrap() else { panic!("not a series document") };
    let mut count = 0;
    for s in reader {
        let s = s.unwrap();
        assert_eq!(s.points().count(), POINTS);
        count += 1;
    }
    let peak = PEAK.load(Ordering::Relaxed) - base;
    std::fs::remove_file(&path).ok();
    assert_eq!(count, 100);
    // One series holds POINTS (position, value) pairs of 20 bytes, with Vec growth up to twice.
    let series = POINTS * 20 * 2;
    assert!(peak < 2 * series + (1 << 20), "peak {peak} bytes");
}
