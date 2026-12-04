//! Describe a package-manager invocation without changing the project.
use super::{json_file, node};
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Action {
    Add,
    Update,
    Remove,
}

#[derive(Deserialize)]
struct Request {
    action: Action,
    name: String,
    version: String,
    #[serde(default)]
    alias: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    platform: Option<String>,
    #[serde(default)]
    resolved: String,
}

#[derive(Serialize)]
struct Plan {
    program: String,
    arguments: Vec<String>,
    files: Vec<PathBuf>,
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidInput.into()
}

impl Request {
    fn key(&self) -> &str {
        if self.alias.is_empty() {
            &self.name
        } else {
            &self.alias
        }
    }

    fn versioned(&self, separator: &str, fallback: &str) -> String {
        let version = if self.version.is_empty() {
            fallback
        } else {
            &self.version
        };
        if version.is_empty() {
            self.name.clone()
        } else {
            format!("{}{separator}{version}", self.name)
        }
    }
}

fn cargo(dir: &Path, r: &Request) -> io::Result<Plan> {
    let valid = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    };
    if !valid(&r.name) || !valid(r.key()) {
        return Err(invalid());
    }
    let location = super::output(Command::new("cargo").current_dir(dir).args([
        "locate-project",
        "--workspace",
        "--message-format",
        "plain",
    ]))?;
    let manifest = PathBuf::from(
        std::str::from_utf8(&location)
            .map_err(|_| invalid())?
            .trim(),
    );
    let arguments = match r.action {
        Action::Add => vec!["add".into(), r.versioned("@", "")],
        Action::Update => {
            let mut args = vec![
                "update".into(),
                "-p".into(),
                if r.resolved.is_empty() {
                    r.name.clone()
                } else {
                    format!("{}@{}", r.name, r.resolved)
                },
            ];
            if !r.version.is_empty() {
                args.extend(["--precise".into(), r.version.clone()]);
            }
            args
        }
        Action::Remove => {
            let mut args = vec!["remove".into(), r.key().to_owned()];
            if r.kind == "dev" || r.kind == "build" {
                args.push(format!("--{}", r.kind));
            }
            if let Some(platform) = &r.platform {
                args.extend(["--target".into(), platform.clone()]);
            }
            args
        }
    };
    Ok(Plan {
        program: "cargo".into(),
        arguments,
        files: vec![
            dir.join("Cargo.toml"),
            manifest.with_file_name("Cargo.lock"),
        ],
    })
}

fn go(dir: &Path, r: &Request) -> io::Result<Plan> {
    if !r.name.contains('.')
        || !r.name.split('/').all(|part| {
            !matches!(part, "" | "." | "..")
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'~'))
        })
    {
        return Err(invalid());
    }
    let spec = match r.action {
        Action::Remove => format!("{}@none", r.name),
        Action::Add => r.versioned("@", "latest"),
        Action::Update => r.versioned("@", "upgrade"),
    };
    let mut files = vec![dir.join("go.mod"), dir.join("go.sum")];
    let output = super::output(Command::new("go").current_dir(dir).args(["env", "GOWORK"]))?;
    let work = std::str::from_utf8(&output).map_err(|_| invalid())?.trim();
    if !work.is_empty() && work != "off" {
        files.push(PathBuf::from(format!("{work}.sum")));
    }
    Ok(Plan {
        program: "go".into(),
        arguments: vec!["get".into(), spec],
        files,
    })
}

fn composer(dir: &Path, r: &Request) -> io::Result<Plan> {
    if !super::composer::valid_package_name(&r.name)
        && !matches!(
            r.name.as_str(),
            "php" | "composer-plugin-api" | "composer-runtime-api"
        )
        && !r.name.starts_with("ext-")
        && !r.name.starts_with("lib-")
    {
        return Err(invalid());
    }
    let mut args: Vec<String> = match r.action {
        Action::Add => vec!["require".into(), r.versioned(":", "")],
        Action::Update => vec!["update".into(), r.versioned(":", "")],
        Action::Remove => vec!["remove".into(), r.name.clone()],
    };
    if r.action == Action::Remove && r.kind == "dev" {
        args.push("--dev".into());
    }
    args.push("--no-interaction".into());
    Ok(Plan {
        program: "composer".into(),
        arguments: args,
        files: vec![dir.join("composer.json"), dir.join("composer.lock")],
    })
}

fn javascript(dir: &Path, r: &Request) -> io::Result<Plan> {
    let key = r.key();
    if !node::name_ok(key) || key.starts_with('-') {
        return Err(invalid());
    }
    let root = node::root_for(dir)?;
    let manifest = json_file::read(&root.join("package.json"))?;
    let locks = [
        ("pnpm", "pnpm-lock.yaml"),
        ("yarn", "yarn.lock"),
        ("bun", "bun.lock"),
        ("bun", "bun.lockb"),
        ("npm", "npm-shrinkwrap.json"),
        ("npm", "package-lock.json"),
    ];
    let program = if let Some(field) = manifest["packageManager"].as_str() {
        field.split('@').next().ok_or_else(invalid)?
    } else {
        locks
            .iter()
            .find(|(_, file)| root.join(file).is_file())
            .map(|(p, _)| *p)
            .or_else(|| {
                [
                    ("pnpm", "pnpm-workspace.yaml"),
                    ("yarn", ".yarnrc.yml"),
                    ("yarn", ".yarnrc"),
                    ("bun", "bunfig.toml"),
                ]
                .into_iter()
                .find(|(_, file)| root.join(file).is_file())
                .map(|(p, _)| p)
            })
            .unwrap_or("npm")
    };
    let lock = locks
        .iter()
        .filter(|(p, _)| *p == program)
        .find(|(_, file)| root.join(file).is_file())
        .or_else(|| {
            locks
                .iter()
                .rev()
                .find(|(p, file)| *p == program && *file != "bun.lockb")
        })
        .ok_or_else(invalid)?
        .1;
    let mut args: Vec<String> = match r.action {
        Action::Add => vec![
            if program == "npm" { "install" } else { "add" }.into(),
            r.versioned("@", ""),
        ],
        Action::Remove => vec![
            if program == "npm" {
                "uninstall"
            } else {
                "remove"
            }
            .into(),
            key.into(),
        ],
        Action::Update if program == "yarn" || !r.version.is_empty() => {
            let package = json_file::read(&dir.join("package.json"))?;
            let (group, req) = [
                "dependencies",
                "devDependencies",
                "optionalDependencies",
                "peerDependencies",
            ]
            .iter()
            .find_map(|g| Some((*g, package[g][key].as_str()?)))
            .ok_or_else(invalid)?;
            let spec = if r.version.is_empty() {
                req.to_owned()
            } else if let Some(alias) = req.strip_prefix("npm:") {
                let actual = alias
                    .rsplit_once('@')
                    .filter(|(name, _)| !name.is_empty())
                    .map_or(alias, |(name, _)| name);
                if node::name_ok(actual) {
                    format!("npm:{actual}@{}", r.version)
                } else {
                    r.version.clone()
                }
            } else {
                r.version.clone()
            };
            let mut args = vec![
                if program == "npm" { "install" } else { "add" }.into(),
                format!("{key}@{spec}"),
            ];
            match group {
                "devDependencies" => args.push("-D".into()),
                "optionalDependencies" => args.push("-O".into()),
                "peerDependencies" => args.push(
                    if program == "npm" {
                        "--save-peer"
                    } else {
                        "--peer"
                    }
                    .into(),
                ),
                _ => {}
            }
            args
        }
        Action::Update => vec!["update".into(), key.into()],
    };
    if program == "pnpm"
        && dir == root
        && root.join("pnpm-workspace.yaml").is_file()
        && args[0] == "add"
    {
        args.push("--workspace-root".into());
    }
    let mut files = vec![dir.join("package.json"), root.join(lock)];
    // Yarn saves every workspace manifest and may normalize unrelated formatting.
    if program == "yarn" {
        for member in node::workspaces(&root, &manifest)? {
            if member != dir {
                files.push(member.join("package.json"));
            }
        }
    } else if root != dir {
        files.push(root.join("package.json"));
    }
    if program == "bun" && lock == "bun.lockb" {
        files.push(root.join("bun.lock"));
    }
    Ok(Plan {
        program: program.into(),
        arguments: args,
        files,
    })
}

pub(crate) fn run() -> io::Result<()> {
    let mut args = std::env::args().skip(2);
    let adapter = args.next().ok_or_else(invalid)?;
    let payload = args.next().ok_or_else(invalid)?;
    let r: Request = serde_json::from_str(&payload)?;
    let dir = std::env::current_dir()?;
    if r.name.is_empty()
        || r.name.starts_with('-')
        || r.name.len() > 256
        || r.version.len() > 192
        || r.version.starts_with('-')
        || r.version.contains(['\n', '\r', '\0'])
        || r.key().starts_with('-')
    {
        return Err(invalid());
    }
    let plan = match adapter.as_str() {
        "cargo" => cargo(&dir, &r)?,
        "go" => go(&dir, &r)?,
        "composer" => composer(&dir, &r)?,
        "node" => javascript(&dir, &r)?,
        _ => return Err(invalid()),
    };
    serde_json::to_writer(io::stdout().lock(), &plan)?;
    Ok(())
}

#[cfg(test)]
mod tests;
