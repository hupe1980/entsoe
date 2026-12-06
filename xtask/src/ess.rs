//! Validate the schedule writer's outputs against ENTSO-E's ESS 2.3 DTD and XSD, with one broken
//! copy per validator that must be rejected (a validator that accepts everything proves nothing).

use crate::Result;
use std::path::{Path, PathBuf};
use std::process::Command;

/// `reference` is the directory `just reference` fills; `dir` holds the outputs (`*.xml`).
pub fn validate(reference: &Path, dir: &Path) -> Result {
    let ess = reference.join("ess/ESS V4R1 and older/schedulev2r3");
    let work = std::env::temp_dir().join(format!("entsoe-ess-{}", std::process::id()));
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let copy = |from: PathBuf, to: &str| -> Result {
        std::fs::copy(&from, work.join(to)).map(|_| ()).map_err(|e| format!("{}: {e}", from.display()))
    };
    copy(ess.join("dtd/schedule-xml.dtd"), "schedule.dtd")?;
    copy(
        reference.join("codelist89/ETSO core cmpts non namespaced and codelist/etso-core-cmpts.xsd"),
        "etso-core-cmpts.xsd",
    )?;
    copy(reference.join("codelist/CodelistV96/etso-code-lists.xsd"), "etso-code-lists.xsd")?;
    // The publisher's schema imports its components by Windows paths; resolve them locally.
    let xsd = std::fs::read_to_string(ess.join("schema/schedule-xml.xsd")).map_err(|e| e.to_string())?;
    std::fs::write(work.join("schedule.xsd"), xsd.replace("..\\..\\core\\", ""))
        .map_err(|e| e.to_string())?;

    let mut cases: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "xml"))
        .collect();
    cases.sort();
    let first = cases.first().ok_or("no schedule outputs to validate")?;
    let text = std::fs::read_to_string(first).map_err(|e| e.to_string())?;
    for (option, schema, broken) in [
        ("--dtdvalid", "schedule.dtd", text.replacen(r#" DtdRelease="3""#, "", 1)),
        (
            "--schema",
            "schedule.xsd",
            text.replacen(r#"<MessageType v="A01"/>"#, r#"<MessageType v="INVALID"/>"#, 1),
        ),
    ] {
        let run = |files: &[PathBuf]| {
            Command::new("xmllint")
                .args(["--nonet", "--noout", option])
                .arg(work.join(schema))
                .args(files)
                .output()
                .map_err(|e| format!("xmllint: {e}"))
        };
        let out = run(&cases)?;
        if !out.status.success() {
            return Err(format!("{schema}: {}", String::from_utf8_lossy(&out.stderr)));
        }
        let control = work.join("broken.xml");
        std::fs::write(&control, broken).map_err(|e| e.to_string())?;
        // xmllint exits 3 on a validation error.
        if run(&[control])?.status.code() != Some(3) {
            return Err(format!("{schema} accepted a broken schedule: the validation proves nothing"));
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    println!(
        "{} schedules valid against the ESS 2.3 DTD and XSD; both broken controls rejected",
        cases.len()
    );
    Ok(())
}
