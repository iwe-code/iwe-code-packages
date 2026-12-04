//! Select a statically named Go subtest under a gopls test lens.
use tree_sitter::Node;

fn parameter<'a>(function: Node<'_>, source: &'a [u8]) -> Option<&'a str> {
    let parameters = function.child_by_field_name("parameters")?;
    let first = parameters.named_child(0)?;
    first.child_by_field_name("name")?.utf8_text(source).ok()
}

fn registration<'tree>(
    node: Node<'tree>,
    receiver: &str,
    source: &[u8],
) -> Option<(Node<'tree>, Node<'tree>)> {
    if node.kind() != "call_expression" {
        return None;
    }
    let function = node.child_by_field_name("function")?;
    if function.kind() != "selector_expression"
        || function
            .child_by_field_name("field")?
            .utf8_text(source)
            .ok()?
            != "Run"
        || function
            .child_by_field_name("operand")?
            .utf8_text(source)
            .ok()?
            != receiver
    {
        return None;
    }
    let args = node.child_by_field_name("arguments")?;
    Some((args.named_child(0)?, args.named_child(1)?))
}

fn literal_name(node: Node<'_>, source: &[u8]) -> Option<String> {
    let raw = node.utf8_text(source).ok()?;
    let value = match node.kind() {
        "interpreted_string_literal" => serde_json::from_str::<String>(raw).ok()?,
        "raw_string_literal" => raw.strip_prefix('`')?.strip_suffix('`')?.replace('\r', ""),
        _ => return None,
    };
    if value.is_empty() || value.chars().any(|c| c.is_control() && !c.is_whitespace()) {
        return None;
    }
    Some(
        value
            .chars()
            .map(|c| if c.is_whitespace() { '_' } else { c })
            .collect(),
    )
}

/// Go assigns numeric suffixes after repeated names. A static target cannot distinguish them.
fn unique(parent: Node<'_>, receiver: &str, name: &str, source: &[u8]) -> bool {
    let mut pending = vec![parent];
    let mut count = 0;
    while let Some(node) = pending.pop() {
        if let Some((literal, _)) = registration(node, receiver, source) {
            if literal_name(literal, source).as_deref() == Some(name) {
                count += 1;
                if count > 1 {
                    return false;
                }
            }
            continue;
        }
        if node.kind() == "func_literal" && node != parent {
            continue;
        }
        pending.extend(node.named_children(&mut node.walk()));
    }
    count == 1
}

/// gopls does not publish a test lens for fuzz targets. Match the Go testing signature and import.
pub(super) fn fuzz_target(function: Node<'_>, root: Node<'_>, name: &str, source: &[u8]) -> bool {
    let Some(suffix) = name.strip_prefix("Fuzz") else {
        return false;
    };
    if suffix.starts_with(char::is_lowercase)
        || function.child_by_field_name("result").is_some()
        || function.child_by_field_name("type_parameters").is_some()
    {
        return false;
    }
    let qualifier = || -> Option<&str> {
        let params = function.child_by_field_name("parameters")?;
        if params.named_child_count() != 1 {
            return None;
        }
        let first = params.named_child(0)?;
        if first
            .children_by_field_name("name", &mut first.walk())
            .count()
            > 1
        {
            return None;
        }
        let pointer = first.child_by_field_name("type")?;
        if pointer.kind() != "pointer_type" {
            return None;
        }
        let ty = pointer.named_child(0)?;
        if ty.kind() == "type_identifier" && ty.utf8_text(source).ok()? == "F" {
            return Some(".");
        }
        if ty.child_by_field_name("name")?.utf8_text(source).ok()? != "F" {
            return None;
        }
        ty.child_by_field_name("package")?.utf8_text(source).ok()
    };
    let Some(qualifier) = qualifier() else {
        return false;
    };
    let mut imports: Vec<_> = root
        .named_children(&mut root.walk())
        .filter(|n| n.kind() == "import_declaration")
        .collect();
    while let Some(node) = imports.pop() {
        if node.kind() == "import_spec" {
            let path = node
                .child_by_field_name("path")
                .and_then(|n| n.utf8_text(source).ok());
            let alias = node
                .child_by_field_name("name")
                .and_then(|n| n.utf8_text(source).ok())
                .unwrap_or("testing");
            if matches!(path, Some("\"testing\"" | "`testing`")) && qualifier == alias {
                return true;
            }
        } else {
            imports.extend(node.named_children(&mut node.walk()));
        }
    }
    false
}

pub(super) fn select(
    test: Node<'_>,
    mut cursor: Node<'_>,
    name: &str,
    source: &[u8],
) -> Option<(String, String)> {
    let mut path = Vec::new();
    while cursor != test {
        path.push(cursor);
        cursor = cursor.parent()?;
    }
    let mut components = vec![name.to_owned()];
    let mut receiver = parameter(test, source);
    let mut parent = test;
    let mut repeated = false;
    for node in path.into_iter().rev() {
        if node.kind() == "for_statement" {
            repeated = true;
        }
        let Some((literal, callback)) = receiver.and_then(|p| registration(node, p, source)) else {
            continue;
        };
        let subtest = literal_name(literal, source)?;
        if repeated || !unique(parent, receiver?, &subtest, source) {
            return None;
        }
        components.extend(subtest.split('/').map(str::to_owned));
        parent = callback;
        receiver = parameter(callback, source);
    }
    let filter = components
        .iter()
        .map(|part| format!("^{}$", regex::escape(part)))
        .collect::<Vec<_>>()
        .join("/");
    Some((components.join("/"), filter))
}
