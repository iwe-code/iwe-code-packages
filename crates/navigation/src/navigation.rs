//! Resolve literal component routes, template names, and named routes inside the active project.

use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Component, Path, PathBuf},
};
use url::Url;
use walkdir::WalkDir;

mod kit;
mod less;
mod next;
mod react;
mod styles;
mod symfony;

const MAX_FILE: usize = 2 * 1024 * 1024;
const MAX_OPEN: usize = 80;
const SCAN_LIMIT: usize = 24_000;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Framework {
    Next,
    React,
    Styles,
    Less,
    Nuxt,
    SvelteKit,
    Django,
    Laravel,
    Symfony,
}

pub(super) struct Project {
    framework: Framework,
    root: PathBuf,
    open: HashMap<PathBuf, String>,
}

#[derive(Clone, Copy)]
struct Token<'a> {
    value: &'a str,
    start: usize,
    literal: bool,
}

enum Link<'a> {
    Component(&'a str),
    Composable(&'a str),
    Page(&'a str),
    Template(&'a str),
    Route(&'a str),
}

fn tokens(text: &str, framework: Framework) -> Vec<Token<'_>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        let byte = bytes[at];
        if byte.is_ascii_whitespace() {
            at += 1;
            continue;
        }
        if (framework != Framework::Next && byte == b'#')
            || (framework != Framework::Django && bytes[start..].starts_with(b"//"))
        {
            at += bytes[start..]
                .iter()
                .position(|&b| b == b'\n')
                .unwrap_or(bytes.len() - start);
            continue;
        }
        if framework != Framework::Django && bytes[start..].starts_with(b"/*") {
            at += bytes[start..]
                .windows(2)
                .position(|s| s == b"*/")
                .map_or(bytes.len() - start, |n| n + 2);
            continue;
        }
        let quoted = matches!(byte, b'"' | b'\'') || (framework == Framework::Next && byte == b'`');
        if quoted {
            at += 1;
            let triple =
                framework == Framework::Django && bytes.get(at..at + 2) == Some(&[byte, byte]);
            if triple {
                at += 2;
            }
            let begin = at;
            let mut escaped = false;
            while at < bytes.len() {
                if bytes[at] == b'\\' {
                    escaped = true;
                    at = bytes.len().min(at + 2);
                    continue;
                }
                if bytes[at] == byte
                    && (!triple || bytes.get(at..at + 3) == Some(&[byte, byte, byte]))
                {
                    break;
                }
                at += 1;
            }
            if at == bytes.len() {
                break;
            }
            out.push(Token {
                value: &text[begin..at],
                start: begin,
                literal: !triple && !escaped && (byte != b'`' || !text[begin..at].contains("${")),
            });
            at += if triple { 3 } else { 1 };
        } else {
            let width = text[start..].chars().next().map_or(1, char::len_utf8);
            at += width;
            if byte.is_ascii_alphanumeric() || byte == b'_' {
                while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
                    at += 1;
                }
            }
            out.push(Token {
                value: &text[start..at],
                start,
                literal: false,
            });
        }
    }
    out
}

fn is_tail(tokens: &[Token<'_>], suffix: &[&str]) -> bool {
    tokens.len() >= suffix.len()
        && tokens[tokens.len() - suffix.len()..]
            .iter()
            .zip(suffix)
            .all(|(t, s)| !t.literal && t.value == *s)
}

fn enclosing_expression<'a>(
    source: &'a str,
    offset: usize,
    start: &str,
    end: &str,
) -> Option<(&'a str, usize)> {
    let begin = source.get(..offset)?.rfind(start)? + start.len();
    let finish = begin + source[begin..].find(end)?;
    (offset < finish).then_some((&source[begin..finish], offset - begin))
}

fn blade_view(source: &str, offset: usize) -> Option<&str> {
    let start = source.get(..offset)?.rfind('@')?;
    if source[..start].ends_with('@') {
        return None;
    }
    let call = &source[start + 1..];
    let open = call.find('(')?;
    let target_argument = match call[..open].trim_end() {
        "extends" | "include" | "includeIf" | "each" | "component" | "includeIsolated" => 0,
        "includeWhen" | "includeUnless" => 1,
        _ => return None,
    };
    let args_start = start + open + 2;
    let args = &source[args_start..];
    // Include nested calls when locating the comma before a conditional view name.
    let before = args.get(..offset.checked_sub(args_start)?)?;
    let quote = before.rfind(['\'', '"'])?;
    let name = &args[quote + 1..];
    let delimiter = args[quote..].chars().next()?;
    let (name, tail) = name.split_once(delimiter)?;
    if name.contains(['$', '\\'])
        || offset > args_start + quote + 1 + name.len()
        || !matches!(tail.trim_start().chars().next(), Some(',' | ')'))
    {
        return None;
    }
    let mut depth = 0usize;
    let mut argument = 0;
    let mut at_start = true;
    for token in tokens(&args[..quote], Framework::Laravel) {
        if !token.literal {
            match token.value {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth = depth.checked_sub(1)?,
                "," if depth == 0 => {
                    argument += 1;
                    at_start = true;
                    continue;
                }
                _ => {}
            }
        }
        at_start = false;
    }
    (depth == 0 && at_start && argument == target_argument).then_some(name)
}

fn template_reference(framework: Framework, source: &str, offset: usize) -> Option<Link<'_>> {
    match framework {
        Framework::Django => {
            let (tag, local) = enclosing_expression(source, offset, "{%", "%}")?;
            let args = tokens(tag, framework);
            let name = args.get(1)?;
            if !name.literal || local < name.start || local > name.start + name.value.len() {
                return None;
            }
            match args.first()?.value {
                "url" => Some(Link::Route(name.value)),
                "include" | "extends" => Some(Link::Template(name.value)),
                _ => None,
            }
        }
        Framework::Laravel => {
            let prefix = source.get(..offset)?;
            if [("{{--", "--}}"), ("@verbatim", "@endverbatim")]
                .into_iter()
                .any(|(open, close)| {
                    prefix
                        .rfind(open)
                        .is_some_and(|start| prefix.rfind(close).is_none_or(|end| start > end))
                })
            {
                return None;
            }
            if let Some(name) = blade_view(source, offset) {
                return Some(Link::Template(name));
            }
            let (tag, local) = enclosing_expression(source, offset, "{{", "}}")
                .or_else(|| enclosing_expression(source, offset, "{!!", "!!}"))?;
            reference(framework, tag, local)
        }
        Framework::Next
        | Framework::React
        | Framework::Nuxt
        | Framework::SvelteKit
        | Framework::Symfony
        | Framework::Styles
        | Framework::Less => None,
    }
}

fn reference(framework: Framework, source: &str, offset: usize) -> Option<Link<'_>> {
    let seq = tokens(source, framework);
    let index = seq.iter().position(|t| {
        t.literal && t.start.saturating_sub(1) <= offset && offset <= t.start + t.value.len()
    })?;
    let before = &seq[..index];
    let value = seq[index].value;
    match framework {
        Framework::Nuxt
        | Framework::React
        | Framework::SvelteKit
        | Framework::Styles
        | Framework::Less
        | Framework::Symfony => None,
        Framework::Next => {
            let tag = before
                .iter()
                .rposition(|t| !t.literal && matches!(t.value, "<" | ">"))?;
            if before[tag].value != "<" {
                return None;
            }
            let component = before.get(tag + 1)?.value;
            let next_link = seq.windows(4).any(|w| {
                is_tail(&w[..3], &["import", component, "from"])
                    && w[3].literal
                    && w[3].value == "next/link"
            });
            let direct = is_tail(before, &["href", "="]);
            let expression = is_tail(before, &["href", "=", "{"])
                && seq
                    .get(index + 1)
                    .is_some_and(|next| !next.literal && next.value == "}");
            let pathname = is_tail(before, &["href", "=", "{", "{", "pathname", ":"])
                && seq
                    .get(index + 1)
                    .is_some_and(|next| !next.literal && matches!(next.value, "," | "}"));
            let member_component = before.get(tag + 2).is_some_and(|t| t.value == ".");
            (next_link && !member_component && (direct || expression || pathname))
                .then_some(Link::Page(value))
        }
        Framework::Django => {
            if ["reverse", "reverse_lazy", "redirect"]
                .iter()
                .any(|n| is_tail(before, &[n, "("]))
            {
                return Some(Link::Route(value));
            }
            if is_tail(before, &["get_template", "("]) || is_tail(before, &["template_name", "="]) {
                return Some(Link::Template(value));
            }
            if before.len() >= 4 && is_tail(before, &[","]) {
                let mut depth: i32 = 0;
                for (i, t) in before.iter().enumerate().rev() {
                    if t.literal {
                        continue;
                    }
                    match t.value {
                        ")" | "]" | "}" => depth += 1,
                        "(" if depth == 0 => {
                            return (i > 0 && before[i - 1].value == "render")
                                .then_some(Link::Template(value));
                        }
                        "(" | "[" | "{" => depth -= 1,
                        "," if depth == 0 && i != before.len() - 1 => break,
                        _ => {}
                    }
                }
            }
            None
        }
        Framework::Laravel => {
            if is_tail(before, &["view", "("]) || is_tail(before, &["View", ":", ":", "make", "("])
            {
                Some(Link::Template(value))
            } else if is_tail(before, &["route", "("]) {
                Some(Link::Route(value))
            } else {
                None
            }
        }
    }
}

fn byte_offset(text: &str, line: usize, column: usize) -> Option<usize> {
    let mut start = 0;
    for _ in 0..line {
        start += text[start..].find('\n')? + 1;
    }
    let row = text[start..].split('\n').next()?;
    let mut units = 0;
    for (i, ch) in row.char_indices() {
        if units == column {
            return Some(start + i);
        }
        units += ch.len_utf16();
    }
    (units == column).then_some(start + row.len())
}

fn valid_relative(value: &str) -> bool {
    !value.is_empty()
        && !value.contains(['\\', '\0', ':'])
        && Path::new(value)
            .components()
            .all(|v| matches!(v, Component::Normal(_)))
}

impl Project {
    pub(super) fn new(framework: Framework, root: PathBuf) -> Option<Self> {
        Some(Self {
            framework,
            root: root.canonicalize().ok()?,
            open: HashMap::new(),
        })
    }

    pub(super) fn update(&mut self, path: PathBuf, text: &str) {
        let Ok(path) = path.canonicalize() else {
            return;
        };
        if path.starts_with(&self.root)
            && text.len() <= MAX_FILE
            && (self.open.len() < MAX_OPEN || self.open.contains_key(&path))
        {
            self.open.insert(path, text.to_owned());
        }
    }

    pub(super) fn close(&mut self, path: &Path) {
        if let Ok(path) = path.canonicalize() {
            self.open.remove(&path);
        }
    }

    fn read(&self, path: &Path) -> Option<String> {
        let path = path.canonicalize().ok()?;
        if !path.starts_with(&self.root) {
            return None;
        }
        self.open.get(&path).cloned().or_else(|| {
            (path.metadata().ok()?.len() <= MAX_FILE as u64)
                .then(|| fs::read_to_string(path).ok())?
        })
    }

    fn files(&self, root: &Path) -> impl Iterator<Item = PathBuf> {
        WalkDir::new(root)
            .follow_root_links(false)
            .max_depth(32)
            .into_iter()
            .filter_entry(|e| {
                !e.file_type().is_symlink()
                    && !e.file_name().to_string_lossy().starts_with('.')
                    && !matches!(
                        e.file_name().to_str(),
                        Some(
                            "node_modules"
                                | "vendor"
                                | "venv"
                                | "target"
                                | "__pycache__"
                                | "dist"
                                | "build"
                        )
                    )
            })
            .take(SCAN_LIMIT)
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_file())
            .map(|e| e.into_path())
    }

    pub(super) fn references(
        &self,
        path: &Path,
        line: usize,
        column: usize,
        include_declaration: bool,
    ) -> Option<Vec<Value>> {
        if self.framework != Framework::Styles {
            return None;
        }
        let text = self.read(path)?;
        styles::locations(
            self,
            path,
            byte_offset(&text, line, column)?,
            true,
            include_declaration,
        )
    }

    pub(super) fn definitions(
        &self,
        path: &Path,
        line: usize,
        column: usize,
    ) -> Option<Vec<Value>> {
        let source = self.read(path)?;
        let offset = byte_offset(&source, line, column)?;
        if self.framework == Framework::Styles {
            return styles::locations(self, path, offset, false, false);
        }
        if self.framework == Framework::Symfony {
            return Some(self.locations(symfony::definitions(self, path, &source, offset)?));
        }
        if self.framework == Framework::Less {
            return Some(self.locations(less::definitions(self, path, &source, offset)?));
        }
        let name = path.file_name()?.to_str()?;
        let link = if matches!(self.framework, Framework::Nuxt | Framework::SvelteKit) {
            kit::reference(self.framework, path, &source, offset)
        } else if (self.framework == Framework::Django && name.ends_with(".html"))
            || (self.framework == Framework::Laravel && name.ends_with(".blade.php"))
        {
            template_reference(self.framework, &source, offset)
        } else {
            reference(self.framework, &source, offset)
        }?;
        let mut hits = BTreeSet::new();
        match link {
            Link::Component(component) => {
                hits.extend(kit::components(self, component));
            }
            Link::Composable(name) => {
                hits.extend(kit::composables(self, name));
            }
            Link::Page(url) if self.framework != Framework::Next => {
                hits.extend(kit::pages(self, url)?);
            }
            Link::Page(url) => {
                hits.extend(next::pages(self, url)?.into_iter().map(|file| (file, 0, 0)));
            }
            Link::Template(name) => {
                if !valid_relative(name) {
                    return None;
                }
                if self.framework == Framework::Laravel {
                    let path = name.replace('.', "/");
                    if path.split('/').any(str::is_empty) || !valid_relative(&path) {
                        return None;
                    }
                    let file = self
                        .root
                        .join("resources/views")
                        .join(format!("{path}.blade.php"));
                    if file.is_file() {
                        hits.insert((file, 0, 0));
                    }
                } else {
                    let suffix = Path::new("templates").join(name);
                    for file in self
                        .files(&self.root)
                        .filter(|file| file.ends_with(&suffix))
                    {
                        hits.insert((file, 0, 0));
                    }
                }
            }
            Link::Route(name) => {
                let root = if self.framework == Framework::Django {
                    self.root.clone()
                } else {
                    self.root.join("routes")
                };
                let extension = if self.framework == Framework::Django {
                    "py"
                } else {
                    "php"
                };
                for file in self
                    .files(&root)
                    .filter(|file| file.extension().and_then(|s| s.to_str()) == Some(extension))
                {
                    if self.framework == Framework::Django
                        && file.file_name().and_then(|s| s.to_str()) != Some("urls.py")
                    {
                        continue;
                    }
                    let Some(content) = self.read(&file) else {
                        continue;
                    };
                    let seq = tokens(&content, self.framework);
                    let (namespace, last) = name
                        .rsplit_once(':')
                        .map_or((None, name), |(scope, n)| (Some(scope), n));
                    if let Some(scope) = namespace
                        && !seq.windows(3).any(|w| {
                            is_tail(&w[..2], &["app_name", "="])
                                && w[2].literal
                                && w[2].value == scope
                        })
                    {
                        continue;
                    }
                    for (i, t) in seq
                        .iter()
                        .enumerate()
                        .filter(|(_, t)| t.literal && t.value == last)
                    {
                        let pattern = if self.framework == Framework::Django {
                            &["name", "="][..]
                        } else {
                            &["-", ">", "name", "("][..]
                        };
                        if is_tail(&seq[..i], pattern) {
                            let prefix = &content[..t.start];
                            hits.insert((
                                file.clone(),
                                prefix.bytes().filter(|b| *b == b'\n').count(),
                                prefix.rsplit('\n').next()?.encode_utf16().count(),
                            ));
                        }
                    }
                }
            }
        }
        Some(self.locations(hits))
    }

    fn locations(&self, hits: BTreeSet<(PathBuf, usize, usize)>) -> Vec<Value> {
        hits.into_iter()
            .filter_map(|(file, line, column)| {
                let canonical = file.canonicalize().ok()?;
                if !canonical.starts_with(&self.root) {
                    return None;
                }
                let uri = Url::from_file_path(canonical).ok()?;
                let position = json!({"line":line,"character":column});
                Some(json!({"uri":uri.as_str(),"range":{"start":position,"end":position}}))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
