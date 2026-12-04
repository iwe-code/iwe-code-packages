//! Resolve local PHP class names through their namespace and imports.
use tree_sitter::Node;

pub(crate) fn ancestor<'a>(node: Node<'a>, kind: &str) -> Option<Node<'a>> {
    std::iter::successors(Some(node), |n| n.parent()).find(|n| n.kind() == kind)
}

pub(crate) fn resolves(source: &str, node: Node<'_>, spelling: &str, expected: &str) -> bool {
    if let Some(absolute) = spelling.strip_prefix('\\') {
        return absolute.eq_ignore_ascii_case(expected);
    }
    let text = |n: Node<'_>| &source[n.byte_range()];
    let mut scope = node;
    while let Some(parent) = scope.parent() {
        if parent.kind() == "namespace_definition" {
            break;
        }
        scope = parent;
    }
    let mut namespace = scope
        .parent()
        .and_then(|n| n.child_by_field_name("name"))
        .map(text)
        .unwrap_or("");
    let (alias, suffix) = spelling.split_once('\\').unwrap_or((spelling, ""));
    let mut imported = None;
    for child in scope
        .named_children(&mut scope.walk())
        .take_while(|n| n.start_byte() < node.start_byte())
    {
        if child.kind() == "namespace_definition" {
            namespace = child.child_by_field_name("name").map(text).unwrap_or("");
            imported = None;
        }
        if child.kind() != "namespace_use_declaration"
            || child.child_by_field_name("type").is_some()
        {
            continue;
        }
        let group = child.child_by_field_name("body");
        let prefix = group.and_then(|_| child.named_child(0)).map(text);
        let body = group.unwrap_or(child);
        for clause in body
            .named_children(&mut body.walk())
            .filter(|n| n.kind() == "namespace_use_clause")
        {
            if clause.child_by_field_name("type").is_some() {
                continue;
            }
            let Some(target) = clause.named_child(0).map(text) else {
                continue;
            };
            let local = clause
                .child_by_field_name("alias")
                .map(text)
                .unwrap_or_else(|| target.rsplit('\\').next().unwrap_or(target));
            if local.eq_ignore_ascii_case(alias) {
                let mut name = prefix.map(|p| format!("{p}\\")).unwrap_or_default();
                name.push_str(target.trim_start_matches('\\'));
                if !suffix.is_empty() {
                    name.push('\\');
                    name.push_str(suffix);
                }
                imported = Some(name.eq_ignore_ascii_case(expected));
            }
        }
    }
    imported.unwrap_or_else(|| {
        if namespace.is_empty() {
            spelling.eq_ignore_ascii_case(expected)
        } else {
            format!("{namespace}\\{spelling}").eq_ignore_ascii_case(expected)
        }
    })
}
