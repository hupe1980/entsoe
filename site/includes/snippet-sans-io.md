```rust
use entsoe::{xml, Area, Query, TOKEN_HEADER};

let query = Query::actual_load(Area::FR, january);
for request in query.requests() {
    // Any HTTP client; the token in the header.
    let body = http_get(request.url(), TOKEN_HEADER, &token)?;
    for series in xml::read(&body[..])?.into_series()? {
        println!("{:?}: {} points", series.flow(), series.points().count());
    }
}
```
