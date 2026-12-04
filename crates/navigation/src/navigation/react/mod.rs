//! Extract intrinsic JSX while evaluating captured expressions in their original scope.
use super::{Project, byte_offset};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};
use tree_sitter::{Node, Parser};
use url::Url;

impl Project {
    fn extract_react(&self, uri: &str, range: &Value) -> Option<Value> {
        let path = Url::parse(uri).ok()?.to_file_path().ok()?;
        let typed = match path.extension()?.to_str()? {
            "jsx" => false,
            "tsx" => true,
            _ => return None,
        };
        let source = self.read(&path)?;
        let offset = |at: &Value| {
            byte_offset(
                &source,
                at["line"].as_u64()?.try_into().ok()?,
                at["character"].as_u64()?.try_into().ok()?,
            )
        };
        extraction(
            &source,
            offset(&range["start"])?..offset(&range["end"])?,
            uri,
            typed,
        )
    }

    pub(crate) fn react_action(&self, params: &Value) -> Option<Value> {
        let kind = "refactor.extract.component";
        if let Some(only) = params.pointer("/context/only").and_then(Value::as_array)
            && !only
                .iter()
                .filter_map(Value::as_str)
                .any(|v| v == kind || kind.strip_prefix(v).is_some_and(|s| s.starts_with('.')))
        {
            return None;
        }
        self.extract_react(params["textDocument"]["uri"].as_str()?, &params["range"])
    }
}

struct Input<'a> {
    name: String,
    expression: &'a str,
    span: Range<usize>,
    ty: String,
}

fn extraction(source: &str, selection: Range<usize>, uri: &str, typed: bool) -> Option<Value> {
    let selected = source.get(selection.clone())?;
    let jsx = selected.trim();
    if !jsx.starts_with('<')
        || !jsx.ends_with('>')
        || source.contains("@jsxImportSource")
        || source.contains("@jsx ")
    {
        return None;
    }
    let start = selection.start + selected.len() - selected.trim_start().len();
    let end = start + jsx.len();
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_typescript::LANGUAGE_TSX.into())
        .ok()?;
    let tree = parser.parse(source, None)?;
    let node = tree
        .root_node()
        .named_descendant_for_byte_range(start, end)?;
    if node.byte_range() != (start..end)
        || node.has_error()
        || !matches!(node.kind(), "jsx_element" | "jsx_self_closing_element")
    {
        return None;
    }

    let mut inputs = Vec::new();
    collect(node, source, &mut inputs)?;
    let eol = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let name = (1..)
        .map(|i| {
            if i == 1 {
                "ExtractedComponent".to_owned()
            } else {
                format!("ExtractedComponent{i}")
            }
        })
        .find(|s| !source.contains(s))?;
    let mut body = jsx.to_owned();
    for input in inputs.iter().rev() {
        body.replace_range(
            input.span.start - start..input.span.end - start,
            &format!("{{{}}}", input.name),
        );
    }
    let mut call = format!("<{name}");
    for input in &inputs {
        call.push_str(&format!(" {}={}", input.name, input.expression));
    }
    call.push_str(" />");
    let names = inputs
        .iter()
        .map(|i| i.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let fields = inputs
        .iter()
        .map(|i| format!("{}: {}", i.name, i.ty))
        .collect::<Vec<_>>()
        .join(", ");
    let (doc, params) = if inputs.is_empty() {
        (String::new(), String::new())
    } else if typed {
        (String::new(), format!("{{ {names} }}: {{ {fields} }}"))
    } else {
        (
            format!("/** @param {{{{ {fields} }}}} props */{eol}"),
            format!("{{ {names} }}"),
        )
    };
    let gap = if source.ends_with('\n') {
        eol.to_owned()
    } else {
        eol.repeat(2)
    };
    let declaration =
        format!("{gap}{doc}function {name}({params}) {{{eol}  return ({body});{eol}}}{eol}");
    let position = |offset: usize| {
        let prefix = &source[..offset];
        json!({"line":prefix.bytes().filter(|b| *b==b'\n').count(),"character":prefix.rsplit('\n').next().unwrap_or_default().encode_utf16().count()})
    };
    let eof = position(source.len());
    let titles: Value = serde_json::from_str(include_str!("titles.json")).ok()?;
    Some(
        json!({"title":titles["en"], "data":{"qiweTitles":titles},"kind":"refactor.extract.component","edit":{"changes":{uri:[
            {"range":{"start":position(start),"end":position(end)},"newText":call},
            {"range":{"start":eof,"end":eof},"newText":declaration}
        ]}}}),
    )
}

fn collect<'a>(node: Node<'_>, source: &'a str, inputs: &mut Vec<Input<'a>>) -> Option<()> {
    let mut pending = vec![node];
    let mut used = HashSet::new();
    let mut suffixes = HashMap::new();
    while let Some(node) = pending.pop() {
        let value = &source[node.byte_range()];
        match node.kind() {
            "jsx_opening_element" | "jsx_closing_element" | "jsx_self_closing_element" => {
                // Capitalized names can refer to a component local to the original function.
                if let Some(tag) = node.child_by_field_name("name")
                    && (tag.kind() != "identifier"
                        || !source[tag.byte_range()].starts_with(|c: char| c.is_ascii_lowercase())
                        || source[tag.byte_range()].contains('-'))
                {
                    return None;
                }
            }
            "jsx_attribute" => {
                let name = node.named_child(0)?;
                if name.kind() != "property_identifier"
                    || matches!(&source[name.byte_range()], "key" | "ref")
                {
                    return None;
                }
            }
            "jsx_expression" => {
                let expression = (0..node.named_child_count())
                    .filter_map(|i| node.named_child(i))
                    .find(|n| n.kind() != "comment");
                let Some(expression) = expression else {
                    continue;
                };
                let parent = node.parent()?;
                let ty = match parent.kind() {
                    "jsx_attribute" => {
                        let attr = &source[parent.named_child(0)?.byte_range()];
                        let tag =
                            &source[parent.parent()?.child_by_field_name("name")?.byte_range()];
                        if attr.contains('-') && !attr.starts_with("aria-") {
                            "unknown".to_owned()
                        } else {
                            format!(r#"import("react").ComponentProps<"{tag}">["{attr}"]"#)
                        }
                    }
                    "jsx_element" if expression.kind() != "spread_element" => {
                        r#"import("react").ReactNode"#.to_owned()
                    }
                    _ => return None,
                };
                let identifier = &source[expression.byte_range()];
                let base = if expression.kind() == "identifier"
                    && !matches!(
                        identifier,
                        "key"
                            | "ref"
                            | "arguments"
                            | "eval"
                            | "__self"
                            | "__source"
                            | "yield"
                            | "await"
                            | "__proto__"
                            | "constructor"
                    ) {
                    identifier
                } else {
                    "value"
                };
                let suffix = suffixes.entry(base).or_insert(0);
                let name = loop {
                    *suffix += 1;
                    let name = if *suffix == 1 {
                        base.to_owned()
                    } else {
                        format!("{base}{suffix}")
                    };
                    if used.insert(name.clone()) {
                        break name;
                    }
                };
                inputs.push(Input {
                    name,
                    expression: value,
                    span: node.byte_range(),
                    ty,
                });
                continue;
            }
            _ => {}
        }
        pending.extend(
            (0..node.named_child_count())
                .rev()
                .filter_map(|i| node.named_child(i)),
        );
    }
    Some(())
}

#[cfg(test)]
mod tests;
