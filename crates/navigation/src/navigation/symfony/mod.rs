//! Follow static Twig, routing and container references in Symfony projects.

use super::{Project, valid_relative};
use ludtwig_parser::syntax::untyped::SyntaxKind as K;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

mod config;
mod php_types;
mod routes;
use php_types::Receiver;

#[derive(Debug, PartialEq)]
enum Reference<'a> {
    Template(&'a str),
    Service(&'a str),
    Route(&'a str),
}

fn twig(source: &str, offset: usize) -> Option<Reference<'_>> {
    let (root, _) = ludtwig_parser::parse(source).split();
    let token = root
        .token_at_offset(u32::try_from(offset).ok()?.into())
        .right_biased()?;
    let literal = token
        .parent_ancestors()
        .find(|node| node.kind() == K::TWIG_LITERAL_STRING)?;
    let inner = literal
        .children()
        .find(|node| node.kind() == K::TWIG_LITERAL_STRING_INNER)?;
    let range = inner.text_range();
    let value = source.get(usize::from(range.start())..usize::from(range.end()))?;
    if inner.children().next().is_some()
        || value.contains('\\')
        || literal
            .ancestors()
            .any(|node| node.kind() == K::TWIG_VERBATIM)
    {
        return None;
    }
    let expr = literal.parent()?;
    if expr.kind() == K::TWIG_USE && expr.first_child()? == literal {
        return Some(Reference::Template(value));
    }
    let owner = expr.parent()?;
    if expr.kind() != K::TWIG_EXPRESSION || expr.first_child()? != literal {
        return None;
    }
    match owner.kind() {
        K::TWIG_EXTENDS
        | K::TWIG_INCLUDE
        | K::TWIG_EMBED_STARTING_BLOCK
        | K::TWIG_IMPORT
        | K::TWIG_FROM
            if owner.first_child()? == expr =>
        {
            Some(Reference::Template(value))
        }
        K::TWIG_ARGUMENTS if owner.first_child()? == expr => {
            let call = owner.parent()?;
            if call.kind() != K::TWIG_FUNCTION_CALL {
                return None;
            }
            let callee = call.first_child()?.first_child()?;
            if callee.kind() != K::TWIG_LITERAL_NAME {
                return None;
            }
            match callee.text().to_string().trim() {
                "include" | "source" => Some(Reference::Template(value)),
                "path" | "url" => Some(Reference::Route(value)),
                _ => None,
            }
        }
        _ => None,
    }
}

fn php(source: &str, offset: usize) -> Option<Reference<'_>> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_php::LANGUAGE_PHP.into())
        .ok()?;
    let tree = parser.parse(source, None)?;
    let mut node = tree
        .root_node()
        .named_descendant_for_byte_range(offset, offset)?;
    if node.kind() == "string_content" {
        node = node.parent()?;
    }
    if !matches!(node.kind(), "string" | "encapsed_string")
        || node.named_child_count() != 1
        || node.named_child(0)?.kind() != "string_content"
    {
        return None;
    }
    let text = |n: tree_sitter::Node<'_>| source.get(n.byte_range());
    let value = text(node.named_child(0)?)?;
    let argument = node.parent()?;
    let arguments = argument.parent()?;
    if argument.kind() != "argument" || arguments.kind() != "arguments" {
        return None;
    }
    let name = argument.child_by_field_name("name").and_then(text);
    let call = arguments.parent()?;
    if call.kind() == "attribute" {
        let attribute = text(call.named_child(0)?)?;
        return (php_types::resolves(source, call, attribute, php_types::AUTOWIRE)
            && name == Some("service"))
        .then_some(Reference::Service(value));
    }
    if !matches!(
        call.kind(),
        "member_call_expression" | "nullsafe_member_call_expression"
    ) {
        return None;
    }
    let positional = name.is_none()
        && arguments
            .named_children(&mut arguments.walk())
            .find(|arg| arg.kind() == "argument")?
            == argument;
    let receiver = php_types::receiver(source, call)?;
    let method = text(call.child_by_field_name("name")?)?;
    match method {
        "render" | "renderView" | "renderBlock" | "renderBlockView"
            if matches!(receiver, Receiver::Controller | Receiver::Twig)
                && (positional || matches!(name, Some("view" | "name"))) =>
        {
            Some(Reference::Template(value))
        }
        "load" | "display"
            if receiver == Receiver::Twig && (positional || name == Some("name")) =>
        {
            Some(Reference::Template(value))
        }
        "get" | "has" if receiver == Receiver::Container && (positional || name == Some("id")) => {
            Some(Reference::Service(value))
        }
        "generateUrl" | "redirectToRoute"
            if receiver == Receiver::Controller && (positional || name == Some("route")) =>
        {
            Some(Reference::Route(value))
        }
        _ => None,
    }
}

pub(super) fn definitions(
    project: &Project,
    path: &Path,
    source: &str,
    offset: usize,
) -> Option<BTreeSet<(PathBuf, usize, usize)>> {
    let link = match path.extension()?.to_str()? {
        "php" => php(source, offset)?,
        "twig" => twig(source, offset)?,
        _ => return None,
    };
    let found = match link {
        Reference::Template(name) => config::template(project, name).map(|path| (path, 0, 0)),
        Reference::Service(id) => config::definition(project, id, false),
        Reference::Route(id) => config::definition(project, id, true),
    };
    Some(found.into_iter().collect())
}

#[cfg(test)]
mod tests;
