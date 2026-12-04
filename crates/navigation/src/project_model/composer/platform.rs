//! Distinguish PHP runtime checks from the declarations distributed by the active language server.

use super::super::capture;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    process::{Command, Stdio},
};

pub(super) fn enrich(root: &Path, member: &str, packages: &mut BTreeMap<String, Value>) {
    if let Some(runtime) = interpreter(root) {
        if let Some(php) = packages.get_mut("php") {
            php["version"] = runtime["version"].clone();
            php["installed"] = json!(true);
            php["interpreter"] = runtime.clone();
        }
        if let Some(project) = packages.get_mut(member) {
            project["interpreter"] = runtime;
        }
    }
    if !packages
        .values()
        .any(|p| p["origin"] == "extension" || p["origin"] == "runtime")
    {
        return;
    }
    if root.join("composer.lock").is_file()
        && let Ok((status, bytes)) = capture(
            Command::new("composer")
                .current_dir(root)
                .env("COMPOSER_DISABLE_NETWORK", "1")
                .env("GIT_OPTIONAL_LOCKS", "0")
                .args([
                    "check-platform-reqs",
                    "--lock",
                    "--format=json",
                    "--no-plugins",
                    "--no-scripts",
                    "--no-interaction",
                ]),
        )
        && matches!(status.code(), Some(0..=2))
        && let Ok(rows) = serde_json::from_slice::<Vec<Value>>(&bytes)
    {
        for row in rows {
            let Some(package) = row["name"].as_str().and_then(|name| packages.get_mut(name)) else {
                continue;
            };
            let Some(state) = row["status"]
                .as_str()
                .filter(|s| matches!(*s, "success" | "missing" | "failed"))
            else {
                continue;
            };
            package["platformStatus"] = json!(state);
            package["installed"] = json!(state != "missing");
            if state != "missing"
                && let Some(version) = row["version"].as_str()
            {
                package["version"] = json!(version);
            }
        }
    }
    let Some(server) = std::env::var_os("QIWE_LANGUAGE_SERVER_PACKAGE").filter(|s| !s.is_empty())
    else {
        return;
    };
    let Ok(entries) = fs::read_dir(Path::new(&server).join("lib/stub")) else {
        return;
    };
    for entry in entries.flatten() {
        let folder = entry.path();
        if !folder.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let key = if name == "core" {
            "php".to_owned()
        } else {
            format!("ext-{name}")
        };
        let Some(package) = packages.get_mut(&key) else {
            continue;
        };
        let Ok(files) = fs::read_dir(&folder) else {
            continue;
        };
        let mut files: Vec<_> = files
            .flatten()
            .map(|f| f.path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "php"))
            .collect();
        files.sort();
        if let Some(source) = files.first() {
            package["source"] = json!(source);
            package["sourceKind"] = json!("stub");
            package["sourceRoots"] = json!([folder]);
        }
    }
}

/// Composer can run under a different PHP executable from the first one on PATH.
fn interpreter(root: &Path) -> Option<Value> {
    if let Ok(output) = Command::new("composer")
        .current_dir(root)
        .args([
            "--no-plugins",
            "--no-scripts",
            "--no-interaction",
            "--no-ansi",
            "--version",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .output()
        && output.status.success()
        && let Some(runtime) = composer_interpreter(&String::from_utf8_lossy(&output.stderr))
    {
        return Some(runtime);
    }
    let (status, output) = capture(Command::new("php").current_dir(root).args([
        "-n",
        "-r",
        "echo json_encode(['version'=>PHP_VERSION,'executable'=>PHP_BINARY]);",
    ]))
    .ok()?;
    let value: Value = serde_json::from_slice(&output).ok()?;
    (status.success()
        && value["version"].as_str().is_some_and(|v| !v.is_empty())
        && value["executable"]
            .as_str()
            .is_some_and(|p| Path::new(p).is_absolute()))
    .then_some(value)
}

fn composer_interpreter(output: &str) -> Option<Value> {
    output.lines().find_map(|line| {
        let (version, path) = line.trim().strip_prefix("PHP version ")?.split_once(" (")?;
        let path = Path::new(path.strip_suffix(')')?);
        (!version.is_empty() && path.is_absolute())
            .then(|| json!({"version":version,"executable":path}))
    })
}
