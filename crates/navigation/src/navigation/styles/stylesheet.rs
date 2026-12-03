//! Read selectors, animation names and local imports from the CSS syntax tree.

use super::{Document, Kind};
use raffia::{
    Parser, Spanned, Syntax,
    ast::{
        AtRulePrelude, ComplexSelectorChild, ComponentValue, CompoundSelector, ImportPreludeHref,
        InterpolableIdent, InterpolableStr, KeyframesName, PseudoClassSelectorArgKind,
        SelectorList, SimpleSelector, Statement, Stylesheet,
    },
};

fn selectors(doc: &mut Document, list: &SelectorList<'_>, base: usize) {
    for complex in &list.selectors {
        for child in &complex.children {
            if let ComplexSelectorChild::CompoundSelector(selector) = child {
                compound(doc, selector, base);
            }
        }
    }
}
fn compound(doc: &mut Document, compound: &CompoundSelector<'_>, base: usize) {
    for child in &compound.children {
        match child {
            SimpleSelector::Class(class) => {
                if let InterpolableIdent::Literal(name) = &class.name {
                    doc.name(
                        &name.name,
                        base + name.span.start..base + name.span.end,
                        Kind::Class,
                        true,
                    );
                }
            }
            SimpleSelector::PseudoClass(pseudo) => {
                if let Some(argument) = &pseudo.arg
                    && let PseudoClassSelectorArgKind::SelectorList(children) = &argument.kind
                {
                    selectors(doc, children, base);
                }
            }
            _ => {}
        }
    }
}
fn shorthand_keyword(value: &str) -> bool {
    matches!(
        value.to_ascii_lowercase().as_str(),
        "none"
            | "initial"
            | "inherit"
            | "unset"
            | "revert"
            | "revert-layer"
            | "linear"
            | "ease"
            | "ease-in"
            | "ease-out"
            | "ease-in-out"
            | "step-start"
            | "step-end"
            | "infinite"
            | "normal"
            | "reverse"
            | "alternate"
            | "alternate-reverse"
            | "forwards"
            | "backwards"
            | "both"
            | "running"
            | "paused"
            | "auto"
    )
}
fn statements(doc: &mut Document, list: &[Statement<'_>], base: usize) {
    for stmt in list {
        match stmt {
            Statement::QualifiedRule(rule) => {
                selectors(doc, &rule.selector, base);
                statements(doc, &rule.block.statements, base);
            }
            Statement::AtRule(rule) => {
                match &rule.prelude {
                    Some(AtRulePrelude::Keyframes(name)) => {
                        let value = match name {
                            KeyframesName::Ident(InterpolableIdent::Literal(id)) => {
                                Some((&*id.name, id.span.start, id.span.end))
                            }
                            KeyframesName::Str(InterpolableStr::Literal(s)) => {
                                Some((&*s.value, s.span.start + 1, s.span.end - 1))
                            }
                            _ => None,
                        };
                        if let Some((value, start, end)) = value {
                            doc.name(value, base + start..base + end, Kind::Animation, true);
                        }
                    }
                    Some(AtRulePrelude::Import(import)) => {
                        if let ImportPreludeHref::Str(InterpolableStr::Literal(path)) = &import.href
                        {
                            doc.imports.push(path.value.to_string());
                        }
                    }
                    _ => {}
                }
                if let Some(block) = &rule.block {
                    statements(doc, &block.statements, base);
                }
            }
            Statement::Declaration(declaration) => {
                let InterpolableIdent::Literal(id) = &declaration.name else {
                    continue;
                };
                let property = id.name.to_ascii_lowercase();
                if !matches!(
                    property.as_str(),
                    "animation" | "animation-name" | "-webkit-animation" | "-webkit-animation-name"
                ) {
                    continue;
                }
                for value in &declaration.value {
                    let span = value.span();
                    match value {
                        ComponentValue::InterpolableIdent(InterpolableIdent::Literal(name))
                            if !(if property.ends_with("-name") {
                                matches!(
                                    name.name.as_ref(),
                                    "none"
                                        | "initial"
                                        | "inherit"
                                        | "unset"
                                        | "revert"
                                        | "revert-layer"
                                )
                            } else {
                                shorthand_keyword(&name.name)
                            }) =>
                        {
                            doc.name(
                                &name.name,
                                base + span.start..base + span.end,
                                Kind::Animation,
                                false,
                            );
                        }
                        ComponentValue::InterpolableStr(InterpolableStr::Literal(s)) => doc.name(
                            &s.value,
                            base + span.start + 1..base + span.end - 1,
                            Kind::Animation,
                            false,
                        ),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}
pub(super) fn collect(doc: &mut Document, css: &str, base: usize) {
    let mut parser = Parser::new(css, Syntax::Css);
    if let Ok(sheet) = parser.parse::<Stylesheet>() {
        statements(doc, &sheet.statements, base);
    }
}
