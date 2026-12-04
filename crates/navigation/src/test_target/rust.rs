//! Use the Rust analyzer's Cargo target, test identity and project environment.
use super::{Position, Request, same_file};
use serde_json::{Value, json};
use std::path::Path;

pub(super) fn target(req: &Request, root: &Path) -> Option<Value> {
    req.response
        .as_array()?
        .iter()
        .find_map(|item| runnable(req, root, item))
}

fn runnable(req: &Request, root: &Path, item: &Value) -> Option<Value> {
    let at = &item["location"];
    let args = &item["args"];
    if item["kind"] != "cargo"
        || !same_file(&at["targetUri"], &req.file)
        || !args["overrideCargo"].is_null()
    {
        return None;
    }
    let start: Position = serde_json::from_value(at["targetRange"]["start"].clone()).ok()?;
    let end: Position = serde_json::from_value(at["targetRange"]["end"].clone()).ok()?;
    let directory = Path::new(args["cwd"].as_str()?);
    if !(start..=end).contains(&req.position) || !directory.starts_with(root) {
        return None;
    }
    let mut cargo: Vec<String> = serde_json::from_value(args["cargoArgs"].clone()).ok()?;
    let mut binary: Vec<String> = serde_json::from_value(args["executableArgs"].clone()).ok()?;
    let test_name = || binary.iter().find(|arg| !arg.starts_with('-')).cloned();
    let (format, name) = match cargo.first()?.as_str() {
        "test" if cargo.iter().any(|s| s == "--doc") => {
            let symbol = test_name()?;
            let line = doc_block(&req.text, start.line, end.line, req.position.line)?;
            let name = format!("{symbol} (line {line})");
            let filter = binary.iter_mut().find(|v| **v == symbol)?;
            // Rustdoc splits harness arguments on whitespace. The editor verifies this filter before execution.
            *filter = format!("{line})");
            ("rust-doc", name)
        }
        "test" if binary.iter().any(|a| a == "--exact") => ("libtest", test_name()?),
        "run" => {
            let target = cargo
                .windows(2)
                .find(|v| matches!(v[0].as_str(), "--example" | "--bin"))?;
            ("executable", target[1].clone())
        }
        _ => return None,
    };
    if !req.build_names.is_empty() {
        cargo.extend(["--features".into(), req.build_names.join(",")]);
    }
    if !binary.is_empty() {
        cargo.push("--".into());
        cargo.extend(binary);
    }
    Some(
        json!({"name":name,"program":"cargo","format":format,"directory":directory,"arguments":cargo,"environment":args.get("environment").cloned().unwrap_or_else(||json!({}))}),
    )
}

/// Rustdoc includes the opening fence's one-based source line in the harness name.
fn doc_block(text: &str, start: u32, end: u32, caret: u32) -> Option<u32> {
    let mut opened: Option<(u32, usize, bool)> = None;
    let mut blocks = Vec::new();
    for (number, line) in text
        .lines()
        .enumerate()
        .skip(start as usize)
        .take(end.saturating_sub(start).saturating_add(1) as usize)
    {
        let line = line.trim_start();
        let Some(content) = line
            .strip_prefix("///")
            .or_else(|| line.strip_prefix("//!"))
        else {
            continue;
        };
        let content = content.trim();
        let fence = content.bytes().take_while(|b| *b == b'`').count();
        if fence < 3 {
            continue;
        }
        let flags = content[fence..].trim();
        let number = u32::try_from(number).ok()?;
        if let Some((first, width, rust)) = opened {
            if flags.is_empty() && fence >= width {
                if (first..=number).contains(&caret) {
                    return rust.then_some(first + 1);
                }
                if rust {
                    blocks.push(first);
                }
                opened = None;
            }
        } else {
            let rust = flags.split([',', ' ', '\t']).all(|flag| {
                matches!(
                    flag,
                    "" | "rust" | "should_panic" | "compile_fail" | "no_run" | "standalone_crate"
                ) || flag.starts_with("edition")
                    || flag.starts_with('E')
            });
            opened = Some((number, fence, rust));
        }
    }
    match blocks.as_slice() {
        [line] => Some(line + 1),
        _ => None,
    }
}
