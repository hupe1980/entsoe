//! Record answers of the live platform, politely, with the token kept out of every file.
//!
//! The requests are the crate's own (`Query`), sent one at a time through the system `curl`
//! with the token header on its standard input, so the token never appears in an argument, a
//! URL or a file. Each kept answer is written as `<name>_<day>_recorded-<date>.xml` with a
//! `.query` file beside it: the query string, the time, the status and four headers. Raw answers
//! stay outside the tracked files; `cargo xtask scramble --recorded` turns them into fixtures.

use crate::Result;
use entsoe::jiff::civil::Date;
use entsoe::jiff::tz::TimeZone;
use entsoe::jiff::{Span, Timestamp, ToSpan};
use entsoe::{Area, BASE_URL, Query, Resolution, TOKEN_HEADER, TimeRange};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// The pause between two requests of a run.
pub const PAUSE: Duration = Duration::from_secs(5);

/// The most requests one run may send.
pub const MAX_REQUESTS: usize = 12;

/// One planned request.
pub struct Recording {
    /// `<item>_<area>[_<variant>]`, the data item numbered as in the API guide.
    pub name: &'static str,
    /// The market day the file name carries.
    pub day: Date,
    /// The query string, from `?` on, as `Request::query` gives it.
    pub query: String,
    /// Kept as a fixture, or only measured.
    pub keep: bool,
}

/// The recordings of one run for the market day `day`.
pub fn plan(day: Date) -> Result<Vec<Recording>> {
    let one_day = TimeRange::market_day(day);
    let ahead = day.checked_add(2.years()).map_err(|e| e.to_string())?;
    let month_ago = day.checked_sub(Span::new().days(30)).map_err(|e| e.to_string())?;
    let two_months_ago = day.checked_sub(Span::new().days(61)).map_err(|e| e.to_string())?;
    let six_hours = {
        let start = TimeZone::UTC.to_timestamp(day.at(6, 0, 0, 0)).map_err(|e| e.to_string())?;
        let end = TimeZone::UTC.to_timestamp(day.at(12, 0, 0, 0)).map_err(|e| e.to_string())?;
        TimeRange::new(start, end).map_err(|e| e.to_string())?
    };
    let first =
        |q: Query| q.requests().next().map(|r| r.query().to_string()).ok_or("a query without requests");
    let rec = |name, day, q: Query, keep| -> Result<Recording> {
        Ok(Recording { name, day, query: first(q)?, keep })
    };
    let plan = vec![
        rec("12.1.D_DE-LU", day, Query::day_ahead_prices(Area::DE_LU, one_day), true)?,
        rec(
            "12.1.D_DE-LU_all-sequences",
            day,
            Query::day_ahead_prices(Area::DE_LU, one_day).all_sequences(),
            true,
        )?,
        rec("12.1.D_AT", day, Query::day_ahead_prices(Area::AT, one_day), true)?,
        rec("6.1.A_DE-LU", day, Query::actual_load(Area::DE_LU, one_day), true)?,
        rec("6.1.A_DE-LU_six-hours", day, Query::actual_load(Area::DE_LU, six_hours), true)?,
        rec("16.1.B_C_DE-LU", day, Query::generation_per_type(Area::DE_LU, one_day), true)?,
        rec(
            "6.1.A_DE-LU_period-too-long",
            two_months_ago,
            Query::actual_load(Area::DE_LU, TimeRange::market_days(two_months_ago, day))
                .max_period(Resolution::Years(1)),
            true,
        )?,
        rec(
            "12.1.D_DE-LU_no-data",
            ahead,
            Query::day_ahead_prices(Area::DE_LU, TimeRange::market_day(ahead)),
            true,
        )?,
        rec(
            "16.1.B_C_DE-LU_month",
            month_ago,
            Query::generation_per_type(Area::DE_LU, TimeRange::market_days(month_ago, day)),
            false,
        )?,
    ];
    Ok(plan)
}

/// The token from `ENTSOE_TOKEN`: letters, digits and `-` only, so it cannot inject a header.
pub fn token_from_env() -> Result<String> {
    let token =
        std::env::var("ENTSOE_TOKEN").map_err(|_| "set ENTSOE_TOKEN to your API token".to_string())?;
    check_token(&token)?;
    Ok(token)
}

fn check_token(token: &str) -> Result {
    if token.is_empty() || !token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Err("ENTSOE_TOKEN must be letters, digits and '-' only".into());
    }
    Ok(())
}

/// The market day before today, in UTC.
pub fn yesterday() -> Result<Date> {
    TimeZone::UTC.to_datetime(Timestamp::now()).date().yesterday().map_err(|e| e.to_string())
}

/// Send every recording of `plan` to `base` (the platform's URL outside tests), pausing `pause`
/// between requests, and write the kept answers into `out`. Stops at the first failure.
pub fn run(
    plan: &[Recording],
    base: &str,
    token: &str,
    out: &Path,
    pause: Duration,
    log: &mut dyn Write,
) -> Result {
    check_token(token)?;
    if plan.len() > MAX_REQUESTS {
        return Err(format!("{} requests planned, at most {MAX_REQUESTS} allowed", plan.len()));
    }
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let today = TimeZone::UTC.to_datetime(Timestamp::now()).date();
    for (i, r) in plan.iter().enumerate() {
        if i > 0 {
            std::thread::sleep(pause);
        }
        let stem = format!("{}_{}_recorded-{today}", r.name, r.day);
        record_one(r, &stem, base, token, out, log)?;
    }
    Ok(())
}

fn record_one(r: &Recording, stem: &str, base: &str, token: &str, out: &Path, log: &mut dyn Write) -> Result {
    let body_path = out.join(format!("{stem}.xml.part"));
    let head_path = out.join(format!("{stem}.headers.part"));
    let cleanup = || {
        let _ = std::fs::remove_file(&body_path);
        let _ = std::fs::remove_file(&head_path);
    };
    let url = format!("{base}{}", r.query);
    let recorded = Timestamp::now();
    let fetched = curl(&url, token, &body_path, &head_path);
    let result = fetched.and_then(|f| {
        let headers = std::fs::read_to_string(&head_path).map_err(|e| format!("{}: {e}", r.name))?;
        let body = std::fs::read(&body_path).map_err(|e| format!("{}: {e}", r.name))?;
        check_answer(r.name, f.status, &body, token)?;
        let header = |name: &str| last_header(&headers, name).unwrap_or_else(|| "-".into());
        let encoding = header("content-encoding");
        writeln!(
            log,
            "{}: {} {}, {} bytes on the wire, {} decoded, encoding {encoding}, {} ms{}",
            r.name,
            f.status,
            root(&body),
            f.wire_bytes,
            body.len(),
            f.millis,
            if r.keep { "" } else { " (measured, not kept)" }
        )
        .map_err(|e| e.to_string())?;
        if r.keep {
            let query = format!(
                "query: {}\nrecorded: {recorded:.0}\nstatus: {}\ncontent-type: {}\ncontent-disposition: {}\ncontent-length: {}\ncontent-encoding: {encoding}\n",
                r.query,
                f.status,
                header("content-type"),
                header("content-disposition"),
                header("content-length"),
            );
            std::fs::write(out.join(format!("{stem}.query")), query).map_err(|e| format!("{stem}.query: {e}"))?;
            std::fs::rename(&body_path, out.join(format!("{stem}.xml"))).map_err(|e| format!("{stem}.xml: {e}"))?;
        }
        Ok(())
    });
    cleanup();
    result
}

struct Fetched {
    status: u16,
    wire_bytes: u64,
    millis: u64,
}

/// The arguments of the curl call. The token is not among them: it goes on standard input.
fn curl_args(url: &str, body: &Path, headers: &Path) -> Vec<String> {
    let mut args: Vec<String> = [
        // No ~/.curlrc: it could add -L, -k or a proxy.
        "-q",
        "--silent",
        "--show-error",
        "--globoff",
        "--compressed",
        "--max-time",
        "120",
        "--max-filesize",
        "104857600",
        "--header",
        "@-",
        "--write-out",
        "%{http_code} %{size_download} %{time_total}",
    ]
    .map(String::from)
    .to_vec();
    if url.starts_with("https://") {
        args.extend(["--proto", "=https"].map(String::from));
    }
    args.push("--output".into());
    args.push(body.display().to_string());
    args.push("--dump-header".into());
    args.push(headers.display().to_string());
    args.push(url.into());
    args
}

fn curl(url: &str, token: &str, body: &Path, headers: &Path) -> Result<Fetched> {
    let mut child = Command::new("curl")
        .args(curl_args(url, body, headers))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("curl: {e}"))?;
    {
        let mut stdin = child.stdin.take().ok_or("curl: no stdin")?;
        writeln!(stdin, "{TOKEN_HEADER}: {token}").map_err(|e| format!("curl: {e}"))?;
    }
    let output = child.wait_with_output().map_err(|e| format!("curl: {e}"))?;
    if !output.status.success() {
        return Err(format!("curl failed: {}", String::from_utf8_lossy(&output.stderr).trim()));
    }
    let out = String::from_utf8_lossy(&output.stdout);
    let mut parts = out.split_whitespace();
    let status = parts.next().and_then(|s| s.parse().ok()).ok_or("curl: no status")?;
    let wire_bytes = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let secs: f64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    Ok(Fetched { status, wire_bytes, millis: (secs * 1000.0) as u64 })
}

fn check_answer(name: &str, status: u16, body: &[u8], token: &str) -> Result {
    if (300..400).contains(&status) || status == 429 || status >= 500 {
        return Err(format!("{name}: status {status}, stopping: {}", first_bytes(body)));
    }
    if body.windows(token.len()).any(|w| w == token.as_bytes()) {
        return Err(format!("{name}: the answer contains the token, nothing written"));
    }
    if !root(body).ends_with("MarketDocument") {
        return Err(format!("{name}: status {status}, not a platform document: {}", first_bytes(body)));
    }
    Ok(())
}

/// The root element's name, or "" when the body is not XML.
fn root(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body.get(..body.len().min(4096)).unwrap_or(body));
    let text = text.trim_start_matches('\u{feff}').trim_start();
    if !text.starts_with('<') {
        return String::new();
    }
    text.split('<')
        .skip(1)
        .find(|t| !t.starts_with('?') && !t.starts_with('!'))
        .map(|t| t.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == ':').collect())
        .unwrap_or_default()
}

fn first_bytes(body: &[u8]) -> String {
    String::from_utf8_lossy(body.get(..body.len().min(120)).unwrap_or(body)).escape_debug().to_string()
}

/// A header of the last response in a `--dump-header` file, case-insensitively.
fn last_header(dump: &str, name: &str) -> Option<String> {
    let last = dump.split("\r\n\r\n").filter(|b| !b.trim().is_empty()).last()?;
    last.lines().skip(1).find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case(name).then(|| v.trim().to_string())
    })
}

/// Where `just record` keeps raw answers: inside the ignored reference directory.
pub fn default_out() -> PathBuf {
    PathBuf::from("reference/recorded")
}

/// The platform's base URL: the only host the command sends to.
pub const BASE: &str = BASE_URL;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    const TOKEN: &str = "marker-7f3c9a21-token";

    fn day() -> Date {
        entsoe::jiff::civil::date(2026, 12, 5)
    }

    #[test]
    fn the_plan_is_the_crates_own_requests_polite_and_uniquely_named() {
        let p = plan(day()).unwrap();
        assert!(p.len() <= MAX_REQUESTS);
        assert!(PAUSE >= Duration::from_secs(5));
        let mut names: Vec<_> = p.iter().map(|r| r.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), p.len());
        assert_eq!(
            p[0].query,
            Query::day_ahead_prices(Area::DE_LU, TimeRange::market_day(day()))
                .requests()
                .next()
                .unwrap()
                .query()
        );
        assert!(p.iter().all(|r| r.query.starts_with("?documentType=") && !r.query.contains("ecurity")));
        let too_long = p.iter().find(|r| r.name.ends_with("period-too-long")).unwrap();
        assert!(too_long.query.contains("periodStart=202610"), "{}", too_long.query);
        assert!(!p.iter().find(|r| r.name.ends_with("_month")).unwrap().keep);
    }

    #[test]
    fn the_token_is_not_an_argument_and_the_host_is_fixed() {
        let args = curl_args(&format!("{BASE}?documentType=A44"), Path::new("b"), Path::new("h"));
        assert!(args.iter().all(|a| !a.contains(TOKEN)));
        assert_eq!(args[0], "-q", "no ~/.curlrc");
        assert!(args.windows(2).any(|w| w == ["--proto", "=https"]));
        assert!(!args.iter().any(|a| a == "-L" || a == "--location" || a == "-k" || a == "--insecure"));
    }

    #[test]
    fn raw_answers_land_where_git_ignores_them() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let ignored = Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["check-ignore", "-q", "--no-index"])
            // The top directory: below it may be a link to a directory elsewhere.
            .arg(default_out().components().next().unwrap().as_os_str())
            .status()
            .unwrap();
        assert!(ignored.success(), "{} must be ignored by git", default_out().display());
    }

    #[test]
    fn a_token_that_could_inject_a_header_is_refused() {
        assert!(check_token("abc\r\nX-Evil: 1").is_err());
        assert!(check_token("").is_err());
        assert!(check_token("0a1b-2c3d").is_ok());
    }

    #[test]
    fn the_last_response_headers_are_read() {
        let dump = "HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nContent-Type: text/xml\r\ncontent-encoding: gzip\r\n\r\n";
        assert_eq!(last_header(dump, "Content-Encoding").as_deref(), Some("gzip"));
        assert_eq!(last_header(dump, "content-type").as_deref(), Some("text/xml"));
    }

    /// A local server answering each request with `answer(request line)`, recording what it
    /// received.
    fn server(answer: fn(&str) -> String) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/api", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen2 = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut head = String::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    head.push_str(&line);
                }
                let reply = answer(head.lines().next().unwrap_or(""));
                seen2.lock().unwrap().push(head);
                stream.write_all(reply.as_bytes()).unwrap();
                let _ = reader.read_to_end(&mut Vec::new());
            }
        });
        (base, seen)
    }

    fn http(status: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    const ACK: &str = "<?xml version=\"1.0\"?><Acknowledgement_MarketDocument><Reason><code>999</code>\
        <text>No matching data found</text></Reason></Acknowledgement_MarketDocument>";

    fn tempdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("entsoe-record-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn files(dir: &Path) -> Vec<(String, String)> {
        let mut v: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| {
                let p = e.unwrap().path();
                (p.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&p).unwrap())
            })
            .collect();
        v.sort();
        v
    }

    #[test]
    fn a_run_sends_the_token_only_in_the_header_and_writes_it_nowhere() {
        let (base, seen) = server(|_| http("200 OK", ACK));
        let out = tempdir("ok");
        let p = plan(day()).unwrap();
        let mut log = Vec::new();
        run(&p, &base, TOKEN, &out, Duration::ZERO, &mut log).unwrap();
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), p.len(), "one request per recording, no retry");
        for head in seen.iter() {
            let (request_line, headers) = head.split_once("\r\n").unwrap();
            assert!(!request_line.contains(TOKEN), "{request_line}");
            assert!(headers.lines().any(|l| l == format!("{TOKEN_HEADER}: {TOKEN}")), "{headers}");
            assert!(headers.to_ascii_lowercase().contains("accept-encoding:"), "asks for compression");
        }
        let written = files(&out);
        let kept = p.iter().filter(|r| r.keep).count();
        assert_eq!(written.len(), 2 * kept, "an answer and a query file per kept recording, nothing else");
        for (name, text) in &written {
            assert!(!text.contains(TOKEN), "{name}");
            assert!(name.contains("_recorded-"), "{name}");
        }
        let (_, q) = written
            .iter()
            .find(|(n, _)| n.starts_with("12.1.D_DE-LU_2026-12-05") && n.ends_with(".query"))
            .unwrap();
        assert!(
            q.starts_with("query: ?documentType=A44")
                && q.contains("\nstatus: 200\n")
                && q.contains("content-type: text/xml"),
            "{q}"
        );
        let log = String::from_utf8(log).unwrap();
        assert!(!log.contains(TOKEN));
        assert_eq!(log.lines().count(), p.len());
        assert!(
            log.contains("16.1.B_C_DE-LU_month: 200 Acknowledgement_MarketDocument")
                && log.contains("(measured, not kept)"),
            "{log}"
        );
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn a_redirect_a_rate_limit_or_an_echoed_token_stops_the_run() {
        for (name, answer) in [
            (
                "redirect",
                (|_| {
                    "HTTP/1.1 302 Found\r\nLocation: http://example.org/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                }) as fn(&str) -> String,
            ),
            ("rate", |_| http("429 Too Many Requests", "slow down")),
            ("echo", |_| {
                http(
                    "200 OK",
                    &format!("<Acknowledgement_MarketDocument>{TOKEN}</Acknowledgement_MarketDocument>"),
                )
            }),
            ("html", |_| http("401 Unauthorized", "<html>no</html>")),
            ("text", |_| http("200 OK", "404 page not found")),
        ] {
            let (base, seen) = server(answer);
            let out = tempdir(name);
            let err = run(&plan(day()).unwrap(), &base, TOKEN, &out, Duration::ZERO, &mut Vec::new());
            let err = err.unwrap_err();
            assert_eq!(seen.lock().unwrap().len(), 1, "{name}: no further request");
            assert!(!err.contains(TOKEN), "{err}");
            assert!(files(&out).is_empty(), "{name}: nothing written");
            let _ = std::fs::remove_dir_all(&out);
        }
    }

    fn guide(name: &str) -> String {
        std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/guide").join(name),
        )
        .unwrap()
    }

    fn ack_with(text: &str) -> String {
        format!(
            "<Acknowledgement_MarketDocument xmlns=\"urn:iec62325.351:tc57wg16:451-1:acknowledgementdocument:7:0\">\
             <mRID>1</mRID><createdDateTime>2026-12-06T10:00:00Z</createdDateTime>\
             <Reason><code>999</code><text>{text}</text></Reason></Acknowledgement_MarketDocument>"
        )
    }

    /// From the request to the fixture: recorded, scrambled, read by the crate's reader as the
    /// fixture tests read it.
    #[test]
    fn recordings_become_fixtures_the_reader_reads() {
        use entsoe::xml::{self, Refusal, Response};
        let (base, _) = server(|line| {
            if line.contains("periodStart=202610") {
                http(
                    "400 Bad Request",
                    &ack_with(
                        "Provided time interval is larger than maximum allowed period 'P1M' for 'X:XML' export",
                    ),
                )
            } else if line.contains("periodStart=2028") {
                http("200 OK", &ack_with("No matching data found for Data item Day-ahead Prices"))
            } else if line.contains("documentType=A44") {
                http("200 OK", &guide("12.1.D_Energy_Prices.xml"))
            } else if line.contains("documentType=A65") {
                http("200 OK", &guide("6.1.A_Actual_Total_Load.xml"))
            } else {
                http("200 OK", &guide("16.1.B_C_Actual_Generation_per_Production_Type.xml"))
            }
        });
        let raw = tempdir("raw");
        let fixtures = tempdir("fixtures");
        run(&plan(day()).unwrap(), &base, TOKEN, &raw, Duration::ZERO, &mut Vec::new()).unwrap();
        crate::scramble::run(&raw, &fixtures, true).unwrap();
        let mut kinds = Vec::new();
        for (name, text) in files(&fixtures).into_iter().filter(|(n, _)| n.ends_with(".xml")) {
            assert!(Path::new(&fixtures).join(name.replace(".xml", ".query")).exists(), "{name}");
            let kind = match xml::read(text.as_bytes()).unwrap() {
                Response::Series(r) => {
                    assert!(!r.collect::<std::result::Result<Vec<_>, _>>().unwrap().is_empty(), "{name}");
                    assert_ne!(text, std::fs::read_to_string(raw.join(&name)).unwrap(), "{name}: scrambled");
                    "series"
                }
                Response::NoData(_) => "no data",
                Response::Refused(a) => {
                    assert_eq!(a.refusal, Refusal::PeriodTooLong { max: Some(Resolution::Months(1)) });
                    "refused"
                }
            };
            kinds.push(kind);
        }
        kinds.sort();
        assert_eq!(kinds, ["no data", "refused", "series", "series", "series", "series", "series", "series"]);
        let _ = std::fs::remove_dir_all(&raw);
        let _ = std::fs::remove_dir_all(&fixtures);
    }
}
