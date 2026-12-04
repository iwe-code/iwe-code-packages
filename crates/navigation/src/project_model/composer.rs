//! Composer records the solved versions in its lockfile and the installed versions under vendor.

use super::json_file;
mod platform;
use serde_json::{Value, json, value::RawValue};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

fn vendor_directory(root: &Path, manifest: &Value) -> PathBuf {
    root.join(
        manifest["config"]["vendor-dir"]
            .as_str()
            .unwrap_or("vendor"),
    )
}

fn entries(installed: &Value) -> impl Iterator<Item = &Value> {
    installed
        .as_array()
        .or_else(|| installed["packages"].as_array())
        .into_iter()
        .flatten()
}

fn package_directory(vendor: &Path, name: &str, package: Option<&Value>) -> PathBuf {
    package
        .and_then(|p| p["install-path"].as_str())
        .map_or_else(|| vendor.join(name), |p| vendor.join("composer").join(p))
}

/// Find the consuming Composer project when the closest manifest belongs to an installed package.
pub(super) fn owner(directory: &Path, workspace: &Path) -> Option<PathBuf> {
    let directory = directory.canonicalize().ok()?;
    let workspace = workspace.canonicalize().ok()?;
    for parent in directory
        .ancestors()
        .skip(1)
        .take_while(|p| p.starts_with(&workspace))
    {
        let Ok(manifest) = json_file::read(&parent.join("composer.json")) else {
            continue;
        };
        let vendor = vendor_directory(parent, &manifest);
        let Ok(installed) = json_file::read(&vendor.join("composer/installed.json")) else {
            continue;
        };
        if entries(&installed).any(|package| {
            let Some(name) = package["name"]
                .as_str()
                .filter(|name| valid_package_name(name))
            else {
                return false;
            };
            package_directory(&vendor, name, Some(package))
                .canonicalize()
                .is_ok_and(|path| directory.starts_with(path))
        }) {
            return Some(parent.to_owned());
        }
    }
    None
}

pub(super) fn load(root: &Path) -> io::Result<Value> {
    let path = root.join("composer.json");
    let manifest = json_file::read(&path)?;
    let vendor = vendor_directory(root, &manifest);
    let installed_file = vendor.join("composer/installed.json");
    let installed = match json_file::read(&installed_file) {
        Ok(value) => value,
        Err(err) if err.kind() == io::ErrorKind::NotFound => Value::Null,
        Err(err) => return Err(err),
    };
    let installed: BTreeMap<_, _> = entries(&installed)
        .filter_map(|p| Some((p["name"].as_str()?, p)))
        .collect();
    let lock_path = root.join("composer.lock");
    let text = match json_file::text(&lock_path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => "{}".into(),
        Err(e) => return Err(e),
    };
    let lock = json_file::Lock::new(lock_path, &text)?;
    let mut records = BTreeMap::new();
    for section in ["packages", "packages-dev"] {
        if let Some(array) = lock.fields.get(section) {
            for raw in serde_json::from_str::<Vec<&RawValue>>(array.get())? {
                let record: Value = serde_json::from_str(raw.get())?;
                let name = record["name"]
                    .as_str()
                    .ok_or(io::ErrorKind::InvalidData)?
                    .to_owned();
                let fields: BTreeMap<&str, &RawValue> = serde_json::from_str(raw.get())?;
                let location = lock.target(fields.get("version").copied().unwrap_or(raw));
                records.insert(name, (record, location));
            }
        }
    }
    for (name, pkg) in &installed {
        records
            .entry((*name).to_owned())
            .or_insert_with(|| ((*pkg).clone(), Value::Null));
    }
    let root_name = manifest["name"]
        .as_str()
        .or_else(|| root.file_name()?.to_str())
        .unwrap_or("project");
    let member = format!("workspace:{root_name}");
    let mut packages = BTreeMap::new();
    let mut providers: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (name, (pkg, _)) in &records {
        for section in ["provide", "replace"] {
            for virtual_name in pkg[section].as_object().into_iter().flat_map(|m| m.keys()) {
                providers.entry(virtual_name).or_default().push(name);
            }
        }
    }
    let mut missing = BTreeMap::new();
    let mut edges = |record: &Value, workspace: bool| {
        let mut edges = Vec::new();
        for (key, kind) in [("require", "normal"), ("require-dev", "dev")] {
            if key == "require-dev" && !workspace {
                continue;
            }
            for (name, req) in record[key].as_object().into_iter().flatten() {
                let resolved = if records.contains_key(name) {
                    name.as_str()
                } else if let Some(&[provider]) = providers.get(name.as_str()).map(Vec::as_slice) {
                    provider
                } else {
                    name.as_str()
                };
                if !records.contains_key(resolved) {
                    let origin = if resolved == "php" {
                        "runtime"
                    } else if resolved.starts_with("ext-")
                        || resolved.starts_with("lib-")
                        || resolved.starts_with("composer-")
                    {
                        "extension"
                    } else {
                        "registry"
                    };
                    missing.entry(resolved.to_owned()).or_insert_with(|| {
                        json!({"name":resolved,"version":"",
                        "origin":origin,"dependencies":[],
                        "installed":if origin=="registry" {Some(false)} else {None}})
                    });
                }
                edges.push(json!({"package":resolved,"alias":name,"requirement":req,"kind":kind,"optional":false}));
            }
        }
        edges
    };
    packages.insert(member.clone(),json!({"name":root_name,"version":manifest["version"].as_str().unwrap_or(""),
        "origin":"workspace","manifest":path,"source":source(root,&manifest),"dependencies":edges(&manifest,true)}));
    for (name, (record, location)) in &records {
        if !valid_package_name(name) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let actual = installed.get(name.as_str());
        let directory = package_directory(&vendor, name, actual.copied());
        let file = directory.join("composer.json");
        let declared_vcs = manifest["repositories"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|r| {
                matches!(r["type"].as_str(), Some("git" | "vcs"))
                    && r["url"].is_string()
                    && r["url"] == record["source"]["url"]
            });
        let origin = if record["dist"]["type"] == "path" {
            "local"
        } else if declared_vcs {
            "git"
        } else {
            "registry"
        };
        let available = file.is_file();
        let local_root = (origin == "local")
            .then(|| {
                let local = root
                    .join(record["dist"]["url"].as_str()?)
                    .canonicalize()
                    .ok()?;
                let own = json_file::read(&local.join("composer.json")).ok()?;
                (own["name"].as_str() == Some(name)).then_some(local)
            })
            .flatten();
        let actual_version = actual.and_then(|p| p["version"].as_str());
        packages.insert(name.clone(),json!({"name":name,"version":record["version"].as_str().unwrap_or(""),
            "installed":available,"installedVersion":actual_version,"origin":origin,
            "sourceRoots":local_root.into_iter().collect::<Vec<_>>(),
            "manifest":available.then(||file.canonicalize().ok()).flatten(),
            "source":available.then(||source(&directory,record)).flatten(),"locked":location,"dependencies":edges(record,false)}));
    }
    packages.extend(missing);
    platform::enrich(root, &member, &mut packages);
    Ok(json!({"schema":1,"members":[member],"packages":packages}))
}

pub(super) fn valid_package_name(name: &str) -> bool {
    let valid_part = |part: &str| {
        part.as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    };
    name.split_once('/')
        .is_some_and(|(vendor, package)| valid_part(vendor) && valid_part(package))
}

fn source(directory: &Path, record: &Value) -> Option<PathBuf> {
    let base = directory.canonicalize().ok()?;
    let inside = |name: &str| {
        base.join(name)
            .canonicalize()
            .ok()
            .filter(|path| path.starts_with(&base))
    };
    let autoload = &record["autoload"];
    for file in autoload["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if let Some(path) = inside(file).filter(|p| p.is_file()) {
            return Some(path);
        }
    }
    for kind in ["psr-4", "psr-0", "classmap"] {
        let mut dirs: Vec<&Value> = autoload[kind]
            .as_object()
            .into_iter()
            .flat_map(|v| v.values())
            .collect();
        dirs.extend(autoload[kind].as_array().into_iter().flatten());
        for value in dirs {
            let paths = value.as_str().into_iter().chain(
                value
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str),
            );
            for path in paths {
                let Some(start) = inside(path) else {
                    continue;
                };
                for item in walkdir::WalkDir::new(start)
                    .sort_by_file_name()
                    .max_depth(10)
                    .into_iter()
                    .take(512)
                    .flatten()
                {
                    if item.file_type().is_file()
                        && item.path().extension().is_some_and(|ext| ext == "php")
                    {
                        return item.path().canonicalize().ok();
                    }
                }
            }
        }
    }
    None
}
