//! Maintainer tools for entsoe.
//!
//! - `cargo xtask codegen [--check]`: the code lists from ENTSO-E's code list XSD and the area
//!   constants from `schemas/areas.toml` and ENTSO-E's EIC list.
//! - `cargo xtask scramble [--recorded] <in-dir> <out-dir>`: replace every value of every answer
//!   in `<in-dir>`, keep everything else byte-identical. With `--recorded`, acknowledgements and
//!   `.query` files are copied as they are.
//! - `cargo xtask record [--day YYYY-MM-DD] [<out-dir>]`: record the release fixtures from the
//!   live platform with the token in `ENTSOE_TOKEN`, raw, into `<out-dir>` (default
//!   `reference/recorded`, ignored by git).
//! - `cargo xtask schedule-valid <reference-dir> <dir>`: validate the schedule writer's outputs
//!   in `<dir>` against ENTSO-E's ESS 2.3 DTD and XSD, with a broken control per validator.
//! - `cargo xtask validate <xsd-dir> <dir>`: validate every answer in `<dir>` against the
//!   ENTSO-E XSD package with `xmllint`.

mod codegen;
mod ess;
mod record;
mod scramble;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("codegen") => codegen::run(args.iter().any(|a| a == "--check")),
        Some("scramble") => {
            let recorded = args.iter().any(|a| a == "--recorded");
            let dirs: Vec<&String> = args.iter().skip(1).filter(|a| !a.starts_with("--")).collect();
            match dirs.as_slice() {
                [input, output] => scramble::run(input.as_ref(), output.as_ref(), recorded),
                _ => Err("usage: cargo xtask scramble [--recorded] <in-dir> <out-dir>".into()),
            }
        }
        Some("record") => record(&args[1..]),
        Some("schedule-valid") => match (args.get(1), args.get(2)) {
            (Some(reference), Some(dir)) => ess::validate(reference.as_ref(), dir.as_ref()),
            _ => Err("usage: cargo xtask schedule-valid <reference-dir> <dir>".into()),
        },
        Some("validate") => match (args.get(1), args.get(2)) {
            (Some(xsd), Some(dir)) => scramble::validate(xsd.as_ref(), dir.as_ref()),
            _ => Err("usage: cargo xtask validate <xsd-dir> <dir>".into()),
        },
        _ => Err("usage: cargo xtask (codegen [--check] | scramble [--recorded] <in> <out> | \
                 record [--day YYYY-MM-DD] [<out>] | schedule-valid <reference> <dir> | \
                 validate <xsd-dir> <dir>)"
            .into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `record [--day YYYY-MM-DD] [<out-dir>]`: the host and the pause are fixed, not options.
fn record(args: &[String]) -> Result {
    let mut day = None;
    let mut out = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--day" => {
                let d = it.next().ok_or("--day needs a date")?;
                day = Some(d.parse().map_err(|e| format!("--day {d}: {e}"))?);
            }
            other if other.starts_with("--") => return Err(format!("unknown option {other}")),
            other => out = Some(std::path::PathBuf::from(other)),
        }
    }
    let token = record::token_from_env()?;
    let day = match day {
        Some(d) => d,
        None => record::yesterday()?,
    };
    let out = out.unwrap_or_else(record::default_out);
    let plan = record::plan(day)?;
    println!(
        "recording {} answers for the market day {day} into {}, {} s apart",
        plan.len(),
        out.display(),
        record::PAUSE.as_secs()
    );
    record::run(&plan, record::BASE, &token, &out, record::PAUSE, &mut std::io::stdout())
}

type Result<T = ()> = std::result::Result<T, String>;
