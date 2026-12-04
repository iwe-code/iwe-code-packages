//! Return a project-specific test command for the selected source position.
mod go;
mod php;
mod rust;
mod scripts;
#[cfg(test)]
mod tests;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
struct Position {
    line: u32,
    character: u32,
}
#[derive(Deserialize)]
struct Request {
    file: PathBuf,
    text: String,
    position: Position,
    response: Value,
    #[serde(default, rename = "buildNames")]
    build_names: Vec<String>,
}

fn same_file(uri: &Value, file: &Path) -> bool {
    uri.as_str()
        .and_then(|s| url::Url::parse(s).ok()?.to_file_path().ok())
        .as_deref()
        == Some(file)
}

fn node_at<'a>(
    tree: &'a tree_sitter::Tree,
    text: &str,
    position: Position,
) -> Option<tree_sitter::Node<'a>> {
    let row = position.line as usize;
    let line = text.split('\n').nth(row)?;
    let mut units = 0;
    let mut byte = 0;
    for c in line.chars() {
        if units == position.character as usize {
            break;
        }
        units += c.len_utf16();
        byte += c.len_utf8();
    }
    if units != position.character as usize {
        return None;
    }
    let point = tree_sitter::Point::new(row, byte);
    tree.root_node()
        .named_descendant_for_point_range(point, point)
}

fn go(req: &Request) -> Option<Value> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_go::LANGUAGE.into()).ok()?;
    let tree = parser.parse(&req.text, None)?;
    let cursor = node_at(&tree, &req.text, req.position)?;
    let mut node = cursor;
    while node.kind() != "function_declaration" {
        node = node.parent()?;
    }
    let name = node
        .child_by_field_name("name")?
        .utf8_text(req.text.as_bytes())
        .ok()?;
    let line = node.start_position().row as u64;
    let mut lenses = req.response.as_array()?.iter().filter_map(|item| {
        let cmd = &item["command"];
        let arg = &cmd["arguments"][0];
        (item.pointer("/range/start/line").and_then(Value::as_u64) == Some(line)
            && cmd["command"] == "gopls.run_tests"
            && same_file(&arg["URI"], &req.file))
        .then_some(arg)
    });
    let has = |arg: &Value, field: &str| {
        arg[field]
            .as_array()
            .is_some_and(|tests| tests.iter().any(|test| test.as_str() == Some(name)))
    };
    let benchmark = lenses.clone().any(|arg| has(arg, "Benchmarks"));
    let fuzz = go::fuzz_target(node, tree.root_node(), name, req.text.as_bytes());
    if !(benchmark || fuzz || lenses.any(|arg| has(arg, "Tests"))) {
        return None;
    }
    let (name, filter) = go::select(node, cursor, name, req.text.as_bytes())?;
    let args = |flags: &[&str]| {
        let mut arguments = vec!["test".to_owned(), "-json".into(), "-count=1".into()];
        arguments.extend(flags.iter().map(|flag| (*flag).to_owned()));
        if !req.build_names.is_empty() {
            arguments.push(format!("-tags={}", req.build_names.join(",")));
        }
        arguments.push(".".into());
        arguments
    };
    let directory = req.file.parent()?;
    let (arguments, format) = if benchmark {
        (args(&["-run", "^$", "-bench", &filter]), "go-benchmark")
    } else {
        (args(&["-run", &filter]), "go-json")
    };
    let mut choices = vec![
        json!({"mode":"package","name":directory.file_name()?.to_str()?,"format":"go-package","arguments":args(&[])}),
    ];
    if fuzz {
        choices.push(json!({"mode":"fuzz","name":name,"format":"go-json","arguments":args(&["-run","^$","-fuzz",&filter,"-fuzztime=10s"])}));
    } else if !benchmark {
        choices.push(json!({"mode":"race","name":name,"format":"go-json","arguments":args(&["-race","-run",&filter])}));
    }
    Some(
        json!({"name":name,"program":"go","format":format,"directory":directory,"arguments":arguments,"choices":choices}),
    )
}

pub(super) fn run() -> io::Result<()> {
    let mut bytes = Vec::new();
    let limit = 32 * 1024 * 1024;
    io::stdin().lock().take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let req: Request = serde_json::from_slice(&bytes)?;
    let root = std::env::current_dir()?;
    if !req.file.starts_with(&root) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let test = match std::env::args().nth(2).as_deref() {
        Some("go") => go(&req),
        Some("cargo") => rust::target(&req, &root),
        Some("javascript") => scripts::javascript(&req, &root),
        Some("phpunit") => scripts::phpunit(&req, &root),
        _ => return Err(io::ErrorKind::Unsupported.into()),
    };
    serde_json::to_writer(io::stdout().lock(), &test)?;
    Ok(())
}
