//! Report the local project graph for the signed language profile.

mod cargo;
mod composer;
mod go;
mod json_file;
pub(super) mod management;
mod node;
#[cfg(test)]
mod tests;
use std::{
    io::{self, Read},
    process::{Command, Stdio},
};

fn output(command: &mut Command) -> io::Result<Vec<u8>> {
    let (status, bytes) = capture(command)?;
    if !status.success() {
        return Err(io::Error::other("Project metadata unavailable"));
    }
    Ok(bytes)
}

fn capture(command: &mut Command) -> io::Result<(std::process::ExitStatus, Vec<u8>)> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut bytes = Vec::new();
    let limit = 64 * 1024 * 1024;
    let read = child
        .stdout
        .take()
        .expect("piped project metadata")
        .take(limit + 1)
        .read_to_end(&mut bytes);
    if read.is_err() || bytes.len() as u64 > limit {
        let _ = child.kill();
        let _ = child.wait();
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok((child.wait()?, bytes))
}

pub(super) fn open_archive() -> io::Result<()> {
    let input = std::env::args().nth(2).ok_or(io::ErrorKind::InvalidInput)?;
    let request = serde_json::from_str(&input)?;
    let location = node::archive::open(request)?;
    serde_json::to_writer(io::stdout().lock(), &location)?;
    Ok(())
}

pub(super) fn run() -> io::Result<()> {
    let mut model = match std::env::args().nth(2).as_deref() {
        Some("cargo") => cargo::load(
            &std::env::current_dir()?,
            &std::env::args().nth(3).unwrap_or_default(),
        )?,
        Some("composer") => {
            let directory = std::env::current_dir()?;
            let owner = std::env::var_os("QIWE_LANGUAGE_PROJECT_ROOT")
                .filter(|path| !path.is_empty())
                .and_then(|root| composer::owner(&directory, std::path::Path::new(&root)));
            composer::load(owner.as_deref().unwrap_or(&directory))?
        }
        Some("go") => go::load(&std::env::current_dir()?)?,
        Some("node") => {
            let directory = std::env::current_dir()?;
            let workspace =
                std::env::var_os("QIWE_LANGUAGE_PROJECT_ROOT").map(std::path::PathBuf::from);
            let owner = workspace
                .as_deref()
                .and_then(|root| node::installed_owner(&directory, root));
            node::load(owner.as_deref().unwrap_or(&directory))?
        }
        _ => return Err(io::ErrorKind::Unsupported.into()),
    };
    model["managesDependencies"] = serde_json::Value::Bool(true);
    serde_json::to_writer(io::stdout().lock(), &model)?;
    Ok(())
}
