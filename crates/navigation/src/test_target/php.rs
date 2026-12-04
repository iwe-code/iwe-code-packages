//! Identify a PHPUnit method, Pest case or statically named data set at the cursor.
use crate::php_names::{ancestor, resolves};
use std::path::Path;
use tree_sitter::Node;

pub(super) struct Target {
    pub runner: &'static str,
    pub name: String,
    pub data: bool,
}

fn literal<'s>(n: Node<'_>, source: &'s str) -> Option<&'s str> {
    if !matches!(n.kind(), "string" | "encapsed_string")
        || n.named_children(&mut n.walk())
            .any(|c| c.kind() != "string_content")
    {
        return None;
    }
    let raw = source.get(n.byte_range())?;
    let quote = raw.chars().next()?;
    raw.strip_prefix(quote)?
        .strip_suffix(quote)
        .filter(|name| !name.is_empty())
}

fn argument(node: Node<'_>, index: usize) -> Option<Node<'_>> {
    node.child_by_field_name("arguments")
        .or_else(|| node.child_by_field_name("parameters"))?
        .named_child(index)?
        .named_child(0)
}

fn attribute(n: Node<'_>, source: &str, class: &str) -> bool {
    let Some(name) = n.named_child(0) else {
        return false;
    };
    resolves(source, n, &source[name.byte_range()], class)
}

fn phpunit(method: Node<'_>, cursor: Node<'_>, source: &str) -> Option<Target> {
    let mut name = source
        .get(method.child_by_field_name("name")?.byte_range())?
        .to_owned();
    if !name.starts_with("test") {
        let attributes = method.child_by_field_name("attributes")?;
        let is_test = attributes
            .named_children(&mut attributes.walk())
            .any(|group| {
                group.named_children(&mut group.walk()).any(|n| {
                    n.kind() == "attribute"
                        && attribute(n, source, "PHPUnit\\Framework\\Attributes\\Test")
                })
            });
        if !is_test {
            return None;
        }
    }
    let data = ancestor(cursor, "attribute")
        .filter(|a| attribute(*a, source, "PHPUnit\\Framework\\Attributes\\TestWith"));
    if let Some(data) = data {
        let label = literal(argument(data, 1)?, source)?;
        name.push_str(&format!(" with data set \"{label}\""));
    }
    Some(Target {
        runner: "phpunit",
        name,
        data: data.is_some(),
    })
}

fn callee<'s>(node: Node<'_>, source: &'s str) -> Option<&'s str> {
    if node.kind() != "function_call_expression" {
        return None;
    }
    let function = node.child_by_field_name("function")?;
    source
        .get(function.byte_range())
        .map(|s| s.trim_start_matches('\\'))
}

fn pest_registration<'tree>(node: Node<'tree>, source: &str) -> Option<Node<'tree>> {
    let mut base = node;
    while base.kind() == "member_call_expression" {
        base = base.child_by_field_name("object")?;
    }
    matches!(callee(base, source), Some("test" | "it")).then_some(base)
}

fn pest(cursor: Node<'_>, source: &str) -> Option<Target> {
    let (owner, call) = std::iter::successors(Some(cursor), |n| n.parent())
        .find_map(|node| pest_registration(node, source).map(|base| (node, base)))?;
    let label = literal(argument(call, 0)?, source)?;
    let mut name = if callee(call, source) == Some("it") {
        format!("it {label}")
    } else {
        label.to_owned()
    };
    let mut scopes = Vec::new();
    for parent in std::iter::successors(call.parent(), |n| n.parent()) {
        if callee(parent, source) == Some("describe") {
            scopes.push(literal(argument(parent, 0)?, source)?);
        }
    }
    for scope in scopes {
        name = format!("`{scope}` → {name}");
    }
    let mut data = false;
    if owner.kind() == "member_call_expression"
        && owner
            .child_by_field_name("name")
            .is_some_and(|n| &source[n.byte_range()] == "with")
        && let Some(array) = argument(owner, 0)
        && array.byte_range().contains(&cursor.start_byte())
    {
        if array.kind() != "array_creation_expression" {
            return None;
        }
        // A chained or external data set can combine this key with other cases at runtime.
        let mut chain = call;
        let mut sets = 0;
        while let Some(parent) = chain.parent().filter(|p| {
            p.kind() == "member_call_expression" && p.child_by_field_name("object") == Some(chain)
        }) {
            sets += usize::from(
                parent
                    .child_by_field_name("name")
                    .is_some_and(|name| &source[name.byte_range()] == "with"),
            );
            chain = parent;
        }
        if sets != 1 {
            return None;
        }
        let row = array.named_children(&mut array.walk()).find(|n| {
            n.kind() == "array_element_initializer" && n.byte_range().contains(&cursor.start_byte())
        })?;
        if row.named_child_count() != 2 {
            return None;
        }
        let key = literal(row.named_child(0)?, source)?;
        name.push_str(&format!(" with data set \"dataset \"{key}\"\""));
        data = true;
    }
    Some(Target {
        runner: "pest",
        name,
        data,
    })
}

pub(super) fn target(cursor: Node<'_>, source: &str, bin: &Path) -> Option<Target> {
    if let Some(method) = ancestor(cursor, "method_declaration") {
        return phpunit(method, cursor, source);
    }
    if !bin.join("pest").is_file() {
        return None;
    }
    pest(cursor, source)
}
