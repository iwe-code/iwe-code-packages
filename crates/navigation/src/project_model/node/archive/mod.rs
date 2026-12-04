//! Open an installed Yarn archive in a read-only source cache after an explicit request.
use super::{entry, json_file, name_ok};
use serde::Deserialize;
use sha2::{Digest, Sha512};
use std::{
    fs,
    io::{self, Read},
    path::{Component, Path, PathBuf},
};

#[derive(Deserialize)]
pub(in crate::project_model) struct Request {
    path: PathBuf,
    name: String,
    checksum: String,
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

pub(super) fn cached_source(cache: &Path, checksum: &str, name: &str) -> io::Result<PathBuf> {
    let package = cache
        .canonicalize()?
        .join(checksum)
        .join("node_modules")
        .join(name);
    let manifest_path = package.join("package.json");
    if manifest_path.canonicalize()? != manifest_path
        || !manifest_path.metadata()?.permissions().readonly()
    {
        return Err(invalid());
    }
    let manifest = json_file::read(&manifest_path)?;
    if manifest["name"] != name {
        return Err(invalid());
    }
    let source = entry(&package, &manifest).ok_or(io::ErrorKind::NotFound)?;
    if !source.metadata()?.permissions().readonly() {
        return Err(invalid());
    }
    Ok(source)
}

pub(in crate::project_model) fn open(request: Request) -> io::Result<PathBuf> {
    let cache = std::env::var_os("QIWE_LANGUAGE_SOURCE_CACHE")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(invalid)?;
    unpack(&request, &cache)
}

fn unpack(request: &Request, cache: &Path) -> io::Result<PathBuf> {
    const LIMIT: u64 = 128 * 1024 * 1024;
    if !name_ok(&request.name)
        || request.checksum.len() != 128
        || !request.checksum.bytes().all(|b| b.is_ascii_hexdigit())
        || !request.path.is_absolute()
    {
        return Err(invalid());
    }
    let prefix = Path::new("node_modules").join(&request.name);
    let destination = cache.join(&request.checksum);
    let source = || cached_source(cache, &request.checksum, &request.name);
    if destination.is_dir() {
        return source();
    }
    let mut bytes = Vec::new();
    fs::File::open(&request.path)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT || format!("{:x}", Sha512::digest(&bytes)) != request.checksum {
        return Err(invalid());
    }
    let mut archive = zip::ZipArchive::new(io::Cursor::new(bytes)).map_err(|_| invalid())?;
    if archive.len() > 60_000 {
        return Err(invalid());
    }
    fs::create_dir_all(cache)?;
    let temp = tempfile::tempdir_in(cache)?;
    let mut size = 0;
    for i in 0..archive.len() {
        let mut item = archive.by_index(i).map_err(|_| invalid())?;
        let path = item.enclosed_name().ok_or_else(invalid)?;
        if !path.starts_with(&prefix) || item.is_dir() || item.is_symlink() {
            continue;
        }
        if !path.components().all(|c| matches!(c, Component::Normal(_)))
            || item.name().map_err(|_| invalid())?.contains(['\\', ':'])
        {
            return Err(invalid());
        }
        size += item.size().min(LIMIT + 1);
        if size > LIMIT {
            return Err(invalid());
        }
        let path = temp.path().join(path);
        fs::create_dir_all(path.parent().ok_or_else(invalid)?)?;
        let mut file = fs::File::create_new(&path)?;
        let intended = item.size();
        if io::copy(&mut (&mut item).take(intended + 1), &mut file)? != intended {
            return Err(invalid());
        }
        let mut permissions = file.metadata()?.permissions();
        permissions.set_readonly(true);
        file.set_permissions(permissions)?;
    }
    let manifest = json_file::read(&temp.path().join(&prefix).join("package.json"))?;
    if manifest["name"] != request.name {
        return Err(invalid());
    }
    match fs::rename(temp.path(), &destination) {
        Ok(()) => {}
        Err(_) if destination.is_dir() => {}
        Err(e) => return Err(e),
    }
    source()
}

#[cfg(test)]
mod tests;
