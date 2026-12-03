//! Match the filesystem routes that can serve a literal Next.js Link destination.

use super::{Project, valid_relative};
use std::{
    cmp::Ordering,
    path::{Path, PathBuf},
};

pub(super) fn pages(project: &Project, href: &str) -> Option<Vec<PathBuf>> {
    let url = href.split(['?', '#']).next()?.strip_prefix('/')?;
    let route = url.trim_end_matches('/');
    if url.starts_with('/') || (!route.is_empty() && !valid_relative(route)) {
        return None;
    }
    let parts: Vec<_> = if route.is_empty() {
        Vec::new()
    } else {
        route.split('/').collect()
    };
    if parts
        .iter()
        .any(|part| part.is_empty() || matches!(*part, "." | ".."))
    {
        return None;
    }
    let mut hits = Vec::new();
    let mut best = Vec::new();
    for router in ["app", "pages"] {
        let mut root = project.root.join(router);
        if !root.is_dir() {
            root = project.root.join("src").join(router);
        }
        for file in project.files(&root) {
            let Some(pattern) = segments(&root, &file, router == "app") else {
                continue;
            };
            let Some(rank) = rank(&pattern, &parts) else {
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
            hits.push(file);
        }
    }
    Some(hits)
}

fn segments<'a>(root: &Path, file: &'a Path, app: bool) -> Option<Vec<&'a str>> {
    if !matches!(file.extension()?.to_str()?, "ts" | "tsx" | "js" | "jsx") {
        return None;
    }
    let stem = file.file_stem()?.to_str()?;
    let mut parts = Vec::new();
    for name in file.parent()?.strip_prefix(root).ok()?.iter() {
        let name = name.to_str()?;
        if app {
            if name.starts_with(['_', '@']) || name.starts_with("(.") {
                return None;
            }
            if name.starts_with('(') && name.ends_with(')') {
                continue;
            }
        }
        parts.push(name);
    }
    if app {
        if stem != "page" {
            return None;
        }
    } else {
        if parts.first() == Some(&"api")
            || (parts.is_empty() && matches!(stem, "_app" | "_document" | "_error"))
            || stem.ends_with(".d")
        {
            return None;
        }
        if stem != "index" {
            parts.push(stem);
        }
    }
    Some(parts)
}

/// Earlier literal segments take precedence. Exact endings beat empty optional catch-alls.
fn rank(pattern: &[&str], mut url: &[&str]) -> Option<Vec<u8>> {
    let mut result = Vec::new();
    for (index, &segment) in pattern.iter().enumerate() {
        let optional = segment.starts_with("[[...") && segment.ends_with("]]");
        let catch_all = segment.starts_with("[...") && segment.ends_with(']');
        if optional || catch_all {
            if index + 1 != pattern.len() || (url.is_empty() && !optional) {
                return None;
            }
            if url.iter().any(|part| part.contains(['[', ']'])) && url != [segment] {
                return None;
            }
            result.push(if optional { 1 } else { 2 });
            return Some(result);
        }
        let (&part, remaining) = url.split_first()?;
        url = remaining;
        if segment == part {
            result.push(4);
        } else if segment.starts_with('[') && segment.ends_with(']') && !part.contains(['[', ']']) {
            result.push(3);
        } else {
            return None;
        }
    }
    if !url.is_empty() {
        return None;
    }
    result.push(5);
    Some(result)
}
