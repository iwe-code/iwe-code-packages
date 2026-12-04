//! Read Yarn's generated Plug'n'Play map as data. Never load the project's JavaScript.
use super::{entry, json_file, name_ok, rows::Rows};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::{Path, PathBuf},
};

type References = Vec<(Option<String>, Record)>;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    dependency_tree_roots: Vec<Locator>,
    package_registry_data: Vec<(Option<String>, References)>,
}
#[derive(Deserialize)]
struct Locator {
    name: String,
    reference: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    package_location: String,
    package_dependencies: Vec<(String, Value)>,
    #[serde(default)]
    package_peers: Vec<String>,
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn embedded(loader: &str) -> io::Result<Option<String>> {
    let Some((_, tail)) = loader.split_once("const RAW_RUNTIME_STATE =") else {
        return Ok(None);
    };
    let mut input = tail.trim_start().chars();
    let quote = input
        .next()
        .filter(|c| matches!(c, '\'' | '"'))
        .ok_or_else(invalid)?;
    let mut data = String::new();
    while let Some(c) = input.next() {
        if c == quote {
            return Ok(Some(data));
        }
        if c != '\\' {
            data.push(c);
            continue;
        }
        match input.next().ok_or_else(invalid)? {
            '\n' => {}
            '\r' => {
                if input.next() != Some('\n') {
                    return Err(invalid());
                }
            }
            c @ ('\\' | '\'' | '"') => data.push(c),
            'n' => data.push('\n'),
            'r' => data.push('\r'),
            't' => data.push('\t'),
            _ => return Err(invalid()),
        }
    }
    Err(invalid())
}

fn physical(root: &Path, raw: &str) -> Option<PathBuf> {
    let mut path = root.to_path_buf();
    let mut parts = raw.split('/');
    while let Some(part) = parts.next() {
        match part {
            "__virtual__" | "$$virtual" => {
                parts.next()?;
                let levels = parts.next()?.parse::<usize>().ok()?;
                if levels > 128 {
                    return None;
                }
                for _ in 0..levels {
                    path.pop();
                }
            }
            "" | "." => {}
            ".." => {
                path.pop();
            }
            _ => path.push(part),
        }
    }
    Some(path)
}

fn archive_file(location: &Path) -> Option<PathBuf> {
    location
        .ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "zip") && p.is_file())
        .and_then(|p| p.canonicalize().ok())
}

struct Locked<'a> {
    data: &'a Value,
    target: Value,
}
fn id(name: &str, reference: &str) -> String {
    format!("yarn:{name}@{reference}")
}
fn base(reference: &str) -> &str {
    reference
        .strip_prefix("virtual:")
        .and_then(|r| r.split_once('#'))
        .map_or(reference, |(_, r)| r)
}

pub(super) fn load(root: &Path) -> io::Result<Option<Value>> {
    let loader = root.join(".pnp.cjs");
    let external = root.join(".pnp.data.json");
    let lock = root.join("yarn.lock");
    if !lock.is_file() || (!loader.is_file() && !external.is_file()) {
        return Ok(None);
    }
    let state = if loader.is_file() {
        embedded(&json_file::text(&loader)?)?
    } else {
        None
    };
    let data = match state {
        Some(value) => value,
        None if external.is_file() => json_file::text(&external)?,
        None => return Ok(None),
    };
    let state: State = serde_json::from_str(&data)?;
    let text = json_file::text(&lock)?;
    let rows: Rows = serde_saphyr::from_str(&text).map_err(|_| invalid())?;
    let lines: Vec<_> = text.lines().collect();
    let mut locks = BTreeMap::new();
    for (location, data) in rows.0.values() {
        let Some(resolution) = data["resolution"].as_str() else {
            continue;
        };
        let line = (location.line() as usize).saturating_sub(1);
        let column = (location.column() as usize).saturating_sub(1);
        let character = lines.get(line).map_or(0, |s| {
            s.chars().take(column).map(char::len_utf16).sum::<usize>()
        });
        locks.insert(
            resolution,
            Locked {
                data,
                target: json!({"path":lock,"line":line,"character":character}),
            },
        );
    }
    let members: BTreeSet<_> = state
        .dependency_tree_roots
        .iter()
        .map(|l| id(&l.name, &l.reference))
        .collect();
    let mut packages = BTreeMap::new();
    for (name, records) in state.package_registry_data {
        let Some(name) = name.filter(|n| name_ok(n)) else {
            continue;
        };
        for (reference, record) in records {
            let Some(reference) = reference else {
                continue;
            };
            let key = id(&name, &reference);
            let member = members.contains(&key);
            let location = physical(root, &record.package_location).ok_or_else(invalid)?;
            let locked = locks.get(format!("{name}@{}", base(&reference)).as_str());
            let metadata = locked.map(|l| l.data).unwrap_or(&Value::Null);
            let disk = location.canonicalize().ok().filter(|p| p.is_dir());
            let manifest = disk
                .as_ref()
                .map(|d| d.join("package.json"))
                .filter(|p| p.is_file());
            let installed = manifest
                .as_deref()
                .map(json_file::read)
                .transpose()?
                .unwrap_or(Value::Null);
            let zip = archive_file(&location);
            let checksum = metadata["checksum"]
                .as_str()
                .map(|s| s.rsplit('/').next().unwrap_or(s))
                .filter(|s| s.len() == 128 && s.bytes().all(|b| b.is_ascii_hexdigit()));
            let archive = zip
                .as_ref()
                .zip(checksum)
                .map(|(path, checksum)| json!({"path":path,"name":name,"checksum":checksum}));
            let version = if member {
                installed["version"].as_str()
            } else {
                metadata["version"]
                    .as_str()
                    .or(installed["version"].as_str())
            };
            let mut source = disk.as_ref().and_then(|d| entry(d, &installed));
            let mut roots: Vec<_> = disk.into_iter().collect();
            if let (Some(cache), Some(checksum)) =
                (std::env::var_os("QIWE_LANGUAGE_SOURCE_CACHE"), checksum)
                && roots.is_empty()
                && Path::new(&cache).is_absolute()
            {
                let cache = Path::new(&cache);
                source = super::archive::cached_source(cache, checksum, &name).ok();
                if source.is_some() || archive.is_some() {
                    roots.push(cache.join(checksum).join("node_modules").join(&name));
                }
            }
            let owner = if manifest.is_some() {
                &installed
            } else {
                metadata
            };
            let mut edges = vec![];
            for (alias, target) in record.package_dependencies {
                let identity = target
                    .as_str()
                    .map(|r| (alias.as_str(), r))
                    .or_else(|| Some((target.get(0)?.as_str()?, target.get(1)?.as_str()?)));
                let Some((actual, resolved)) = identity else {
                    continue;
                };
                let target_id = id(actual, resolved);
                if target_id == key {
                    continue;
                }
                let mut kind = "normal";
                let mut requirement = None;
                for (section, group) in [
                    ("dependencies", "normal"),
                    ("devDependencies", "dev"),
                    ("peerDependencies", "peer"),
                    ("optionalDependencies", "normal"),
                ] {
                    if let Some(value) = owner[section][&alias].as_str() {
                        kind = group;
                        requirement = Some(value);
                        break;
                    }
                }
                if record.package_peers.contains(&alias) {
                    kind = "peer";
                }
                edges.push(json!({"package":target_id,"alias":alias,"requirement":requirement,"kind":kind,
                    "optional":owner["optionalDependencies"].get(&alias).is_some() || owner["peerDependenciesMeta"][&alias]["optional"]==true}));
            }
            let origin = if member {
                "workspace"
            } else if base(&reference).starts_with("file:")
                || base(&reference).starts_with("portal:")
                || base(&reference).starts_with("link:")
            {
                "local"
            } else if base(&reference).contains("commit=") {
                "git"
            } else {
                "registry"
            };
            packages.insert(key,json!({"name":name,"version":version.unwrap_or(""),"origin":origin,"installed":manifest.is_some()||zip.is_some(),
                "manifest":manifest,"source":source,"sourceRoots":roots,"archive":archive,"locked":locked.map(|l|&l.target),"dependencies":edges}));
        }
    }
    if members.iter().any(|id| !packages.contains_key(id)) {
        return Err(invalid());
    }
    Ok(Some(
        json!({"schema":1,"members":members,"packages":packages}),
    ))
}
