//! Read Cargo's resolved package identities, including renamed and target-specific dependencies.

use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, Read},
    path::Path,
    process::Command,
};

pub(super) fn load(directory: &Path, features: &str) -> io::Result<Value> {
    let metadata = |extra: &[&str]| -> io::Result<Value> {
        let mut command = Command::new("cargo");
        command.args(["metadata", "--format-version=1", "--frozen"]);
        if !features.is_empty() {
            command.arg(format!("--features={features}"));
        }
        let bytes = super::output(
            command
                .args(extra)
                .current_dir(directory)
                .env("RUSTUP_AUTO_INSTALL", "0")
                .env("RUSTC_WRAPPER", "")
                .env("RUSTC_WORKSPACE_WRAPPER", ""),
        )?;
        Ok(serde_json::from_slice(&bytes)?)
    };
    let mut model = match metadata(&[]) {
        Ok(metadata) => graph(&metadata)?,
        Err(error) => {
            let metadata = metadata(&["--no-deps"])?;
            let root = Path::new(
                metadata["workspace_root"]
                    .as_str()
                    .ok_or(io::ErrorKind::InvalidData)?,
            );
            if root.join("Cargo.lock").exists() {
                return Err(error);
            }
            declarations(&metadata)?
        }
    };
    let tool = |args: &[&str]| {
        let bytes = super::output(
            Command::new("rustc")
                .args(args)
                .current_dir(directory)
                .env("RUSTUP_AUTO_INSTALL", "0"),
        )
        .ok()?;
        String::from_utf8(bytes).ok()
    };
    if let Some(root) = tool(&["--print", "sysroot"]) {
        let library = Path::new(root.trim()).join("lib/rustlib/src/rust/library");
        let version = tool(&["--version"]).unwrap_or_default();
        let version = version.split_whitespace().nth(1).unwrap_or("");
        for name in ["std", "core", "alloc", "proc_macro", "test"] {
            let path = library.join(name);
            let source = path.join("src/lib.rs");
            let manifest = path.join("Cargo.toml");
            let id = format!("sysroot:{name}");
            model["packages"][id] = json!({"name":name,"version":version,"origin":"standard","dependencies":[],
                "manifest":manifest.is_file().then_some(manifest),"source":source.is_file().then_some(source),
                "sourceRoots":path.is_dir().then_some(path).into_iter().collect::<Vec<_>>()});
        }
    }
    Ok(model)
}

/// Keep every entry point, including targets unavailable with the selected features.
fn targets(package: &Value) -> io::Result<Vec<Value>> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidData);
    let mut entries = Vec::new();
    for target in package["targets"].as_array().ok_or_else(invalid)? {
        for kind in target["kind"].as_array().ok_or_else(invalid)? {
            entries.push(json!({
                "kind": kind, "name": target["name"], "source": target["src_path"],
                "edition": target["edition"], "requires": target["required-features"]
            }));
        }
    }
    Ok(entries)
}

/// A new workspace can declare dependencies before Cargo selects any versions.
fn declarations(metadata: &Value) -> io::Result<Value> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidData);
    let members = metadata["workspace_members"]
        .as_array()
        .ok_or_else(invalid)?;
    let mut packages = BTreeMap::new();
    for member in metadata["packages"].as_array().ok_or_else(invalid)? {
        let id = member["id"].as_str().ok_or_else(invalid)?;
        let mut edges = vec![];
        for (index, dependency) in member["dependencies"]
            .as_array()
            .ok_or_else(invalid)?
            .iter()
            .enumerate()
        {
            let name = dependency["name"].as_str().ok_or_else(invalid)?;
            let key = format!("declared:{id}:{index}");
            let origin = if dependency["path"].is_string() {
                "local"
            } else if dependency["source"]
                .as_str()
                .is_some_and(|s| s.starts_with("git+"))
            {
                "git"
            } else {
                "registry"
            };
            packages.insert(
                key.clone(),
                json!({"name":name,"version":"","origin":origin,"dependencies":[]}),
            );
            edges.push(json!({"package":key,"alias":dependency["rename"].as_str().unwrap_or(name),
                "requirement":dependency["req"],"kind":dependency["kind"].as_str().unwrap_or("normal"),
                "platform":dependency["target"],"optional":dependency["optional"].as_bool().unwrap_or(false)}));
        }
        packages.insert(id.to_owned(),json!({"name":member["name"],"version":member["version"],"manifest":member["manifest_path"],
            "origin":"workspace","dependencies":edges,"buildTargets":targets(member)?,"source":member["targets"].as_array().and_then(|targets|targets.first()).and_then(|target|target["src_path"].as_str())}));
    }
    Ok(json!({"schema":1,"members":members,"packages":packages}))
}

fn graph(metadata: &Value) -> io::Result<Value> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidData);
    let members = metadata["workspace_members"]
        .as_array()
        .ok_or_else(invalid)?;
    let root = Path::new(metadata["workspace_root"].as_str().ok_or_else(invalid)?);
    let lock = root.join("Cargo.lock");
    let lock_entries = lock_entries(&lock);
    let mut packages = BTreeMap::new();
    let mut records = BTreeMap::new();
    for record in metadata["packages"].as_array().ok_or_else(invalid)? {
        records.insert(record["id"].as_str().ok_or_else(invalid)?, record);
    }
    for node in metadata["resolve"]["nodes"]
        .as_array()
        .ok_or_else(invalid)?
    {
        let id = node["id"].as_str().ok_or_else(invalid)?;
        let record = records.get(id).ok_or_else(invalid)?;
        let name = record["name"].as_str().ok_or_else(invalid)?;
        let version = record["version"].as_str().ok_or_else(invalid)?;
        let source_id = record["source"].as_str().unwrap_or("");
        let origin = if members.contains(&node["id"]) {
            "workspace"
        } else if source_id.starts_with("git+") {
            "git"
        } else if source_id.is_empty() {
            "local"
        } else {
            "registry"
        };
        let entry_points = record["targets"].as_array().ok_or_else(invalid)?;
        let source = entry_points
            .iter()
            .find(|item| {
                item["kind"].as_array().is_some_and(|kinds| {
                    kinds.iter().any(|kind| {
                        matches!(
                            kind.as_str(),
                            Some("lib" | "proc-macro" | "rlib" | "dylib" | "staticlib" | "cdylib")
                        )
                    })
                })
            })
            .or_else(|| {
                entry_points.iter().find(|item| {
                    item["kind"]
                        .as_array()
                        .is_some_and(|kinds| kinds.iter().any(|kind| kind == "bin"))
                })
            })
            .and_then(|item| item["src_path"].as_str());
        let locked = lock_entries
            .get(&(name.to_owned(), version.to_owned(), source_id.to_owned()))
            .map(|line| json!({"path": lock, "line":line}));
        let mut dependencies = Vec::new();
        for resolved in node["deps"].as_array().ok_or_else(invalid)? {
            let alias = resolved["name"].as_str().ok_or_else(invalid)?;
            let target = resolved["pkg"].as_str().ok_or_else(invalid)?;
            let dependency = records.get(target).ok_or_else(invalid)?;
            for kind in resolved["dep_kinds"].as_array().ok_or_else(invalid)? {
                let declaration = record["dependencies"]
                    .as_array()
                    .ok_or_else(invalid)?
                    .iter()
                    .find(|item| {
                        let declared_as = item["rename"]
                            .as_str()
                            .or(item["name"].as_str())
                            .unwrap_or("");
                        item["name"] == dependency["name"]
                            && declared_as.replace('-', "_") == alias
                            && item["kind"] == kind["kind"]
                            && item["target"] == kind["target"]
                    });
                let manifest_name = declaration
                    .and_then(|d| d["rename"].as_str().or(d["name"].as_str()))
                    .unwrap_or(alias);
                dependencies.push(json!({"package":target,"alias":manifest_name,
                    "requirement":declaration.and_then(|d|d["req"].as_str()),
                    "kind":kind["kind"].as_str().unwrap_or("normal"), "platform":kind["target"],
                    "optional":declaration.and_then(|d|d["optional"].as_bool()).unwrap_or(false)}));
            }
        }
        packages.insert(id,json!({"name":name,"version":version,"origin":origin,
            "manifest":record["manifest_path"],"source":source,"locked":locked,"dependencies":dependencies,
            "buildTargets":targets(record)?, "activeFeatures":node["features"]}));
    }
    Ok(json!({"schema":1,"members":members,"packages":packages}))
}

type Locked = BTreeMap<(String, String, String), u32>;

fn lock_entries(path: &Path) -> Locked {
    let mut entries = Locked::new();
    let Ok(file) = std::fs::File::open(path) else {
        return entries;
    };
    let mut text = String::new();
    if file
        .take(8 * 1024 * 1024 + 1)
        .read_to_string(&mut text)
        .is_err()
        || text.len() > 8 * 1024 * 1024
    {
        return entries;
    }
    let mut fields: Option<(u32, String, String, String)> = None;
    for (i, line) in text.lines().chain(["[end]"]).enumerate() {
        if line.starts_with('[') {
            if let Some((row, name, version, source)) = fields.take()
                && !name.is_empty()
                && !version.is_empty()
            {
                entries.insert((name, version, source), row);
            }
            if line.trim() == "[[package]]" {
                fields = Some((i as u32, String::new(), String::new(), String::new()));
            }
        } else if let Some((row, name, version, source)) = &mut fields
            && let Some((key, value)) = line.split_once(" = ")
            && let Ok(value) = serde_json::from_str::<String>(value)
        {
            match key {
                "name" => {
                    *name = value;
                    *row = i as u32;
                }
                "version" => *version = value,
                "source" => *source = value,
                _ => {}
            }
        }
    }
    entries
}
