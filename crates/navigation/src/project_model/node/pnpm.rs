//! Read pnpm's importer and snapshot identities independently of the current installation.

use super::rows::Rows;
use super::{entry, json_file, name_ok, origin, relative, resolve};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    io,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
struct Lock {
    #[serde(default)]
    importers: BTreeMap<String, Value>,
    #[serde(default)]
    packages: Rows,
    #[serde(default)]
    snapshots: Rows,
}

fn identity(key: &str) -> Option<(&str, &str)> {
    let base = key.split('(').next()?;
    let offset = usize::from(base.starts_with('@'));
    let at = offset + base[offset..].find('@')?;
    Some((&base[..at], &base[at + 1..]))
}

struct Item {
    id: String,
    key: String,
    path: Option<PathBuf>,
    member: bool,
}

pub(super) fn load(root: &Path) -> io::Result<Option<Value>> {
    let lockfile = root.join("pnpm-lock.yaml");
    if !lockfile.is_file() {
        return Ok(None);
    }
    let text = json_file::text(&lockfile)?;
    let lock: Lock = serde_saphyr::from_str(&text).map_err(|_| io::ErrorKind::InvalidData)?;
    // Older lockfiles store a different package table. Their installed links remain navigable.
    if lock.importers.is_empty() || (lock.snapshots.0.is_empty() && !lock.packages.0.is_empty()) {
        return Ok(None);
    }
    let lines: Vec<_> = text.lines().collect();
    let mut pending = VecDeque::new();
    let mut members = BTreeMap::new();
    for key in lock.importers.keys() {
        if !relative(Path::new(key)) {
            continue;
        }
        let dir = root.join(key);
        if !dir.join("package.json").is_file() {
            continue;
        }
        let dir = dir.canonicalize()?;
        let id = dir.to_string_lossy().into_owned();
        members.insert(dir.clone(), id.clone());
        pending.push_back(Item {
            id,
            key: key.clone(),
            path: Some(dir),
            member: true,
        });
    }
    let mut packages = BTreeMap::new();
    let no_npm_lock = BTreeMap::new();
    while let Some(item) = pending.pop_front() {
        if packages.contains_key(&item.id) {
            continue;
        }
        let actual = item
            .path
            .as_ref()
            .map(|p| json_file::read(&p.join("package.json")))
            .transpose()?;
        let manifest = actual.as_ref().unwrap_or(&Value::Null);
        let (name, version, metadata, record, locked) = if item.member {
            let data = &lock.importers[&item.key];
            (
                manifest["name"].as_str().unwrap_or("workspace"),
                manifest["version"].as_str().unwrap_or(""),
                data,
                data,
                Value::Null,
            )
        } else {
            let (name, version) = identity(&item.key).ok_or(io::ErrorKind::InvalidData)?;
            let base = item.key.split('(').next().unwrap_or(&item.key);
            let (location, record) = &lock.snapshots.0[&item.key];
            let metadata = lock
                .packages
                .0
                .get(base)
                .map(|(_, v)| v)
                .unwrap_or(&Value::Null);
            let line = (location.line() as usize).saturating_sub(1);
            let column = (location.column() as usize).saturating_sub(1);
            let character = lines
                .get(line)
                .into_iter()
                .flat_map(|s| s.chars().take(column))
                .map(char::len_utf16)
                .sum::<usize>();
            (
                name,
                version,
                metadata,
                record,
                json!({"path":lockfile,"line":line,"character":character}),
            )
        };
        let mut edges = BTreeMap::new();
        for (section, default_kind) in [
            ("devDependencies", "dev"),
            ("dependencies", "normal"),
            ("optionalDependencies", "normal"),
        ] {
            if default_kind == "dev" && !item.member {
                continue;
            }
            for (alias, reference) in record[section].as_object().into_iter().flatten() {
                if !name_ok(alias) {
                    continue;
                }
                let Some(reference_value) =
                    reference.as_str().or_else(|| reference["version"].as_str())
                else {
                    continue;
                };
                let disk = item
                    .path
                    .as_deref()
                    .and_then(|owner| resolve(root, owner, alias, &no_npm_lock));
                let requirement = manifest[section][alias]
                    .as_str()
                    .or_else(|| reference["specifier"].as_str());
                let key = if lock.snapshots.0.contains_key(reference_value) {
                    reference_value.to_owned()
                } else {
                    format!("{alias}@{reference_value}")
                };
                let target = if let Some(member) = disk.as_ref().and_then(|p| members.get(p)) {
                    member.clone()
                } else if let Some(member) = reference_value
                    .strip_prefix("link:")
                    .and_then(|link| item.path.as_ref()?.join(link).canonicalize().ok())
                    .and_then(|dir| members.get(&dir))
                {
                    member.clone()
                } else if lock.snapshots.0.contains_key(&key) {
                    let id = match &disk {
                        Some(path) => format!("pnpm:{key}:{}", path.display()),
                        None => format!("pnpm:{key}"),
                    };
                    pending.push_back(Item {
                        id: id.clone(),
                        key,
                        path: disk,
                        member: false,
                    });
                    id
                } else {
                    let id = format!("unresolved:{}:{alias}", item.id);
                    packages.entry(id.clone()).or_insert_with(||json!({"name":alias,"version":"","origin":origin(reference_value),"installed":false,"dependencies":[]}));
                    id
                };
                let peer = metadata["peerDependencies"].get(alias);
                let kind = if !item.member && peer.is_some() {
                    "peer"
                } else {
                    default_kind
                };
                edges.insert(alias,json!({"package":target,"alias":alias,"kind":kind,"optional":section=="optionalDependencies" || metadata["peerDependenciesMeta"][alias]["optional"]==true,
                    "requirement":requirement.or_else(||peer.and_then(Value::as_str))}));
            }
        }
        let source = item.path.as_deref().and_then(|dir| entry(dir, manifest));
        let resolution = &metadata["resolution"];
        let version = if resolution["directory"].is_string() {
            manifest["version"]
                .as_str()
                .or_else(|| metadata["version"].as_str())
                .unwrap_or("")
        } else {
            version
        };
        let origin = if item.member {
            "workspace"
        } else if resolution["repo"].is_string() {
            "git"
        } else if resolution["directory"].is_string() {
            "local"
        } else {
            "registry"
        };
        packages.insert(
            item.id,
            json!({"name":name,"version":version,"origin":origin,
            "manifest":item.path.as_ref().map(|dir|dir.join("package.json")),"source":source,
            "installed":actual.is_some(),"installedVersion":manifest["version"],"locked":locked,
            "dependencies":edges.into_values().collect::<Vec<_>>()}),
        );
    }
    Ok(Some(
        json!({"schema":1,"packages":packages,"members":members.into_values().collect::<Vec<_>>()}),
    ))
}
