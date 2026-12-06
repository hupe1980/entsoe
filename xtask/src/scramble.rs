//! Scramble the values of real platform answers, and validate answers against the XSDs.
//!
//! Every leaf element inside a `<Point>` other than `position` holds a value (`quantity`,
//! `price.amount`, `secondaryQuantity`, `procurement_Price.amount`, …). Its text is replaced by a
//! number derived from a hash of (file name, element index) with the same sign, the same number
//! of integer digits and the same scale. Zero stays zero. Every other byte stays as it was, so
//! the structure, the times, the codes and the positions are the platform's own.

use crate::Result;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

const ROOTS: &[&str] = &["Publication_MarketDocument", "GL_MarketDocument"];
const ACK: &str = "Acknowledgement_MarketDocument";

const NOTICE: &str = "\
These files are the example answers of the ENTSO-E Transparency Platform's RESTful API guide
(the Publication and Generation-Load documents), with every value inside a <Point> other than
its position replaced by `cargo xtask scramble`.

The replacement keeps each value's sign, number of integer digits and scale; zero stays zero.
It is derived from a hash of the file name and the element's index, not from the original value,
so the original cannot be recovered. Structure, times, codes, identifiers and positions are the
platform's own, byte for byte.

The values are therefore not ENTSO-E data and must not be used as such. SOURCE.sha256 holds the
SHA-256 of each original file, to show which answer each fixture came from.
";

const NOTICE_RECORDED: &str = "\
These files are answers of the ENTSO-E Transparency Platform's RESTful API, recorded with
`cargo xtask record` on the date in their name. In each series answer (Publication and
Generation-Load documents) every value inside a <Point> other than its position was replaced by
`cargo xtask scramble --recorded`. Acknowledgements carry no values and are kept as answered.

Beside each answer, its .query file holds the query string that produced it (without the token),
the time of recording, the HTTP status and the Content-Type, Content-Disposition, Content-Length
and Content-Encoding headers.

The replacement keeps each value's sign, number of integer digits and scale; zero stays zero.
It is derived from a hash of the file name and the element's index, not from the original value,
so the original cannot be recovered. Structure, times, codes, identifiers and positions are the
platform's own, byte for byte.

The values are therefore not ENTSO-E data and must not be used as such. SOURCE.sha256 holds the
SHA-256 of each original answer, to show which answer each fixture came from.
";

/// Scramble every answer in `input` into `output`. With `recorded`, acknowledgements and `.query`
/// files are copied unchanged and the notice says the answers were recorded.
pub fn run(input: &Path, output: &Path, recorded: bool) -> Result {
    std::fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    let mut names: Vec<_> = std::fs::read_dir(input)
        .map_err(|e| format!("{}: {e}", input.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "xml" || recorded && x == "query"))
        .collect();
    names.sort();
    let mut sums = String::new();
    let mut count = 0;
    for path in names {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path.file_name().and_then(|n| n.to_str()).ok_or("bad file name")?;
        if path.extension().is_some_and(|x| x == "query") {
            std::fs::write(output.join(name), &text).map_err(|e| format!("{name}: {e}"))?;
            continue;
        }
        let out = if ROOTS.iter().any(|r| root_is(&text, r)) {
            scramble(name, &text)?
        } else if recorded && root_is(&text, ACK) {
            text.clone()
        } else {
            continue;
        };
        std::fs::write(output.join(name), out).map_err(|e| format!("{name}: {e}"))?;
        writeln!(sums, "{}  {name}", hex(&Sha256::digest(text.as_bytes()))).ok();
        count += 1;
    }
    std::fs::write(output.join("SOURCE.sha256"), sums).map_err(|e| e.to_string())?;
    std::fs::write(output.join("NOTICE"), if recorded { NOTICE_RECORDED } else { NOTICE })
        .map_err(|e| e.to_string())?;
    println!("scrambled {count} answers into {}", output.display());
    Ok(())
}

fn root_is(text: &str, root: &str) -> bool {
    text.split('<')
        .skip(1)
        .find(|t| !t.starts_with('?') && !t.starts_with('!'))
        .is_some_and(|t| t.starts_with(root) && t[root.len()..].starts_with([' ', '>', '\n', '\r', '\t']))
}

/// Replace the value text of every leaf element inside a `<Point>`, except `position`.
pub fn scramble(name: &str, text: &str) -> Result<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut index: u64 = 0;
    while let Some(open) = rest.find("<Point>") {
        let close = rest[open..].find("</Point>").ok_or_else(|| format!("{name}: unclosed <Point>"))? + open;
        out.push_str(&rest[..open]);
        let mut point = &rest[open..close];
        while let Some(lt) = point.find('<') {
            out.push_str(&point[..lt]);
            point = &point[lt..];
            let gt = point.find('>').ok_or_else(|| format!("{name}: unclosed tag"))?;
            let tag = &point[1..gt];
            out.push_str(&point[..=gt]);
            point = &point[gt + 1..];
            if tag.starts_with('/') || tag == "Point" || tag == "position" || tag.ends_with('/') {
                continue;
            }
            let end = point.find('<').ok_or_else(|| format!("{name}: no end tag for {tag}"))?;
            let value = &point[..end];
            if !point[end..].starts_with("</") {
                continue; // not a leaf
            }
            out.push_str(&replace(name, index, value.trim()).map(|v| {
                let lead = &value[..value.len() - value.trim_start().len()];
                let trail = &value[value.trim_end().len()..];
                format!("{lead}{v}{trail}")
            })?);
            index += 1;
            point = &point[end..];
        }
        out.push_str(point);
        rest = &rest[close..];
    }
    out.push_str(rest);
    Ok(out)
}

fn replace(name: &str, index: u64, value: &str) -> Result<String> {
    let (sign, digits) = match value.strip_prefix('-') {
        Some(d) => ("-", d),
        None => ("", value.strip_prefix('+').unwrap_or(value)),
    };
    let (int, frac) = digits.split_once('.').unwrap_or((digits, ""));
    if int.is_empty() && frac.is_empty() || !int.chars().chain(frac.chars()).all(|c| c.is_ascii_digit()) {
        return Err(format!("{name}: value {value:?} is not a decimal"));
    }
    if int.chars().chain(frac.chars()).all(|c| c == '0') {
        return Ok(value.to_string());
    }
    // Redraw until the value differs: a value left as it was by chance cannot be told from one
    // that was never replaced. Three digits of the same draw differ in at most a few attempts.
    for attempt in 0u32..64 {
        let v = draw(name, index, attempt, sign, int, frac, digits.contains('.'));
        if v != value {
            return Ok(v);
        }
    }
    Err(format!("{name}: value {value:?} could not be replaced"))
}

fn draw(name: &str, index: u64, attempt: u32, sign: &str, int: &str, frac: &str, dot: bool) -> String {
    let mut hasher = Sha256::new();
    hasher.update(name.as_bytes());
    hasher.update(index.to_le_bytes());
    if attempt > 0 {
        hasher.update(attempt.to_le_bytes());
    }
    let hash = hasher.finalize();
    let mut stream = hash.iter().cycle().map(|b| b % 10);
    let mut next = || stream.next().unwrap_or(0);
    let mut new_int = String::new();
    let int_zero = int.chars().all(|c| c == '0');
    for i in 0..int.len() {
        let d = if int_zero {
            0
        } else if i == 0 && int.len() > 1 {
            1 + next() % 9
        } else {
            next()
        };
        new_int.push(char::from(b'0' + d));
    }
    let mut new_frac: String = (0..frac.len()).map(|_| char::from(b'0' + next())).collect();
    if int_zero && new_frac.chars().all(|c| c == '0') {
        new_frac.pop();
        new_frac.push('1');
    }
    let mut v = format!("{sign}{new_int}");
    if dot {
        v.push('.');
        v.push_str(&new_frac);
    }
    v
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        write!(s, "{b:02x}").ok();
        s
    })
}

/// Validate every `.xml` in `dir` with `xmllint` against the XSD in `xsd_dir` whose target
/// namespace is the document's default namespace.
pub fn validate(xsd_dir: &Path, dir: &Path) -> Result {
    let xsds: Vec<(String, std::path::PathBuf)> = std::fs::read_dir(xsd_dir)
        .map_err(|e| format!("{}: {e}", xsd_dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "xsd"))
        .filter_map(|p| {
            let text = std::fs::read_to_string(&p).ok()?;
            let ns = attr(&text, "targetNamespace=\"")?;
            Some((ns, p))
        })
        .collect();
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "xml"))
        .collect();
    files.sort();
    let mut failed = Vec::new();
    for f in &files {
        let text = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let ns = attr(&text, "xmlns=\"").ok_or_else(|| format!("{}: no default namespace", f.display()))?;
        let xsd = xsds
            .iter()
            .find(|(n, _)| *n == ns)
            .map(|(_, p)| p)
            .ok_or_else(|| format!("{}: no XSD for {ns}", f.display()))?;
        let status = Command::new("xmllint")
            .args(["--noout", "--nonet", "--schema"])
            .arg(xsd)
            .arg(f)
            .output()
            .map_err(|e| format!("xmllint: {e}"))?;
        if !status.status.success() {
            eprint!("{}", String::from_utf8_lossy(&status.stderr));
            failed.push(f.display().to_string());
        }
    }
    if failed.is_empty() {
        println!("{} documents valid", files.len());
        Ok(())
    } else {
        Err(format!("invalid: {}", failed.join(", ")))
    }
}

fn attr(text: &str, key: &str) -> Option<String> {
    let start = text.find(key)? + key.len();
    let end = text[start..].find('"')? + start;
    Some(text[start..end].to_string())
}

#[cfg(test)]
mod tests {
    use super::scramble;

    const DOC: &str = "<Doc><mRID>keep-1</mRID><Period><resolution>PT60M</resolution>\
        <Point><position>1</position><price.amount>104.90</price.amount></Point>\
        <Point><position>2</position><quantity>-12</quantity><price.amount>0.00</price.amount></Point>\
        <Point><position>3</position><quantity> 7345 </quantity></Point></Period></Doc>";

    fn values(text: &str) -> Vec<String> {
        ["price.amount", "quantity"]
            .iter()
            .flat_map(|t| {
                let open = format!("<{t}>");
                text.split(open.as_str())
                    .skip(1)
                    .map(|v| v.split('<').next().unwrap_or("").to_string())
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// Everything but the values inside a Point, with each value replaced by its shape.
    fn skeleton(text: &str) -> String {
        let mut out = text.to_string();
        for v in values(text) {
            let shape: String = v.chars().map(|c| if c.is_ascii_digit() { '9' } else { c }).collect();
            out = out.replacen(&format!(">{v}<"), &format!(">{shape}<"), 1);
        }
        out
    }

    #[test]
    fn values_change_and_nothing_else_does() {
        let out = scramble("x.xml", DOC).unwrap();
        for (a, b) in values(DOC).iter().zip(values(&out)) {
            let zero = a.trim().chars().all(|c| c == '0' || c == '.');
            assert!(if zero { *a == b } else { *a != b }, "{a} -> {b}");
        }
        assert_eq!(skeleton(DOC), skeleton(&out), "structure, positions, signs, scale and spacing are kept");
        assert!(out.contains("<mRID>keep-1</mRID>") && out.contains("<position>3</position>"));
    }

    #[test]
    fn recorded_mode_scrambles_series_and_keeps_acknowledgements_and_queries() {
        let dir = std::env::temp_dir().join(format!("entsoe-scramble-{}", std::process::id()));
        let (input, output) = (dir.join("in"), dir.join("out"));
        std::fs::create_dir_all(&input).unwrap();
        let series = format!("<Publication_MarketDocument>{DOC}</Publication_MarketDocument>");
        let ack = "<Acknowledgement_MarketDocument><Reason><code>999</code></Reason></Acknowledgement_MarketDocument>";
        std::fs::write(input.join("a.xml"), &series).unwrap();
        std::fs::write(input.join("b.xml"), ack).unwrap();
        std::fs::write(input.join("a.query"), "query: ?documentType=A44\n").unwrap();
        super::run(&input, &output, true).unwrap();
        let read = |n: &str| std::fs::read_to_string(output.join(n)).unwrap();
        assert_eq!(read("a.xml"), scramble("a.xml", &series).unwrap());
        assert_ne!(read("a.xml"), series);
        assert_eq!(read("b.xml"), ack);
        assert_eq!(read("a.query"), "query: ?documentType=A44\n");
        assert!(read("NOTICE").contains("recorded"));
        assert_eq!(read("SOURCE.sha256").lines().count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scrambling_is_deterministic_per_file_name() {
        assert_eq!(scramble("x.xml", DOC).unwrap(), scramble("x.xml", DOC).unwrap());
        assert_ne!(scramble("x.xml", DOC).unwrap(), scramble("y.xml", DOC).unwrap());
    }
}
