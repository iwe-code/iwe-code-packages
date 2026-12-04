//! Locate the declared name of a Symfony route in imported PHP controllers.

use super::{Project, php_types};
use std::path::{Path, PathBuf};
use tree_sitter::Node;

fn route_names<'a>(source: &str, declaration: Node<'a>) -> Option<Vec<Option<Node<'a>>>> {
    let Some(groups) = declaration.child_by_field_name("attributes") else {
        return Some(vec![]);
    };
    let mut names = Vec::new();
    for group in groups.named_children(&mut groups.walk()) {
        for attribute in group
            .named_children(&mut group.walk())
            .filter(|n| n.kind() == "attribute")
        {
            let spelling = &source[attribute.named_child(0)?.byte_range()];
            if !php_types::resolves(source, attribute, spelling, php_types::ROUTE) {
                continue;
            }
            let mut name = None;
            if let Some(args) = attribute.child_by_field_name("parameters") {
                for (index, arg) in args
                    .named_children(&mut args.walk())
                    .filter(|a| a.kind() == "argument")
                    .enumerate()
                {
                    let key = arg
                        .child_by_field_name("name")
                        .map(|n| &source[n.byte_range()]);
                    if key != Some("name") && !(index == 1 && key.is_none()) {
                        continue;
                    }
                    let literal = arg.named_child(usize::from(key.is_some()))?;
                    let content = literal.named_child(0)?;
                    if !matches!(literal.kind(), "string" | "encapsed_string")
                        || literal.named_child_count() != 1
                        || content.kind() != "string_content"
                    {
                        return None;
                    }
                    name = Some(content);
                }
            }
            names.push(name);
        }
    }
    Some(names)
}

pub(super) fn attribute(
    project: &Project,
    path: &Path,
    name: &str,
) -> Option<(PathBuf, usize, usize)> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_php::LANGUAGE_PHP.into())
        .ok()?;
    for file in project
        .files(path)
        .filter(|f| f.extension().is_some_and(|e| e == "php"))
    {
        let Some(source) = project.read(&file) else {
            continue;
        };
        let tree = parser.parse(&source, None)?;
        let mut cursor = tree.walk();
        // Controllers can live inside bracketed or unbracketed namespaces.
        loop {
            let node = cursor.node();
            if node.kind() == "class_declaration" {
                if let Some((line, column)) = in_class(&source, node, name) {
                    return Some((file, line, column));
                }
            } else if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    break;
                }
            }
            if cursor.node().parent().is_none() {
                break;
            }
        }
    }
    None
}

fn in_class(source: &str, class: Node<'_>, target: &str) -> Option<(usize, usize)> {
    let prefixes = route_names(source, class)?;
    let prefix = match prefixes.as_slice() {
        [] | [None] => "",
        [Some(name)] => &source[name.byte_range()],
        _ => return None,
    };
    let name = target.strip_prefix(prefix)?;
    let body = class.child_by_field_name("body")?;
    for method in body
        .named_children(&mut body.walk())
        .filter(|m| m.kind() == "method_declaration")
    {
        for literal in route_names(source, method)
            .unwrap_or_default()
            .into_iter()
            .flatten()
        {
            if &source[literal.byte_range()] == name {
                let before = &source[..literal.start_byte()];
                return Some((
                    literal.start_position().row,
                    before.rsplit('\n').next()?.encode_utf16().count(),
                ));
            }
        }
    }
    None
}
