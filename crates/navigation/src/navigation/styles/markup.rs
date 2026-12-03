//! Extract class attributes and style blocks without matching comments or arbitrary script strings.

use super::{Document, Kind, stylesheet};
use tree_sitter::{Node, Parser};

fn visit(node: Node<'_>, f: &mut impl FnMut(Node<'_>)) {
    let mut cursor = node.walk();
    loop {
        f(cursor.node());
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return;
            }
        }
    }
}
fn words(doc: &mut Document, text: &str, start: usize) {
    let mut consumed = 0;
    for name in text.split_ascii_whitespace() {
        let offset = consumed + text[consumed..].find(name).unwrap_or(0);
        consumed = offset + name.len();
        if name.contains(['{', '}', '&', '\\']) {
            continue;
        }
        doc.name(name, start + offset..start + consumed, Kind::Class, false);
    }
}
fn static_string<'a>(node: Node<'_>, text: &'a str) -> Option<(&'a str, usize)> {
    let value = node.utf8_text(text.as_bytes()).ok()?;
    let quote = value.as_bytes().first().copied()?;
    if !matches!(quote, b'\'' | b'"' | b'`')
        || value.as_bytes().last() != Some(&quote)
        || value.len() < 2
        || value.contains('\\')
        || (quote == b'`' && value.contains("${"))
    {
        return None;
    }
    Some((&value[1..value.len() - 1], node.start_byte() + 1))
}
fn expression(doc: &mut Document, node: Node<'_>, text: &str, base: usize, depth: usize) {
    if depth > 96 {
        return;
    }
    let mut cursor = node.walk();
    match node.kind() {
        "string" | "template_string" => {
            if let Some((value, start)) = static_string(node, text) {
                words(doc, value, base + start);
            }
        }
        "jsx_expression" | "parenthesized_expression" | "array" | "object" => {
            for child in node.named_children(&mut cursor) {
                expression(doc, child, text, base, depth + 1);
            }
        }
        "pair" => {
            if let Some(key) = node.child_by_field_name("key") {
                match key.kind() {
                    "string" => expression(doc, key, text, base, depth + 1),
                    "property_identifier" | "identifier" => {
                        words(doc, &text[key.byte_range()], base + key.start_byte())
                    }
                    _ => {}
                }
            }
        }
        "ternary_expression" => {
            for field in ["consequence", "alternative"] {
                if let Some(child) = node.child_by_field_name(field) {
                    expression(doc, child, text, base, depth + 1);
                }
            }
        }
        "binary_expression" => {
            if let Some(operator) = node.child_by_field_name("operator")
                && matches!(&text[operator.byte_range()], "&&" | "||" | "??")
            {
                if &text[operator.byte_range()] != "&&"
                    && let Some(left) = node.child_by_field_name("left")
                {
                    expression(doc, left, text, base, depth + 1);
                }
                if let Some(right) = node.child_by_field_name("right") {
                    expression(doc, right, text, base, depth + 1);
                }
            }
        }
        _ => {}
    }
}
fn vue_expression(doc: &mut Document, source: &str, start: usize) {
    let mut parser = Parser::new();
    if parser
        .set_language(&tree_sitter_typescript::LANGUAGE_TSX.into())
        .is_err()
    {
        return;
    }
    let wrapped = format!("({source})");
    let Some(tree) = parser.parse(&wrapped, None) else {
        return;
    };
    let Some(statement) = tree.root_node().named_child(0) else {
        return;
    };
    if let Some(node) = statement.named_child(0)
        && !node.has_error()
    {
        expression(doc, node, &wrapped, start.saturating_sub(1), 0);
    }
}
fn html(doc: &mut Document, source: &str, ext: &str, root: Node<'_>) {
    visit(root, &mut |node| {
        if node.kind() == "raw_text" && node.parent().is_some_and(|p| p.kind() == "style_element") {
            let lang = node
                .parent()
                .and_then(|p| p.named_child(0))
                .map(|start| attrs(start, source))
                .unwrap_or_default();
            if lang.iter().any(|(name, value, _)| {
                *name == "lang"
                    && !matches!(value.as_ref().map(|v| v.0), None | Some("css" | "postcss"))
            }) {
                return;
            }
            stylesheet::collect(doc, &source[node.byte_range()], node.start_byte());
        }
        if !matches!(node.kind(), "start_tag" | "self_closing_tag") {
            return;
        }
        let attributes = attrs(node, source);
        if node
            .named_child(0)
            .is_some_and(|t| source[t.byte_range()].eq_ignore_ascii_case("link"))
            && attributes.iter().any(|(a, v, _)| {
                *a == "rel"
                    && v.is_some_and(|(v, _)| {
                        v.split_ascii_whitespace()
                            .any(|s| s.eq_ignore_ascii_case("stylesheet"))
                    })
            })
            && let Some((_, Some((href, _)), _)) =
                attributes.iter().find(|(name, _, _)| *name == "href")
        {
            doc.imports.push((*href).to_owned());
        }
        for (name, value, start) in attributes {
            match (name, value) {
                ("class", Some((value, at))) if !value.contains(['{', '}']) => {
                    words(doc, value, at)
                }
                (":class" | "v-bind:class", Some((value, at))) if ext == "vue" => {
                    vue_expression(doc, value, at)
                }
                _ if ext == "svelte" && name.starts_with("class:") => {
                    words(doc, &name[6..], start + 6)
                }
                _ => {}
            }
        }
    });
}
type Attribute<'a> = (&'a str, Option<(&'a str, usize)>, usize);
fn attrs<'a>(node: Node<'_>, text: &'a str) -> Vec<Attribute<'a>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|n| n.kind() == "attribute")
        .filter_map(|attr| {
            let name = attr.named_child(0)?;
            let value = attr.named_child(1).and_then(|n| {
                let n = if n.kind() == "quoted_attribute_value" {
                    n.named_child(0)?
                } else {
                    n
                };
                Some((&text[n.byte_range()], n.start_byte()))
            });
            Some((&text[name.byte_range()], value, name.start_byte()))
        })
        .collect()
}
pub(super) fn collect(doc: &mut Document, source: &str, ext: &str) {
    let jsx = matches!(ext, "tsx" | "jsx");
    let mut parser = Parser::new();
    let language = if jsx {
        tree_sitter_typescript::LANGUAGE_TSX.into()
    } else {
        tree_sitter_html::LANGUAGE.into()
    };
    if parser.set_language(&language).is_err() {
        return;
    }
    let Some(tree) = parser.parse(source, None) else {
        return;
    };
    if !jsx {
        html(doc, source, ext, tree.root_node());
        return;
    }
    visit(tree.root_node(), &mut |node| match node.kind() {
        "jsx_attribute" => {
            if node
                .named_child(0)
                .is_some_and(|n| matches!(&source[n.byte_range()], "className" | "class"))
                && let Some(value) = node.named_child(1)
            {
                expression(doc, value, source, 0, 0);
            }
        }
        "import_statement" => {
            if let Some(path) = node
                .child_by_field_name("source")
                .and_then(|n| static_string(n, source))
                .map(|v| v.0)
                && matches!(path.rsplit('.').next(), Some("css" | "pcss" | "postcss"))
            {
                doc.imports.push(path.to_owned());
            }
        }
        _ => {}
    });
}
