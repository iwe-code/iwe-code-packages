//! Recognize framework receiver types from local PHP declarations and namespace imports.

use tree_sitter::Node;

pub(super) const CONTROLLER: &str =
    "Symfony\\Bundle\\FrameworkBundle\\Controller\\AbstractController";
pub(super) const AUTOWIRE: &str = "Symfony\\Component\\DependencyInjection\\Attribute\\Autowire";
pub(super) const ROUTE: &str = "Symfony\\Component\\Routing\\Attribute\\Route";

use crate::php_names::ancestor;
pub(super) use crate::php_names::resolves;

fn controller(source: &str, node: Node<'_>) -> bool {
    let Some(class) = ancestor(node, "class_declaration") else {
        return false;
    };
    let Some(base) = class
        .named_children(&mut class.walk())
        .find(|n| n.kind() == "base_clause")
        .and_then(|n| n.named_child(0))
    else {
        return false;
    };
    resolves(source, node, &source[base.byte_range()], CONTROLLER)
}

#[derive(PartialEq)]
pub(super) enum Receiver {
    Controller,
    Container,
    Twig,
}

pub(super) fn receiver(source: &str, node: Node<'_>) -> Option<Receiver> {
    let text = |n: Node<'_>| &source[n.byte_range()];
    let object = node.child_by_field_name("object")?;
    let class = ancestor(node, "class_declaration");
    let ty = match object.kind() {
        "variable_name" if text(object) == "$this" => {
            return controller(source, node).then_some(Receiver::Controller);
        }
        "variable_name" => {
            let function = std::iter::successors(Some(node), |n| n.parent()).find(|n| {
                matches!(
                    n.kind(),
                    "method_declaration"
                        | "function_definition"
                        | "anonymous_function"
                        | "arrow_function"
                )
            })?;
            parameter_type(source, function, text(object))?
        }
        "member_access_expression" if text(object.child_by_field_name("object")?) == "$this" => {
            let name = text(object.child_by_field_name("name")?);
            let variable = format!("${name}");
            let body = class?.child_by_field_name("body")?;
            let ty = body
                .named_children(&mut body.walk())
                .find_map(|member| match member.kind() {
                    "method_declaration"
                        if text(member.child_by_field_name("name")?)
                            .eq_ignore_ascii_case("__construct") =>
                    {
                        let params = member.child_by_field_name("parameters")?;
                        params
                            .named_children(&mut params.walk())
                            .find(|p| {
                                p.kind() == "property_promotion_parameter"
                                    && p.child_by_field_name("name").map(text)
                                        == Some(variable.as_str())
                            })
                            .and_then(|p| p.child_by_field_name("type"))
                    }
                    "property_declaration"
                        if member.named_children(&mut member.walk()).any(|p| {
                            p.kind() == "property_element"
                                && p.named_child(0).map(text) == Some(variable.as_str())
                        }) =>
                    {
                        member.child_by_field_name("type")
                    }
                    _ => None,
                });
            if ty.is_none() && name == "container" && controller(source, node) {
                return Some(Receiver::Container);
            }
            ty?
        }
        _ => return None,
    };
    let name = text(ty).trim_start_matches('?');
    if resolves(source, node, name, "Twig\\Environment") {
        Some(Receiver::Twig)
    } else if [
        "Psr\\Container\\ContainerInterface",
        "Symfony\\Component\\DependencyInjection\\ContainerInterface",
        "Symfony\\Component\\DependencyInjection\\Container",
    ]
    .iter()
    .any(|t| resolves(source, node, name, t))
    {
        Some(Receiver::Container)
    } else {
        None
    }
}

fn parameter_type<'a>(source: &str, function: Node<'a>, name: &str) -> Option<Node<'a>> {
    let params = function.child_by_field_name("parameters")?;
    params
        .named_children(&mut params.walk())
        .find(|p| {
            p.child_by_field_name("name")
                .is_some_and(|n| &source[n.byte_range()] == name)
        })?
        .child_by_field_name("type")
}
