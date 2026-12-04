//! Translate Bun's text lock into consumer-specific package locations.
use super::{Record, json_file, name_ok, relative, workspaces};
use serde_json::{Value, json, value::RawValue};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

/// Preserve line breaks and UTF-16 columns for lockfile navigation.
fn jsonc(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    let mut comma = None;
    while let Some(c) = chars.next() {
        if c == '/' && matches!(chars.peek(), Some('/' | '*')) {
            let block = chars.next() == Some('*');
            output.push_str("  ");
            while let Some(comment) = chars.next() {
                if matches!(comment, '\r' | '\n') {
                    output.push(comment);
                    if !block {
                        break;
                    }
                } else {
                    output.push(' ');
                    if comment.len_utf16() == 2 {
                        output.push(' ');
                    }
                    if block && comment == '*' && chars.peek() == Some(&'/') {
                        chars.next();
                        output.push(' ');
                        break;
                    }
                }
            }
        } else if c.is_ascii_whitespace() {
            output.push(c);
        } else {
            if matches!(c, ']' | '}')
                && let Some(i) = comma
            {
                output.replace_range(i..i + 1, " ");
            }
            comma = (c == ',').then_some(output.len());
            output.push(c);
            if c == '"' {
                while let Some(ch) = chars.next() {
                    output.push(ch);
                    if ch == '"' {
                        break;
                    }
                    if ch == '\\'
                        && let Some(escaped) = chars.next()
                    {
                        output.push(escaped);
                    }
                }
            }
        }
    }
    output
}

fn installation(root: &Path, members: &BTreeMap<String, PathBuf>, key: &str) -> Option<PathBuf> {
    let mut path = root.to_owned();
    let mut parts = key.split('/').peekable();
    let mut first = true;
    while let Some(part) = parts.next() {
        let name = if part.starts_with('@') {
            format!("{part}/{}", parts.next()?)
        } else {
            part.to_owned()
        };
        if !name_ok(&name) {
            return None;
        }
        if first
            && parts.peek().is_some()
            && let Some(member) = members.get(&name)
        {
            path = member.clone();
        } else {
            path = path.join("node_modules").join(name);
        }
        first = false;
    }
    Some(path)
}

pub(super) fn records(root: &Path) -> io::Result<Option<BTreeMap<PathBuf, Record>>> {
    let file = root.join("bun.lock");
    if !file.is_file() {
        return Ok(None);
    }
    let text = jsonc(&json_file::text(&file)?);
    let lock = json_file::Lock::new(file, &text)?;
    let Some(packages) = lock.fields.get("packages") else {
        return Ok(None);
    };
    let members = workspaces(root, &json_file::read(&root.join("package.json"))?)?
        .into_iter()
        .filter_map(|p| {
            Some((
                json_file::read(&p.join("package.json")).ok()?["name"]
                    .as_str()?
                    .to_owned(),
                p,
            ))
        })
        .collect::<BTreeMap<_, _>>();
    let packages: BTreeMap<String, &RawValue> = serde_json::from_str(packages.get())?;
    let mut result = BTreeMap::new();
    for (key, raw) in packages {
        let Some(path) = installation(root, &members, &key) else {
            continue;
        };
        let tuple: Vec<&RawValue> = serde_json::from_str(raw.get())?;
        let Some(first) = tuple.first() else {
            continue;
        };
        let resolution: String = serde_json::from_str(first.get())?;
        let offset = usize::from(resolution.starts_with('@'));
        let Some(at) = resolution
            .get(offset..)
            .and_then(|s| s.find('@'))
            .map(|n| offset + n)
        else {
            continue;
        };
        let (name, reference) = resolution.split_at(at);
        let reference = &reference[1..];
        if !name_ok(name) {
            continue;
        }
        let mut data: Value = tuple
            .iter()
            .skip(1)
            .find(|s| s.get().starts_with('{'))
            .map(|s| serde_json::from_str(s.get()))
            .transpose()?
            .unwrap_or_else(|| json!({}));
        data["name"] = name.into();
        data["resolved"] = reference.into();
        if let Some(member) = reference
            .strip_prefix("workspace:")
            .filter(|p| relative(Path::new(p)))
        {
            data["link"] = true.into();
            data["resolved"] = member.into();
        } else if reference.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            data["version"] = reference.into();
        }
        result.insert(
            path,
            Record {
                data,
                location: lock.target(first),
            },
        );
    }
    Ok(Some(result))
}
