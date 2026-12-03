//! Navigate literal Less imports and exported variables and mixins.

use super::Project;
use raffia::{
    Parser, Span, Spanned, Syntax,
    ast::{
        AtRulePrelude, ComponentValue, ImportPreludeHref, InterpolableStr, LessMixinArgument,
        LessMixinCall, Statement, Stylesheet,
    },
};
use std::{
    collections::{BTreeSet, HashSet},
    path::{Path, PathBuf},
};

type Locations = BTreeSet<(PathBuf, usize, usize)>;

fn contains(span: &Span, offset: usize) -> bool {
    span.start <= offset && offset < span.end
}

fn import<'a, 's>(statement: &'a Statement<'s>) -> Option<(&'a raffia::ast::Str<'s>, bool)> {
    let Statement::AtRule(rule) = statement else {
        return None;
    };
    let (href, include) = match rule.prelude.as_ref()? {
        AtRulePrelude::Import(v) => (&v.href, true),
        AtRulePrelude::LessImport(v) => (
            &v.href,
            !v.options
                .names
                .iter()
                .any(|n| matches!(n.name.as_ref(), "css" | "inline")),
        ),
        _ => return None,
    };
    let ImportPreludeHref::Str(InterpolableStr::Literal(path)) = href else {
        return None;
    };
    Some((path, include))
}

fn resolve(project: &Project, source: &Path, value: &str) -> Option<PathBuf> {
    if value.is_empty() || value.starts_with(['/', '~']) || value.contains([':', '?', '#', '\\']) {
        return None;
    }
    let mut path = source.parent()?.join(value);
    if path.extension().is_none() {
        path.set_extension("less");
    }
    let path = path.canonicalize().ok()?;
    (path.starts_with(&project.root) && path.is_file()).then_some(path)
}

fn symbol_in_value(value: &ComponentValue<'_>, at: usize) -> Option<Span> {
    if !contains(value.span(), at) {
        return None;
    }
    match value {
        ComponentValue::LessVariable(v) => Some(v.span.clone()),
        ComponentValue::LessMixinCall(v) => symbol_in_call(v, at),
        ComponentValue::LessList(v) => v.elements.iter().find_map(|v| symbol_in_value(v, at)),
        ComponentValue::Function(v) => v.args.iter().find_map(|v| symbol_in_value(v, at)),
        ComponentValue::BracketBlock(v) => v.value.iter().find_map(|v| symbol_in_value(v, at)),
        ComponentValue::LessParenthesizedOperation(v) => symbol_in_value(&v.operation, at),
        ComponentValue::LessNegativeValue(v) => symbol_in_value(&v.value, at),
        ComponentValue::LessBinaryOperation(v) => {
            symbol_in_value(&v.left, at).or_else(|| symbol_in_value(&v.right, at))
        }
        ComponentValue::Calc(v) => {
            symbol_in_value(&v.left, at).or_else(|| symbol_in_value(&v.right, at))
        }
        _ => None,
    }
}

fn symbol_in_call(call: &LessMixinCall<'_>, at: usize) -> Option<Span> {
    if call.callee.children.len() == 1 && contains(&call.callee.span, at) {
        return Some(call.callee.span.clone());
    }
    call.args.as_ref()?.args.iter().find_map(|arg| match arg {
        LessMixinArgument::Value(v) => symbol_in_value(v, at),
        LessMixinArgument::Named(v) => symbol_in_value(&v.value, at),
        _ => None,
    })
}

fn exported_name<'a>(statement: &'a Statement<'_>) -> Option<&'a Span> {
    match statement {
        Statement::LessVariableDeclaration(v) => Some(&v.name.span),
        Statement::LessMixinDefinition(v) => Some(v.name.span()),
        _ => None,
    }
}

fn find_exports(project: &Project, pending: Vec<PathBuf>, name: &str) -> Locations {
    let mut pending = pending;
    let mut seen = HashSet::new();
    let mut results = Locations::new();
    let mut bytes = 0;
    while let Some(path) = pending.pop() {
        if seen.len() == 128 || bytes > 8 * 1024 * 1024 {
            break;
        }
        if !seen.insert(path.clone()) {
            continue;
        }
        let Some(text) = project.read(&path) else {
            continue;
        };
        bytes += text.len();
        let Ok(ast) = Parser::new(&text, Syntax::Less).parse::<Stylesheet>() else {
            continue;
        };
        for statement in &ast.statements {
            if let Some((href, true)) = import(statement)
                && let Some(imported) = resolve(project, &path, &href.value)
                && imported.extension().is_some_and(|ext| ext == "less")
            {
                pending.push(imported);
            } else if let Some(span) = exported_name(statement)
                && text.get(span.start..span.end) == Some(name)
            {
                let before = &text[..span.start];
                results.insert((
                    path.clone(),
                    before.bytes().filter(|&b| b == b'\n').count(),
                    before
                        .rsplit('\n')
                        .next()
                        .unwrap_or_default()
                        .encode_utf16()
                        .count(),
                ));
            }
        }
    }
    results
}

pub(super) fn definitions(
    project: &Project,
    path: &Path,
    text: &str,
    at: usize,
) -> Option<Locations> {
    let ast = Parser::new(text, Syntax::Less).parse::<Stylesheet>().ok()?;
    let mut scope = ast.statements.as_slice();
    let mut imports = Vec::new();
    loop {
        for item in scope {
            if let Some((href, include)) = import(item)
                && let Some(imported) = resolve(project, path, &href.value)
            {
                if contains(&href.span, at) {
                    return Some([(imported, 0, 0)].into_iter().collect());
                }
                if include && imported.extension().is_some_and(|ext| ext == "less") {
                    imports.push(imported);
                }
            }
        }
        let statement = scope.iter().find(|s| contains(s.span(), at))?;
        scope = match statement {
            Statement::QualifiedRule(v) => &v.block.statements,
            Statement::LessConditionalQualifiedRule(v) => &v.block.statements,
            Statement::LessMixinDefinition(v) => &v.block.statements,
            Statement::AtRule(v) => &v.block.as_ref()?.statements,
            _ => {
                let span = match statement {
                    Statement::LessMixinCall(v) => symbol_in_call(v, at),
                    Statement::Declaration(v) => {
                        v.value.iter().find_map(|v| symbol_in_value(v, at))
                    }
                    Statement::LessVariableDeclaration(v) => symbol_in_value(&v.value, at),
                    _ => None,
                }?;
                return Some(find_exports(
                    project,
                    imports,
                    text.get(span.start..span.end)?,
                ));
            }
        };
    }
}
