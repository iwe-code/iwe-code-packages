//! Match static class and animation names within their component and stylesheet imports.

mod markup;
mod stylesheet;

use super::Project;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    path::{Path, PathBuf},
};
use url::Url;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Class,
    Animation,
}

struct Name {
    value: String,
    range: Range<usize>,
    kind: Kind,
    definition: bool,
}

#[derive(Default)]
struct Document {
    names: Vec<Name>,
    imports: Vec<String>,
}

impl Document {
    fn name(&mut self, value: &str, range: Range<usize>, kind: Kind, definition: bool) {
        if !value.is_empty() {
            self.names.push(Name {
                value: value.to_owned(),
                range,
                kind,
                definition,
            });
        }
    }
}

fn extension(path: &Path) -> &str {
    path.extension().and_then(|ext| ext.to_str()).unwrap_or("")
}
fn is_css(path: &Path) -> bool {
    matches!(extension(path), "css" | "pcss" | "postcss")
}
fn matches_file(path: &Path) -> bool {
    (is_css(path)
        || matches!(
            extension(path),
            "html" | "htm" | "jsx" | "tsx" | "vue" | "svelte"
        ))
        && !path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().contains(".module."))
}
fn analyze(path: &Path, source: &str) -> Document {
    let mut document = Document::default();
    if is_css(path) {
        stylesheet::collect(&mut document, source, 0);
    } else {
        markup::collect(&mut document, source, extension(path));
    }
    document
}
fn package(project: &Project, path: &Path) -> PathBuf {
    path.ancestors()
        .skip(1)
        .take_while(|p| p.starts_with(&project.root))
        .find(|p| p.join("package.json").is_file())
        .unwrap_or(&project.root)
        .to_path_buf()
}
fn resolve(owner: &Path, path: &Path, import: &str) -> Option<PathBuf> {
    if import.is_empty() || import.starts_with("//") || Url::parse(import).is_ok() {
        return None;
    }
    let mut url = if let Some(local) = import.strip_prefix('/') {
        Url::from_directory_path(owner).ok()?.join(local).ok()?
    } else {
        Url::from_file_path(path).ok()?.join(import).ok()?
    };
    url.set_query(None);
    url.set_fragment(None);
    let path = url.to_file_path().ok()?.canonicalize().ok()?;
    (path.starts_with(owner) && matches_file(&path) && is_css(&path)).then_some(path)
}

struct Source {
    text: String,
    doc: Document,
}
struct Files<'a> {
    project: &'a Project,
    owner: PathBuf,
    loaded: BTreeMap<PathBuf, Source>,
    bytes: usize,
}
impl Files<'_> {
    fn load(&mut self, path: &Path) -> Option<&Source> {
        if !self.loaded.contains_key(path) {
            if self.loaded.len() >= 256 || self.bytes >= 16 * 1024 * 1024 {
                return None;
            }
            let text = self.project.read(path)?;
            self.bytes += text.len();
            if self.bytes > 16 * 1024 * 1024 {
                return None;
            }
            self.loaded.insert(
                path.to_owned(),
                Source {
                    doc: analyze(path, &text),
                    text,
                },
            );
        }
        self.loaded.get(path)
    }

    fn linked(&mut self, host: &Path) -> BTreeSet<PathBuf> {
        let mut found = BTreeSet::new();
        let mut pending = vec![host.to_owned()];
        while let Some(path) = pending.pop() {
            if !found.insert(path.clone()) {
                continue;
            }
            let Some(doc) = self.load(&path) else {
                continue;
            };
            let imports = doc.doc.imports.clone();
            for reference in imports {
                if let Some(target) = resolve(&self.owner, &path, &reference) {
                    pending.push(target);
                }
            }
        }
        found
    }

    fn visible(&mut self, user: &Path, definition: &Path, symbol: &str, kind: Kind) -> bool {
        if user == definition {
            return true;
        }
        if !is_css(definition) {
            return false;
        }
        let Some(source) = self.load(user) else {
            return false;
        };
        if !is_css(user)
            && source
                .doc
                .names
                .iter()
                .any(|n| n.definition && n.value == symbol && n.kind == kind)
        {
            return false;
        }
        if !source.doc.imports.is_empty() || is_css(user) {
            return self.linked(user).contains(definition);
        }
        true
    }
}

pub(super) fn locations(
    project: &Project,
    path: &Path,
    offset: usize,
    references: bool,
    include_declaration: bool,
) -> Option<Vec<Value>> {
    let path = path.canonicalize().ok()?;
    if !matches_file(&path) {
        return None;
    }
    let owner = package(project, &path);
    let mut files = Files {
        project,
        owner: owner.clone(),
        loaded: BTreeMap::new(),
        bytes: 0,
    };
    let source = files.load(&path)?;
    let token = source
        .doc
        .names
        .iter()
        .find(|name| name.range.contains(&offset))?;
    let (symbol, kind, is_definition) = (token.value.clone(), token.kind, token.definition);
    let matches_name = |n: &Name| n.value == symbol && n.kind == kind;
    let local_definition = source
        .doc
        .names
        .iter()
        .any(|n| n.definition && matches_name(n));
    let global = !local_definition && source.doc.imports.is_empty() && !is_css(&path);
    let mut candidates = files.linked(&path);
    if references || global {
        let walker = ignore::WalkBuilder::new(&owner)
            .require_git(false)
            .follow_links(false)
            .max_depth(Some(32))
            .sort_by_file_name(|a, b| a.cmp(b))
            .filter_entry(|entry| {
                if entry.depth() == 0 {
                    return true;
                }
                if entry.file_type().is_some_and(|kind| kind.is_dir()) {
                    return !matches!(
                        entry.file_name().to_str(),
                        Some("node_modules" | "dist" | "out" | "build" | "vendor" | "target")
                    ) && !entry.path().join("package.json").is_file();
                }
                entry.file_type().is_some_and(|kind| kind.is_file())
            })
            .build();
        candidates.extend(
            walker
                .take(super::SCAN_LIMIT)
                .filter_map(Result::ok)
                .filter(|entry| {
                    entry.file_type().is_some_and(|kind| kind.is_file())
                        && matches_file(entry.path())
                })
                .take(256)
                .map(|entry| entry.into_path()),
        );
    }
    let mut definitions = BTreeSet::new();
    for candidate in &candidates {
        if (!is_definition || &path == candidate)
            && files.visible(&path, candidate, &symbol, kind)
            && files.load(candidate).is_some_and(|src| {
                src.doc
                    .names
                    .iter()
                    .any(|n| n.definition && matches_name(n))
            })
        {
            definitions.insert(candidate.clone());
        }
    }
    if definitions.is_empty() {
        return Some(Vec::new());
    }
    let mut hits = Vec::new();
    for candidate in candidates {
        let definition = definitions.contains(&candidate);
        let usages = references
            && definitions
                .iter()
                .any(|target| files.visible(&candidate, target, &symbol, kind));
        if !((!references || include_declaration) && definition || usages) {
            continue;
        }
        let Some(file) = files.load(&candidate) else {
            continue;
        };
        let uri = Url::from_file_path(&candidate).ok()?;
        for name in &file.doc.names {
            if !matches_name(name)
                || (if name.definition {
                    !(definition && (!references || include_declaration))
                } else {
                    !usages
                })
            {
                continue;
            }
            let pos = |byte| {
                let prefix = &file.text[..byte];
                json!({"line":prefix.matches('\n').count(),"character":prefix.rsplit('\n').next().unwrap_or("").encode_utf16().count()})
            };
            hits.push(json!({"uri":uri.as_str(),"range":{"start":pos(name.range.start),"end":pos(name.range.end)}}));
        }
    }
    Some(hits)
}

#[cfg(test)]
mod tests;
