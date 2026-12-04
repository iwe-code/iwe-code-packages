//! Use Go's selected module versions and preserve project manifests and checksums.

use super::output;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

fn tool(directory: &Path) -> Command {
    let mut command = Command::new("go");
    command
        .current_dir(directory)
        .env("GOPROXY", "off")
        .env("GOSUMDB", "off")
        .env("GOVCS", "*:off");
    command
}

/// Workspace mode can update go.work.sum. Point Go at an equivalent private workspace.
fn workspace(original: &Path, dest: &Path) -> io::Result<()> {
    let directory = original.parent().ok_or(io::ErrorKind::InvalidData)?;
    let data: Value = serde_json::from_slice(&output(
        tool(directory)
            .args(["work", "edit", "-json"])
            .arg(original),
    )?)?;
    let mut text = format!(
        "go {}\n",
        data["Go"].as_str().ok_or(io::ErrorKind::InvalidData)?
    );
    if let Some(toolchain) = data["Toolchain"].as_str() {
        text.push_str(&format!("toolchain {toolchain}\n"));
    }
    let quote = |value: &str| serde_json::to_string(value).expect("Go path");
    for entry in data["Use"].as_array().into_iter().flatten() {
        let path = directory.join(
            entry["DiskPath"]
                .as_str()
                .ok_or(io::ErrorKind::InvalidData)?,
        );
        text.push_str(&format!(
            "use {}\n",
            quote(path.to_str().ok_or(io::ErrorKind::InvalidData)?)
        ));
    }
    for replace in data["Replace"].as_array().into_iter().flatten() {
        let old = &replace["Old"];
        let new = &replace["New"];
        let name = old["Path"].as_str().ok_or(io::ErrorKind::InvalidData)?;
        let new_path = new["Path"].as_str().ok_or(io::ErrorKind::InvalidData)?;
        let version = new["Version"].as_str().unwrap_or("");
        let target = if version.is_empty() {
            quote(
                directory
                    .join(new_path)
                    .to_str()
                    .ok_or(io::ErrorKind::InvalidData)?,
            )
        } else {
            format!("{} {version}", quote(new_path))
        };
        text.push_str(&format!(
            "replace {} {} => {target}\n",
            quote(name),
            old["Version"].as_str().unwrap_or("")
        ));
    }
    fs::write(dest, text)?;
    copy_if_present(
        &original.with_extension("work.sum"),
        &dest.with_extension("work.sum"),
    )
}

fn copy_if_present(source: &Path, destination: &Path) -> io::Result<()> {
    match fs::copy(source, destination) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

pub(super) fn load(directory: &Path) -> io::Result<Value> {
    let temp = tempfile::tempdir()?;
    let env: Value = serde_json::from_slice(&output(tool(directory).args([
        "env",
        "-json",
        "GOWORK",
        "GOMOD",
        "GOVERSION",
    ]))?)?;
    let actual_work = env["GOWORK"]
        .as_str()
        .map(Path::new)
        .filter(|p| p.is_absolute());
    let work = temp.path().join("go.work");
    let module = temp.path().join("snapshot.mod");
    let mut alternate = None;
    if let Some(actual) = actual_work {
        workspace(actual, &work)?;
    } else {
        let original = Path::new(env["GOMOD"].as_str().ok_or(io::ErrorKind::InvalidData)?);
        fs::copy(original, &module)?;
        copy_if_present(
            &original.with_extension("sum"),
            &module.with_extension("sum"),
        )?;
        alternate = Some(format!(
            "-modfile={}",
            module.to_str().ok_or(io::ErrorKind::InvalidData)?
        ));
    }
    let run = |args: &[&str], tail: &[&str]| {
        let mut command = tool(directory);
        if actual_work.is_some() {
            command.env("GOWORK", &work);
        } else {
            command.env("GOWORK", "off");
        }
        command.args(args).args(alternate.iter()).args(tail);
        output(&mut command)
    };
    let listing = run(&["list", "-mod=readonly", "-m", "-json"], &["all"])?;
    let graph =
        String::from_utf8(run(&["mod", "graph"], &[])?).map_err(|_| io::ErrorKind::InvalidData)?;
    let mut packages = BTreeMap::new();
    let mut members = Vec::new();
    let mut requirements = BTreeMap::new();
    for record in serde_json::Deserializer::from_slice(&listing).into_iter::<Value>() {
        let record = record?;
        let name = record["Path"].as_str().ok_or(io::ErrorKind::InvalidData)?;
        let main = record["Main"] == true;
        let directory = record["Dir"].as_str().map(Path::new);
        let manifest = if main {
            directory.map(|p| p.join("go.mod"))
        } else {
            record["GoMod"].as_str().map(PathBuf::from)
        };
        if main {
            members.push(name.to_owned());
            if let Some(path) = &manifest {
                let data: Value = serde_json::from_slice(&output(
                    tool(path.parent().ok_or(io::ErrorKind::InvalidData)?)
                        .args(["mod", "edit", "-json"])
                        .arg(path),
                )?)?;
                for item in data["Require"].as_array().into_iter().flatten() {
                    if let Some(target) = item["Path"].as_str() {
                        requirements.insert(
                            (name.to_owned(), target.to_owned()),
                            item["Indirect"] == true,
                        );
                    }
                }
            }
        }
        let local = record["Replace"].is_object()
            && record["Replace"]["Version"]
                .as_str()
                .is_none_or(str::is_empty);
        packages.insert(
            name.to_owned(),
            json!({"name":name,"version":record["Version"].as_str().unwrap_or(""),
            "origin":if main{"workspace"}else if local{"local"}else{"registry"},
            "sourceRoots":directory.and_then(|p|p.canonicalize().ok()).into_iter().collect::<Vec<_>>(),
            "manifest":manifest.filter(|p|p.is_file()),"source":directory.and_then(first_source),
            "installed":directory.map(|p|p.is_dir()).unwrap_or(false),"dependencies":[]}),
        );
    }
    let mut seen = BTreeSet::new();
    for line in graph.lines() {
        let Some((parent, dependency)) = line.split_once(' ') else {
            continue;
        };
        let (owner, version) = parent.rsplit_once('@').unwrap_or((parent, ""));
        let (target, requirement) = dependency.rsplit_once('@').unwrap_or((dependency, ""));
        if !packages.contains_key(target) || !seen.insert((parent, target)) {
            continue;
        }
        let Some(record) = packages.get_mut(owner) else {
            continue;
        };
        if record["version"] != version {
            continue;
        }
        let declaration = requirements.get(&(owner.to_owned(), target.to_owned()));
        record["dependencies"].as_array_mut().expect("dependency list").push(json!({
            "package":target,"alias":target,"requirement":requirement,"kind":"normal","optional":false,
            "indirect":declaration.copied().unwrap_or(false), "declared":declaration.is_some()
        }));
    }
    let patterns: Vec<_> = members.iter().map(|name| format!("{name}/...")).collect();
    if !patterns.is_empty() {
        let names: Vec<_> = patterns.iter().map(String::as_str).collect();
        let sources = run(
            &[
                "list",
                "-mod=readonly",
                "-e",
                "-test",
                "-deps",
                "-json=ImportPath,Dir,Standard,GoFiles,Module,ForTest,Imports,TestImports,XTestImports",
            ],
            &names,
        )?;
        standard_packages(
            &sources,
            env["GOVERSION"].as_str().unwrap_or(""),
            &mut packages,
        )?;
    }
    Ok(json!({"schema":1,"members":members,"packages":packages}))
}

/// Attach the SDK packages actually imported by this build and its tests.
fn standard_packages(
    bytes: &[u8],
    version: &str,
    packages: &mut BTreeMap<String, Value>,
) -> io::Result<()> {
    let mut imports = BTreeSet::new();
    let mut standard = BTreeSet::new();
    for record in serde_json::Deserializer::from_slice(bytes).into_iter::<Value>() {
        let record = record?;
        let Some(name) = record["ImportPath"].as_str() else {
            continue;
        };
        if record["ForTest"].is_string() || name.ends_with(".test") {
            continue;
        }
        let owner = if record["Standard"] == true {
            let Some(dir) = record["Dir"].as_str().map(Path::new) else {
                continue;
            };
            let id = format!("stdlib:{name}");
            let sources = record["GoFiles"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str);
            let source = sources
                .map(|file| dir.join(file))
                .find(|file| file.is_file());
            standard.insert(name.to_owned());
            packages.insert(
                id.clone(),
                json!({"name":name,"version":version,"origin":"standard","installed":true,
                "sourceRoots":[dir],"source":source,"dependencies":[]}),
            );
            id
        } else if let Some(id) = record["Module"]["Path"]
            .as_str()
            .filter(|id| packages.contains_key(*id))
        {
            id.to_owned()
        } else {
            continue;
        };
        for (field, kind) in [
            ("Imports", "normal"),
            ("TestImports", "test"),
            ("XTestImports", "test"),
        ] {
            for item in record[field]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                imports.insert((owner.clone(), item.to_owned(), kind));
            }
        }
    }
    for (owner, target, kind) in imports {
        if !standard.contains(&target) {
            continue;
        }
        packages.get_mut(&owner).and_then(|record|record["dependencies"].as_array_mut()).expect("collected package")
            .push(json!({"package":format!("stdlib:{target}"),"alias":target,"kind":kind,"optional":false,"declared":false}));
    }
    Ok(())
}

fn first_source(directory: &Path) -> Option<PathBuf> {
    let main = directory.join("main.go");
    if main.is_file() {
        return Some(main);
    }
    let mut files: Vec<_> = fs::read_dir(directory)
        .ok()?
        .flatten()
        .map(|f| f.path())
        .filter(|p| {
            p.is_file()
                && p.extension().is_some_and(|e| e == "go")
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| !n.ends_with("_test.go"))
        })
        .collect();
    files.sort();
    files.into_iter().next()
}
