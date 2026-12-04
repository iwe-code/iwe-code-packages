//! Read ordered Twig paths and exact YAML definition positions.

use super::{Project, valid_relative};
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor},
};
use serde_json::Value;
use serde_saphyr::Spanned;
use std::{
    collections::HashSet,
    fmt,
    marker::PhantomData,
    path::{Path, PathBuf},
};

type Entries<V> = Vec<(Spanned<String>, V)>;

fn entries<'de, D: Deserializer<'de>, V: Deserialize<'de>>(d: D) -> Result<Entries<V>, D::Error> {
    struct Fields<V>(PhantomData<V>);
    impl<'de, V: Deserialize<'de>> Visitor<'de> for Fields<V> {
        type Value = Entries<V>;
        fn expecting(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
            fmt.write_str("a YAML mapping")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut fields = Vec::new();
            while let Some(pair) = map.next_entry()? {
                fields.push(pair);
            }
            Ok(fields)
        }
    }
    d.deserialize_map(Fields(PhantomData))
}

#[derive(Default, Deserialize)]
struct Twig {
    default_path: Option<String>,
    #[serde(default, deserialize_with = "entries")]
    paths: Entries<Option<String>>,
}

#[derive(Default, Deserialize)]
struct Config {
    #[serde(default)]
    twig: Twig,
    #[serde(default, deserialize_with = "entries")]
    services: Entries<Value>,
    #[serde(default)]
    imports: Vec<Value>,
}

pub(super) fn template(project: &Project, name: &str) -> Option<PathBuf> {
    let (namespace, path) = match name.strip_prefix('@') {
        Some(name) => {
            let (namespace, path) = name.split_once('/')?;
            if namespace.is_empty() {
                return None;
            }
            (Some(namespace), path)
        }
        None => (None, name),
    };
    if !valid_relative(path) {
        return None;
    }
    let file = project.root.join("config/packages/twig.yaml");
    let cfg = if file.is_file() {
        serde_saphyr::from_str::<Config>(&project.read(&file)?)
            .ok()?
            .twig
    } else {
        Twig::default()
    };
    let default = cfg.default_path.as_deref().unwrap_or("templates");
    cfg.paths
        .iter()
        .filter(|(_, ns)| ns.as_deref().filter(|s| !s.is_empty()) == namespace)
        .map(|(key, _)| key.value.as_str())
        .chain(namespace.is_none().then_some(default))
        .filter_map(|directory| {
            let dir = directory
                .strip_prefix("%kernel.project_dir%/")
                .unwrap_or(directory);
            if dir.contains('%') || !valid_relative(dir) {
                return None;
            }
            let file = project.root.join(dir).join(path);
            file.is_file().then_some(file)
        })
        .next()
}

#[derive(Deserialize)]
struct Routes(#[serde(deserialize_with = "entries")] Entries<Value>);

pub(super) fn definition(
    project: &Project,
    id: &str,
    route: bool,
) -> Option<(PathBuf, usize, usize)> {
    let path = project.root.join(if route {
        "config/routes.yaml"
    } else {
        "config/services.yaml"
    });
    find(project, &path, id, route, &mut HashSet::new())
}

fn find(
    project: &Project,
    path: &Path,
    id: &str,
    route: bool,
    seen: &mut HashSet<(PathBuf, String)>,
) -> Option<(PathBuf, usize, usize)> {
    let path = path.canonicalize().ok()?;
    if seen.len() >= 128 || !seen.insert((path.clone(), id.to_owned())) {
        return None;
    }
    let source = project.read(&path)?;
    if route {
        let Routes(routes) = serde_saphyr::from_str(&source).ok()?;
        for (key, entry) in routes.into_iter().rev() {
            if key.value == id && entry.get("path").is_some() {
                return position(path, &source, &key);
            }
            if let Some(found) = imported(project, &path, id, true, &entry, seen) {
                return Some(found);
            }
        }
        None
    } else {
        let cfg: Config = serde_saphyr::from_str(&source).ok()?;
        if let Some((key, _)) = cfg
            .services
            .iter()
            .find(|(key, _)| key.value == id && !id.starts_with('_'))
        {
            return position(path, &source, key);
        }
        cfg.imports
            .iter()
            .rev()
            .find_map(|entry| imported(project, &path, id, false, entry, seen))
    }
}

fn imported(
    project: &Project,
    parent: &Path,
    id: &str,
    route: bool,
    import: &Value,
    seen: &mut HashSet<(PathBuf, String)>,
) -> Option<(PathBuf, usize, usize)> {
    let raw = import.get("resource")?;
    let resource = raw.as_str().or_else(|| raw.get("path")?.as_str())?;
    let id = id.strip_prefix(import.get("name_prefix").map_or(Some(""), Value::as_str)?)?;
    let file = parent.parent()?.join(resource).canonicalize().ok()?;
    if !file.starts_with(&project.root) {
        return None;
    }
    if route
        && import.get("type").and_then(Value::as_str) == Some("attribute")
        && import.get("exclude").is_none()
    {
        super::routes::attribute(project, &file, id)
    } else if file.extension().is_some_and(|e| e == "yaml" || e == "yml") {
        find(project, &file, id, route, seen)
    } else {
        None
    }
}

fn position(path: PathBuf, source: &str, key: &Spanned<String>) -> Option<(PathBuf, usize, usize)> {
    let line = usize::try_from(key.defined.line().checked_sub(1)?).ok()?;
    let col = usize::try_from(key.defined.column().checked_sub(1)?).ok()?;
    let row = source.lines().nth(line)?;
    let prefix: String = row.chars().take(col).collect();
    let quote_width = usize::from(row[prefix.len()..].starts_with(['\'', '"']));
    Some((path, line, prefix.encode_utf16().count() + quote_width))
}
