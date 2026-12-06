//! Every point of a file as CSV rows `series,start,value`, sorted, for comparison with other
//! readers (see `oracle/`).
//!
//! ```sh
//! cargo run --example dump -- tests/fixtures/guide/12.1.D_Energy_Prices.xml
//! ```

use entsoe::xml;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("usage: dump <file>")?;
    let file = std::io::BufReader::new(std::fs::File::open(path)?);
    let mut rows = Vec::new();
    for (i, s) in xml::read(file)?.into_series()?.into_iter().enumerate() {
        for p in s.points() {
            rows.push((i, p.start, p.value.normalize()));
        }
    }
    rows.sort();
    println!("series,start,value");
    for (i, start, value) in rows {
        println!("{i},{},{value}", start.strftime("%Y-%m-%dT%H:%M:%SZ"));
    }
    Ok(())
}
