//! Select static test declarations in JavaScript, TypeScript, and PHP projects.
use super::{Request, node_at};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use tree_sitter::{Node, Parser};

fn text<'a>(node: Node<'_>, source: &'a str) -> Option<&'a str> {
    node.utf8_text(source.as_bytes()).ok()
}
fn literal<'a>(node: Node<'_>, source: &'a str) -> Option<&'a str> {
    let s = text(node, source)?;
    let quote = s.chars().next()?;
    if !matches!(quote, '\'' | '"' | '`') {
        return None;
    }
    s.strip_prefix(quote)?
        .strip_suffix(quote)
        .filter(|s| !s.contains("\\") && !s.contains("${"))
}
fn project<'a>(file: &'a Path, root: &Path, manifest: &str) -> Option<&'a Path> {
    file.parent()?
        .ancestors()
        .take_while(|p| p.starts_with(root))
        .find(|p| p.join(manifest).is_file())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Js {
    Node,
    Vitest,
    Jest,
}

fn test_import(source: &str, tree: &tree_sitter::Tree) -> HashMap<String, (Js, String)> {
    let mut bindings = HashMap::new();
    let root = tree.root_node();
    let mut c = root.walk();
    for import in root
        .named_children(&mut c)
        .filter(|n| n.kind() == "import_statement")
    {
        let Some(module) = import
            .child_by_field_name("source")
            .and_then(|v| literal(v, source))
        else {
            continue;
        };
        let runner = match module {
            "node:test" => Js::Node,
            "vitest" => Js::Vitest,
            "@jest/globals" => Js::Jest,
            _ => continue,
        };
        let mut stack = vec![import];
        while let Some(n) = stack.pop() {
            let mut child = n.walk();
            if n.kind() == "import_specifier" {
                if let Some(name) = n.child_by_field_name("name").and_then(|n| text(n, source)) {
                    let alias = n
                        .child_by_field_name("alias")
                        .and_then(|n| text(n, source))
                        .unwrap_or(name);
                    bindings.insert(alias.to_owned(), (runner, name.to_owned()));
                }
            } else if n.kind() == "import_clause"
                || n.kind() == "import_statement"
                || n.kind() == "named_imports"
            {
                for item in n.named_children(&mut child) {
                    if n.kind() == "import_clause"
                        && item.kind() == "identifier"
                        && runner == Js::Node
                    {
                        if let Some(alias) = text(item, source) {
                            bindings.insert(alias.to_owned(), (runner, "test".into()));
                        }
                    } else {
                        stack.push(item);
                    }
                }
            }
        }
    }
    bindings
}

fn js_bin(directory: &Path, root: &Path, package: &str) -> Option<PathBuf> {
    for parent in directory.ancestors().take_while(|p| p.starts_with(root)) {
        let dep = parent.join("node_modules").join(package);
        if dep.is_dir() {
            let value: Value =
                serde_json::from_reader(std::fs::File::open(dep.join("package.json")).ok()?)
                    .ok()?;
            let relative = value["bin"]
                .as_str()
                .or_else(|| value["bin"][package].as_str())?;
            let bin = dep.join(relative);
            return bin.is_file().then_some(bin);
        }
    }
    None
}

pub(super) fn javascript(req: &Request, root: &Path) -> Option<Value> {
    let dir = project(&req.file, root, "package.json")?;
    let jsx = matches!(req.file.extension()?.to_str()?, "jsx" | "tsx");
    let mut parser = Parser::new();
    parser
        .set_language(
            &if jsx {
                tree_sitter_typescript::LANGUAGE_TSX
            } else {
                tree_sitter_typescript::LANGUAGE_TYPESCRIPT
            }
            .into(),
        )
        .ok()?;
    let tree = parser.parse(&req.text, None)?;
    let bindings = test_import(&req.text, &tree);
    let manifest: Value =
        serde_json::from_reader(std::fs::File::open(dir.join("package.json")).ok()?).ok()?;
    let has = |p: &str| {
        ["dependencies", "devDependencies"]
            .iter()
            .any(|s| manifest[*s].get(p).is_some())
    };
    let fallback = match (has("vitest"), has("jest")) {
        (true, false) => Some(Js::Vitest),
        (false, true) => Some(Js::Jest),
        _ => None,
    };
    let mut node = node_at(&tree, &req.text, req.position)?;
    let mut selected = None;
    let mut suites = Vec::new();
    loop {
        if node.kind() == "call_expression"
            && let Some(call) = node.child_by_field_name("function")
            && call.kind() == "identifier"
            && let Some(local) = text(call, &req.text)
            && let Some((framework, api)) = bindings
                .get(local)
                .map(|(fw, api)| (*fw, api.as_str()))
                .or_else(|| fallback.map(|fw| (fw, local)))
            && let Some(title) = node
                .child_by_field_name("arguments")
                .and_then(|a| a.named_child(0))
                .and_then(|v| literal(v, &req.text))
        {
            if selected.is_none() && matches!(api, "test" | "it") {
                selected = Some((framework, title, node.start_position().row + 1));
            } else if matches!(api, "describe" | "suite")
                && selected.is_some_and(|(fw, _, _)| fw == framework)
            {
                suites.push(title);
            }
        }
        let Some(parent) = node.parent() else { break };
        node = parent;
    }
    let (framework, name, line) = selected?;
    suites.reverse();
    suites.push(name);
    let full = suites.join(" ");
    let relative = req.file.strip_prefix(dir).ok()?.to_str()?;
    let pattern = format!("^{}$", regex::escape(&full));
    let (format, arguments) = match framework {
        Js::Node => (
            "tap",
            json!([
                "--test",
                "--test-reporter=tap",
                format!("--test-name-pattern={pattern}"),
                relative
            ]),
        ),
        Js::Vitest => (
            "tap",
            json!([
                js_bin(dir, root, "vitest")?,
                "run",
                format!("{relative}:{line}"),
                "--reporter=tap"
            ]),
        ),
        Js::Jest => (
            "jest-json",
            json!([
                js_bin(dir, root, "jest")?,
                "--runInBand",
                "--runTestsByPath",
                relative,
                "--testNamePattern",
                pattern,
                "--json"
            ]),
        ),
    };
    Some(
        json!({"program":"node","name":name,"format":format,"directory":dir,"arguments":arguments}),
    )
}

pub(super) fn phpunit(req: &Request, root: &Path) -> Option<Value> {
    let dir = project(&req.file, root, "composer.json")?;
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_php::LANGUAGE_PHP.into())
        .ok()?;
    let tree = parser.parse(&req.text, None)?;
    let cursor = node_at(&tree, &req.text, req.position)?;
    let manifest: Value =
        serde_json::from_reader(std::fs::File::open(dir.join("composer.json")).ok()?).ok()?;
    let vendor = dir.join(
        manifest
            .pointer("/config/vendor-dir")
            .and_then(Value::as_str)
            .unwrap_or("vendor"),
    );
    let bin = manifest
        .pointer("/config/bin-dir")
        .and_then(Value::as_str)
        .map_or_else(|| vendor.join("bin"), |p| dir.join(p));
    let target = super::php::target(cursor, &req.text, &bin)?;
    let bin = bin.join(target.runner);
    if !bin.is_file() {
        return None;
    }
    let name = target.name;
    let escaped = regex::escape(&name).replace('/', "\\/");
    let suffix = if target.data {
        ""
    } else {
        "(?: with data set .*)?"
    };
    Some(
        json!({"program":"php","name":name,"format":"junit","directory":dir,"arguments":[bin,"--colors=never","--no-progress","--filter",format!("/::{escaped}{suffix}$/u"),req.file]}),
    )
}
