//! The sans-IO layers with any HTTP stack: build the requests, send them yourself with the token
//! in a header, read the answers.
//!
//! ```sh
//! cargo run --example sans_io -- tests/fixtures/guide/12.1.D_Energy_Prices.xml   # a file
//! ENTSOE_TOKEN=… cargo run --example sans_io                                     # live, with ureq
//! ```

use entsoe::jiff::civil::date;
use entsoe::xml::{self, Response};
use entsoe::{Area, Query, TOKEN_HEADER, TimeRange};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(path) = std::env::args().nth(1) {
        let file = std::io::BufReader::new(std::fs::File::open(path)?);
        return print(xml::read(file)?);
    }
    let token = std::env::var("ENTSOE_TOKEN").map_err(|_| "give a file, or set ENTSOE_TOKEN")?;
    let query = Query::day_ahead_prices(Area::DE_LU, TimeRange::market_day(date(2026, 12, 5)));
    for request in query.requests() {
        // The token goes in the header, never in the URL.
        let mut answer = ureq::get(request.url())
            .header(TOKEN_HEADER, &token)
            .config()
            .http_status_as_error(false)
            .build()
            .call()?;
        print(xml::read(std::io::BufReader::new(answer.body_mut().as_reader()))?)?;
    }
    Ok(())
}

fn print<R: std::io::BufRead>(response: Response<R>) -> Result<(), Box<dyn std::error::Error>> {
    match response {
        Response::Series(reader) => {
            println!("document {} ({})", reader.document().mrid, reader.document().document_type);
            for series in reader {
                let s = series?;
                println!(
                    "series {}: {} {:?} sequence {:?} psr {:?} in {:?} out {:?}, {}",
                    s.mrid,
                    s.business_type,
                    s.flow(),
                    s.sequence,
                    s.psr_type,
                    s.in_domain,
                    s.out_domain,
                    s.measure.map(|m| m.to_string()).unwrap_or_default(),
                );
                for p in s.points() {
                    println!("  {} {} {}", p.start, p.end, p.value);
                }
            }
        }
        Response::NoData(_) => println!("no data"),
        Response::Refused(a) => println!("refused: {} ({:?})", a.text, a.refusal),
    }
    println!("{}", entsoe::ATTRIBUTION);
    Ok(())
}
