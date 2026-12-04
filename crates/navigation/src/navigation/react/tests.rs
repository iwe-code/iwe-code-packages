use super::*;

#[test]
fn extracts_intrinsic_markup_and_preserves_expression_order_and_unicode_ranges() {
    let snippet = r#"<button title={label} onClick={e => act(e)}>{label}<i>🌲</i></button>"#;
    let prefix = "const ExtractedComponent = 1;\r\nconst view = <>🌲";
    let source = format!("{prefix}{snippet}</>;\r\n");
    let selection = prefix.len()..prefix.len() + snippet.len();
    for typed in [true, false] {
        let result = extraction(&source, selection.clone(), "file:///test", typed).unwrap();
        let edits = &result["edit"]["changes"]["file:///test"];
        assert_eq!(
            edits[0]["newText"],
            "<ExtractedComponent2 label={label} value={e => act(e)} label2={label} />"
        );
        assert_eq!(
            edits[0]["range"]["start"]["character"],
            "const view = <>🌲".encode_utf16().count()
        );
        let declaration = edits[1]["newText"].as_str().unwrap();
        assert!(declaration.contains(r#"import("react").ComponentProps<"button">["onClick"]"#));
        assert!(
            declaration
                .contains("<button title={label} onClick={value}>{label2}<i>🌲</i></button>")
        );
        assert_eq!(declaration.contains("@param"), !typed);
        assert!(!declaration.replace("\r\n", "").contains('\n'));
    }
}

#[test]
fn skips_ambiguous_selections_spreads_and_component_identity_changes() {
    for jsx in [
        "<Child />",
        "<span {...props} />",
        "<span ref={ref} />",
        "<div key={id}/>",
        "<x-panel />",
        "<span>{...children}</span>",
        "<ui.Card />",
        "<p></p><p></p>",
    ] {
        let source = format!("const result = <>{jsx}</>;");
        let start = source.find(jsx).unwrap();
        assert!(
            extraction(&source, start..start + jsx.len(), "u", true).is_none(),
            "{jsx}"
        );
    }
}
