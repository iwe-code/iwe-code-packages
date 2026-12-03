//! Source navigation for conventional Nuxt and SvelteKit projects.

use super::{Framework, Link, Project, Token, is_tail, tokens, valid_relative};
use std::{
    cmp::Ordering,
    path::{Path, PathBuf},
};

type Target = (PathBuf, usize, usize);

/// Locate an identifier or a literal attribute in the original component snapshot.
pub(super) fn reference<'a>(
    framework: Framework,
    path: &Path,
    source: &'a str,
    offset: usize,
) -> Option<Link<'a>> {
    let prefix = source.get(..offset)?;
    if prefix.rfind("<!--") > prefix.rfind("-->") {
        return None;
    }
    let script = prefix.rfind("<script");
    if script > prefix.rfind("</script>")
        || matches!(
            path.extension().and_then(|ext| ext.to_str()),
            Some("ts" | "js")
        )
    {
        if framework != Framework::Nuxt {
            return None;
        }
        let begin = script
            .and_then(|s| source[s..].find('>').map(|i| s + i + 1))
            .unwrap_or(0);
        let end = source[begin..]
            .find("</script>")
            .map_or(source.len(), |i| begin + i);
        let seq = tokens(&source[begin..end], Framework::Next);
        let pos = seq.iter().position(|t| {
            !t.literal && begin + t.start <= offset && offset < begin + t.start + t.value.len()
        })?;
        let name = seq[pos].value;
        if !name.starts_with("use")
            || !name.chars().nth(3).is_some_and(char::is_uppercase)
            || seq.get(pos + 1)?.value != "("
            || is_tail(&seq[..pos], &["."])
            || local_binding(&seq, name)
        {
            return None;
        }
        return Some(Link::Composable(name));
    }
    if prefix.rfind("<style") > prefix.rfind("</style>") {
        return None;
    }
    let start = prefix.rfind('<')?;
    let end = start + source[start..].find('>')?;
    if offset > end {
        return None;
    }
    let tag = &source[start + 1..end];
    let tag = tag.strip_prefix('/').unwrap_or(tag);
    let name = tag
        .split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_'))
        .next()?;
    if name.is_empty() {
        return None;
    }
    let local = offset.checked_sub(end - tag.len())?;
    if local < name.len()
        && framework == Framework::Nuxt
        && (name.starts_with(char::is_uppercase) || name.contains('-'))
    {
        if let Some((_, script)) = source.split_once("<script")
            && let Some((script, _)) = script.split_once("</script>")
            && local_binding(&tokens(script, Framework::Next), &pascal(name))
        {
            return None;
        }
        return Some(Link::Component(name));
    }
    let attribute = match (framework, name) {
        (Framework::Nuxt, "NuxtLink" | "nuxt-link") => "to",
        (Framework::SvelteKit, "a") => "href",
        _ => return None,
    };
    let seq = tokens(tag, Framework::Next);
    let i = seq
        .iter()
        .position(|t| t.literal && t.start <= local && local <= t.start + t.value.len())?;
    if !is_tail(&seq[..i], &[attribute, "="]) || i < 2 {
        return None;
    }
    let attr = seq[i - 2];
    if !tag[..attr.start].ends_with(char::is_whitespace) || seq[i].value.contains(['{', '}']) {
        return None;
    }
    Some(Link::Page(seq[i].value))
}

fn local_binding(seq: &[Token<'_>], name: &str) -> bool {
    let mut importing = false;
    for (index, token) in seq.iter().enumerate() {
        if token.literal || matches!(token.value, ";" | "from") {
            importing = false;
        } else if token.value == "import" {
            importing = true;
        } else if token.value == name
            && (importing
                || ["let", "const", "var", "function", "class", "as"]
                    .iter()
                    .any(|kind| is_tail(&seq[..index], &[*kind])))
        {
            return true;
        }
    }
    false
}

/// Return None for an explicitly configured path that requires evaluating project code.
fn configured_directory(
    project: &Project,
    names: &[&str],
    setting: &[&str],
    default: PathBuf,
) -> Option<PathBuf> {
    let Some(config) = names
        .iter()
        .find_map(|name| project.read(&project.root.join(name)))
    else {
        return Some(default);
    };
    let seq = tokens(&config, Framework::Next);
    let (key, parents) = setting.split_last()?;
    let mut scope = vec![];
    let mut found = None;
    for (i, token) in seq.iter().enumerate() {
        if !token.literal && token.value == "{" {
            let field = if i >= 2 && is_tail(&seq[..i], &[":"]) {
                seq[i - 2].value
            } else {
                ""
            };
            scope.push(field);
        } else if !token.literal && token.value == "}" {
            scope.pop();
        } else if token.value == *key
            && scope.first() == Some(&"")
            && scope.get(1..) == Some(parents)
            && seq.get(i + 1).is_some_and(|t| !t.literal && t.value == ":")
        {
            if found.is_some() {
                return None;
            }
            found = Some(seq.get(i..i + 4)?);
        }
    }
    let Some(value) = found else {
        return Some(default);
    };
    if !value[2].literal || value[2].value.starts_with('/') || !matches!(value[3].value, "," | "}")
    {
        return None;
    }
    let path = value[2]
        .value
        .strip_prefix("./")
        .unwrap_or(value[2].value)
        .trim_end_matches('/');
    if path.is_empty() || path == "." {
        return Some(project.root.clone());
    }
    valid_relative(path).then(|| project.root.join(path))
}

/// Nuxt 4 uses the app directory. Nuxt 3 projects commonly keep these folders at the root.
fn nuxt_directory(project: &Project, directory: &str) -> Option<PathBuf> {
    let app = project.root.join("app");
    let default = if app.join(directory).is_dir() {
        app
    } else {
        project.root.clone()
    };
    let source = configured_directory(
        project,
        &[
            "nuxt.config.ts",
            "nuxt.config.mts",
            "nuxt.config.js",
            "nuxt.config.mjs",
        ],
        &["srcDir"],
        default,
    )?;
    Some(source.join(directory))
}

fn pascal(value: &str) -> String {
    let mut out = String::new();
    for word in value.split(['-', '_', '.']).filter(|part| !part.is_empty()) {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.extend(chars);
        }
    }
    out
}

pub(super) fn components(project: &Project, tag: &str) -> Vec<Target> {
    let name = pascal(tag);
    if let Some(source) = generated_source(project, &name, true) {
        return vec![(source, 0, 0)];
    }
    let Some(root) = nuxt_directory(project, "components") else {
        return vec![];
    };
    project
        .files(&root)
        .filter_map(|file| {
            if file.extension()?.to_str()? != "vue" {
                return None;
            }
            let stem = file.file_stem()?.to_str()?;
            let stem = stem
                .strip_suffix(".client")
                .or_else(|| stem.strip_suffix(".server"))
                .unwrap_or(stem);
            let prefix = file
                .parent()?
                .strip_prefix(&root)
                .ok()?
                .iter()
                .map(|part| part.to_str().map(pascal))
                .collect::<Option<Vec<_>>>()?
                .join("");
            let leaf = pascal(stem);
            let component = if leaf == "Index" && !prefix.is_empty() {
                prefix
            } else if leaf.starts_with(&prefix) {
                leaf
            } else {
                format!("{prefix}{leaf}")
            };
            (component == name).then_some((file, 0, 0))
        })
        .collect()
}

pub(super) fn composables(project: &Project, name: &str) -> Vec<Target> {
    if let Some(file) = generated_source(project, name, false)
        && let Some(target) = exported_symbol(project, file, name)
    {
        return vec![target];
    }
    let Some(root) = nuxt_directory(project, "composables") else {
        return vec![];
    };
    project
        .files(&root)
        .filter(|p| {
            p.parent() == Some(root.as_path())
                && matches!(
                    p.extension().and_then(|ext| ext.to_str()),
                    Some("ts" | "js" | "mts" | "mjs")
                )
                && !p.to_string_lossy().ends_with(".d.ts")
        })
        .filter_map(|file| exported_symbol(project, file, name))
        .collect()
}

fn exported_symbol(project: &Project, file: PathBuf, name: &str) -> Option<Target> {
    let source = project.read(&file)?;
    let seq = tokens(&source, Framework::Next);
    let exported = seq
        .iter()
        .enumerate()
        .find(|(i, t)| {
            !t.literal
                && t.value == name
                && ["function", "const", "let", "class"].iter().any(|kind| {
                    is_tail(&seq[..*i], &["export", kind])
                        || is_tail(&seq[..*i], &["export", "async", kind])
                })
        })
        .map(|(_, t)| *t)
        .or_else(|| {
            let stem = pascal(file.file_stem()?.to_str()?);
            (stem == pascal(name))
                .then(|| {
                    seq.windows(2)
                        .find(|w| is_tail(w, &["export", "default"]))
                        .map(|w| w[1])
                })
                .flatten()
        })?;
    let before = &source[..exported.start];
    Some((
        file,
        before.bytes().filter(|b| *b == b'\n').count(),
        before.rsplit('\n').next()?.encode_utf16().count(),
    ))
}

/// Generated Nuxt declarations identify custom directories and lazy components after preparation.
fn generated_source(project: &Project, name: &str, component: bool) -> Option<PathBuf> {
    let root = project.root.join(".nuxt");
    let declaration = if component {
        "components.d.ts"
    } else {
        "imports.d.ts"
    };
    let content = project.read(&root.join(declaration))?;
    for line in content.lines().filter(|line| line.contains(name)) {
        let seq = tokens(line, Framework::Next);
        let path = if component {
            if !(is_tail(seq.get(..3).unwrap_or_default(), &["export", "const", name])) {
                continue;
            }
            seq.windows(3)
                .find(|w| is_tail(&w[..2], &["import", "("]) && w[2].literal)
                .map(|w| w[2].value)
        } else {
            let Some(index) = seq.iter().position(|t| !t.literal && t.value == "from") else {
                continue;
            };
            if !is_tail(seq.get(..2).unwrap_or_default(), &["export", "{"])
                || !seq[..index].iter().any(|t| !t.literal && t.value == name)
            {
                continue;
            }
            seq.get(index + 1).filter(|t| t.literal).map(|t| t.value)
        };
        let Some(path) = path.filter(|p| p.starts_with("../") || p.starts_with("./")) else {
            continue;
        };
        let path = root.join(path);
        for file in std::iter::once(path.clone()).chain(
            ["ts", "js", "mts", "mjs"]
                .into_iter()
                .map(|ext| path.with_extension(ext)),
        ) {
            if let Ok(file) = file.canonicalize()
                && file.starts_with(&project.root)
                && file.is_file()
                && !file
                    .strip_prefix(&project.root)
                    .ok()?
                    .components()
                    .any(|c| c.as_os_str() == "node_modules")
            {
                return Some(file);
            }
        }
    }
    None
}

pub(super) fn pages(project: &Project, href: &str) -> Option<Vec<Target>> {
    let url = href.split(['?', '#']).next()?.strip_prefix('/')?;
    if url.starts_with('/') {
        return None;
    }
    let url = url.trim_end_matches('/');
    if !url.is_empty()
        && (!valid_relative(url)
            || url
                .split('/')
                .any(|s| s.is_empty() || s == "." || s == ".."))
    {
        return None;
    }
    let parts = if url.is_empty() {
        vec![]
    } else {
        url.split('/').collect()
    };
    let nuxt = project.framework == Framework::Nuxt;
    let root = if nuxt {
        nuxt_directory(project, "pages")?
    } else {
        configured_directory(
            project,
            &["svelte.config.js", "svelte.config.ts", "svelte.config.mjs"],
            &["kit", "files", "routes"],
            project.root.join("src/routes"),
        )?
    };
    let mut hits = Vec::new();
    let mut best = Vec::new();
    for file in project.files(&root) {
        let Some(pattern) = route_segments(&root, &file, nuxt) else {
            continue;
        };
        let Some(rank) = route_rank(&pattern, &parts) else {
            continue;
        };
        match rank.cmp(&best) {
            Ordering::Less => continue,
            Ordering::Greater => {
                best = rank;
                hits.clear();
            }
            Ordering::Equal => {}
        }
        hits.push((file, 0, 0));
    }
    Some(hits)
}

/// Keep only the best score at each URL offset when an optional segment can be skipped.
fn route_rank(pattern: &[&str], parts: &[&str]) -> Option<Vec<u8>> {
    use std::collections::BTreeMap;
    let mut scores = BTreeMap::from([(0usize, Vec::new())]);
    for (index, &segment) in pattern.iter().enumerate() {
        let optional = segment
            .strip_prefix("[[")
            .and_then(|s| s.strip_suffix("]]"));
        let param = segment.strip_prefix('[').and_then(|s| s.strip_suffix(']'));
        let name = optional.or(param);
        if name.is_some_and(|n| {
            let id = n.strip_prefix("...").unwrap_or(n);
            id.is_empty() || !id.chars().all(|c| c.is_alphanumeric() || c == '_')
        }) || (name.is_none() && segment.contains(['[', ']']))
        {
            return None;
        }
        let catch = name.is_some_and(|n| n.starts_with("..."));
        let mut next = BTreeMap::new();
        for (at, rank) in &scores {
            let mut add = |at, score| {
                let mut candidate = rank.clone();
                candidate.push(score);
                let best = next.entry(at).or_insert_with(Vec::new);
                if candidate > *best {
                    *best = candidate;
                }
            };
            if optional.is_some() {
                add(*at, 1);
            }
            if catch {
                if index + 1 == pattern.len() && *at < parts.len() {
                    add(parts.len(), 2);
                }
            } else if let Some(part) = parts.get(*at) {
                if part == &segment {
                    add(*at + 1, 4);
                } else if name.is_some() && !part.contains(['[', ']']) {
                    add(*at + 1, if optional.is_some() { 2 } else { 3 });
                }
            }
        }
        scores = next;
    }
    let mut rank = scores.remove(&parts.len())?;
    rank.push(5);
    Some(rank)
}

fn route_segments<'a>(root: &Path, file: &'a Path, nuxt: bool) -> Option<Vec<&'a str>> {
    if (nuxt && file.extension()?.to_str()? != "vue")
        || (!nuxt && file.file_name()?.to_str()? != "+page.svelte")
    {
        return None;
    }
    let mut parts = vec![];
    for part in file.parent()?.strip_prefix(root).ok()?.iter() {
        let part = part.to_str()?;
        if !part.starts_with('(') || !part.ends_with(')') {
            parts.push(part);
        }
    }
    let stem = file.file_stem()?.to_str()?;
    if nuxt && stem != "index" {
        parts.push(stem);
    }
    // Named SvelteKit matchers run project code. The editor cannot statically select their routes.
    if parts.iter().any(|part| part.contains('=')) {
        return None;
    }
    Some(parts)
}
