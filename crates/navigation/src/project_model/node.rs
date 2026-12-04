//! Resolve each dependency from its consumer's directory. Hoisting can select different versions.

use super::json_file;
pub(super) mod archive;
mod bun;
mod pnpm;
mod rows;
mod yarn;
use serde_json::{Value, json, value::RawValue};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io,
    path::{Component, Path, PathBuf},
};

struct Record {
    data: Value,
    location: Value,
}

fn relative(path: &Path) -> bool {
    path.components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
}

pub(super) fn name_ok(name: &str) -> bool {
    let valid = |s: &str| {
        !s.is_empty()
            && s != "."
            && s != ".."
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'~'))
    };
    match name.strip_prefix('@') {
        Some(scoped) => scoped
            .split_once('/')
            .is_some_and(|(scope, name)| valid(scope) && valid(name)),
        None => valid(name),
    }
}

fn workspace_patterns(root: &Path, manifest: &Value) -> io::Result<Vec<(bool, glob::Pattern)>> {
    let file = root.join("pnpm-workspace.yaml");
    let workspace: Value = if file.is_file() {
        serde_saphyr::from_str(&json_file::text(&file)?).map_err(|_| io::ErrorKind::InvalidData)?
    } else {
        Value::Null
    };
    let setting = workspace.get("packages").unwrap_or(&manifest["workspaces"]);
    let fields = setting
        .as_array()
        .or_else(|| setting["packages"].as_array());
    let mut patterns = vec![];
    for field in fields.into_iter().flatten().filter_map(Value::as_str) {
        let (exclude, value) = field
            .strip_prefix('!')
            .map_or((false, field), |s| (true, s));
        let path = Path::new(value);
        if relative(path) {
            let pattern = glob::Pattern::new(value.trim_start_matches("./").trim_end_matches('/'))
                .map_err(|_| io::ErrorKind::InvalidData)?;
            patterns.push((exclude, pattern));
        }
    }
    Ok(patterns)
}

fn workspace_matches(patterns: &[(bool, glob::Pattern)], relative: &Path) -> bool {
    let options = glob::MatchOptions {
        case_sensitive: true,
        require_literal_separator: true,
        require_literal_leading_dot: true,
    };
    patterns
        .iter()
        .rev()
        .find(|(_, p)| p.matches_path_with(relative, options))
        .is_some_and(|(exclude, _)| !*exclude)
}

pub(super) fn workspaces(root: &Path, manifest: &Value) -> io::Result<BTreeSet<PathBuf>> {
    let mut members = BTreeSet::from([root.to_owned()]);
    let patterns = workspace_patterns(root, manifest)?;
    if patterns.is_empty() {
        return Ok(members);
    }
    let max_depth = patterns
        .iter()
        .map(|(_, p)| {
            if p.as_str().contains("**") {
                usize::MAX
            } else {
                Path::new(p.as_str()).components().count()
            }
        })
        .max()
        .unwrap_or(0);
    let entries = walkdir::WalkDir::new(root)
        .max_depth(max_depth)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            entry.depth() == 0
                || (entry.file_type().is_dir()
                    && entry
                        .file_name()
                        .to_str()
                        .is_some_and(|s| !s.starts_with('.') && s != "node_modules"))
        });
    for entry in entries.filter_map(Result::ok).skip(1) {
        let relative = entry.path().strip_prefix(root).expect("workspace path");
        if workspace_matches(&patterns, relative) && entry.path().join("package.json").is_file() {
            members.insert(entry.into_path());
        }
    }
    Ok(members)
}

/// An installed package belongs to the project containing its first node_modules directory.
pub(super) fn installed_owner(directory: &Path, workspace: &Path) -> Option<PathBuf> {
    let mut parent = workspace.to_owned();
    for part in directory.strip_prefix(workspace).ok()?.components() {
        if part.as_os_str() == "node_modules" {
            return parent
                .ancestors()
                .take_while(|p| p.starts_with(workspace))
                .find(|p| p.join("package.json").is_file())
                .map(Path::to_owned);
        }
        parent.push(part);
    }
    None
}

pub(super) fn root_for(start: &Path) -> io::Result<PathBuf> {
    for dir in start.ancestors().skip(1) {
        let path = dir.join("package.json");
        if !path.is_file() {
            continue;
        }
        let metadata = json_file::read(&path)?;
        if workspace_matches(
            &workspace_patterns(dir, &metadata)?,
            start.strip_prefix(dir).expect("ancestor"),
        ) {
            return Ok(dir.to_owned());
        }
    }
    Ok(start.to_owned())
}

fn lock_records(root: &Path) -> io::Result<BTreeMap<PathBuf, Record>> {
    let file = ["npm-shrinkwrap.json", "package-lock.json"]
        .iter()
        .map(|name| root.join(name))
        .find(|p| p.is_file());
    let mut records = BTreeMap::new();
    let Some(file) = file else {
        return Ok(records);
    };
    let text = json_file::text(&file)?;
    let lock = json_file::Lock::new(file, &text)?;
    if let Some(packages) = lock.fields.get("packages") {
        let entries: BTreeMap<String, &RawValue> = serde_json::from_str(packages.get())?;
        for (name, raw) in entries {
            let path = Path::new(&name);
            if !relative(path) {
                continue;
            }
            let fields: BTreeMap<&str, &RawValue> = serde_json::from_str(raw.get())?;
            let location = lock.target(fields.get("version").copied().unwrap_or(raw));
            records.insert(
                root.join(path),
                Record {
                    data: serde_json::from_str(raw.get())?,
                    location,
                },
            );
        }
    }
    Ok(records)
}

fn resolve(
    root: &Path,
    owner: &Path,
    alias: &str,
    records: &BTreeMap<PathBuf, Record>,
) -> Option<PathBuf> {
    for parent in owner.ancestors() {
        // A linked local package can live outside the project. Use its own installed dependencies.
        if !parent.starts_with(root) && owner.starts_with(root) {
            break;
        }
        if parent.ends_with("node_modules") {
            continue;
        }
        let candidate = parent.join("node_modules").join(alias);
        if let Some(record) = records.get(&candidate) {
            if record.data["link"] == true
                && let Some(link) = record.data["resolved"].as_str()
            {
                let path = Path::new(link);
                if relative(path) {
                    return Some(root.join(path));
                }
            } else {
                return Some(candidate);
            }
        }
        if candidate.join("package.json").is_file() {
            return candidate.canonicalize().ok();
        }
    }
    None
}

fn entry(dir: &Path, manifest: &Value) -> Option<PathBuf> {
    fn export(value: &Value) -> Option<&str> {
        value.as_str().or_else(|| {
            [".", "import", "node", "default", "require", "types"]
                .iter()
                .find_map(|k| value.get(k).and_then(export))
        })
    }
    let base = dir.canonicalize().ok()?;
    let files = [
        export(&manifest["exports"]),
        manifest["module"].as_str(),
        manifest["main"].as_str(),
        manifest["types"].as_str(),
        manifest["typings"].as_str(),
        Some("index.js"),
        Some("index.d.ts"),
    ];
    for item in files.into_iter().flatten() {
        let reference = Path::new(item);
        if !relative(reference) {
            continue;
        }
        let path = base.join(reference);
        let mut candidates = vec![path.clone()];
        if path.extension().is_none() {
            for ext in ["js", "mjs", "cjs", "ts", "tsx"] {
                candidates.push(path.with_extension(ext));
            }
        }
        candidates.push(path.join("index.js"));
        if let Some(path) = candidates.into_iter().find_map(|p| {
            p.canonicalize()
                .ok()
                .filter(|p| p.is_file() && p.starts_with(&base))
        }) {
            return Some(path);
        }
    }
    None
}

fn origin(spec: &str) -> &'static str {
    if spec.starts_with("file:") || spec.starts_with("link:") || spec.starts_with("workspace:") {
        "local"
    } else if spec.starts_with("git+")
        || spec.starts_with("git:")
        || spec.starts_with("github:")
        || spec.starts_with("git@")
    {
        "git"
    } else {
        "registry"
    }
}

pub(super) fn load(directory: &Path) -> io::Result<Value> {
    let root = root_for(directory)?;
    if let Some(graph) = pnpm::load(&root)? {
        return Ok(graph);
    }
    if let Some(graph) = yarn::load(&root)? {
        return Ok(graph);
    }
    let records = match bun::records(&root)? {
        Some(records) => records,
        None => lock_records(&root)?,
    };
    let members = workspaces(&root, &json_file::read(&root.join("package.json"))?)?;
    let mut pending: VecDeque<_> = members
        .iter()
        .map(|path| (path.clone(), String::new(), String::new()))
        .collect();
    let mut packages = BTreeMap::new();
    while let Some((path, alias, spec)) = pending.pop_front() {
        let id = path.to_string_lossy().into_owned();
        if packages.contains_key(&id) {
            continue;
        }
        let member = members.contains(&path);
        let manifest = path.join("package.json");
        let installed = match json_file::read(&manifest) {
            Ok(data) => Some(data),
            Err(err) if err.kind() == io::ErrorKind::NotFound => None,
            Err(err) => return Err(err),
        };
        let locked = records.get(&path);
        let metadata = if member {
            installed.as_ref()
        } else {
            locked.map(|r| &r.data).or(installed.as_ref())
        }
        .ok_or(io::ErrorKind::InvalidData)?;
        let mut dependencies = BTreeMap::new();
        for (field, kind) in [
            ("peerDependencies", "peer"),
            ("devDependencies", "dev"),
            ("dependencies", "normal"),
            ("optionalDependencies", "normal"),
        ] {
            if field == "devDependencies" && !member {
                continue;
            }
            for (alias, req) in metadata[field].as_object().into_iter().flatten() {
                if !name_ok(alias) {
                    continue;
                }
                let spec = req.as_str().unwrap_or("");
                let to = if let Some(target) = resolve(&root, &path, alias, &records) {
                    let to = target.to_string_lossy().into_owned();
                    pending.push_back((target, alias.to_owned(), spec.to_owned()));
                    to
                } else {
                    let key = format!("missing:{id}:{alias}");
                    packages.entry(key.clone()).or_insert_with(||json!({"name":alias,"version":"","installed":false,"origin":origin(spec),"dependencies":[]}));
                    key
                };
                let optional = field == "optionalDependencies"
                    || (kind == "peer"
                        && metadata["peerDependenciesMeta"][alias]["optional"] == true);
                dependencies.insert(alias,json!({"package":to,"alias":alias,"requirement":spec,"kind":kind,"optional":optional}));
            }
        }
        let name = metadata["name"]
            .as_str()
            .or_else(|| installed.as_ref()?.get("name")?.as_str())
            .or_else(|| (!alias.is_empty()).then_some(alias.as_str()))
            .or_else(|| path.file_name()?.to_str())
            .unwrap_or("project");
        let installed_version = installed.as_ref().and_then(|m| m["version"].as_str());
        let version = locked
            .and_then(|r| r.data["version"].as_str())
            .or(installed_version)
            .unwrap_or("");
        let origin = if member {
            "workspace"
        } else {
            origin(
                locked
                    .and_then(|r| r.data["resolved"].as_str())
                    .unwrap_or(&spec),
            )
        };
        let source = installed.as_ref().and_then(|data| entry(&path, data));
        let declaration = source
            .as_ref()
            .and_then(|p| p.file_name()?.to_str())
            .is_some_and(|s| {
                [".d.ts", ".d.mts", ".d.cts"]
                    .iter()
                    .any(|suffix| s.ends_with(suffix))
            });
        packages.insert(id,json!({"name":name,"version":version,"installedVersion":installed_version,"installed":installed.is_some(),
            "origin":origin,"manifest":installed.as_ref().and_then(|_|manifest.canonicalize().ok()),
            "source":source,"sourceKind":declaration.then_some("declaration"),"locked":locked.map(|r|&r.location),
            "dependencies":dependencies.into_values().collect::<Vec<_>>()}));
    }
    Ok(json!({"schema":1,"members":members,"packages":packages}))
}
