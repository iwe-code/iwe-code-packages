use super::*;
use crate::navigation::Framework;

#[test]
fn html_jsx_vue_svelte_static_classes_and_keyframes_have_exact_ranges() {
    let temp = crate::navigation::tests::Fixture::new();
    let root = temp.0.clone();
    let css = root.join("theme.css");
    let variables = root.join("motion.css");
    std::fs::write(
        &css,
        "@import './motion.css'; .card.blue { animation: pulse 1s ease-in; }",
    )
    .unwrap();
    std::fs::write(&variables, "@keyframes pulse { from { opacity: 0; } }").unwrap();
    std::fs::write(root.join("unused.css"), ".card {}").unwrap();
    let nested = root.join("nested");
    std::fs::create_dir(&nested).unwrap();
    std::fs::write(nested.join("package.json"), "{}").unwrap();
    std::fs::write(nested.join("foreign.css"), ".card {}").unwrap();
    std::fs::write(root.join(".gitignore"), "ignored.html\n").unwrap();
    std::fs::write(root.join("ignored.html"), "<p class='card'>ignored</p>").unwrap();
    std::fs::write(root.join("Private.module.css"), ".card {}").unwrap();
    let mut project = Project::new(Framework::Styles, root.clone()).unwrap();
    let examples = [
        (
            "index.html",
            "<link rel='stylesheet' href='./theme.css'><p class='card'>txt</p>",
            "card",
        ),
        (
            "App.tsx",
            "import './theme.css'; const ok = <div className={'card'} />; const fake='<p className=\"card\"/>';",
            "card",
        ),
        (
            "A.vue",
            "<template><div :class=\"{ card: flag }\"/></template><style>.card {color:red}</style>",
            "card",
        ),
        (
            "B.svelte",
            "<div class:card={active}></div><style>.card {color:blue}</style>",
            "card",
        ),
    ];
    for (name, source, needle) in examples {
        let file = root.join(name);
        std::fs::write(&file, source).unwrap();
        let targets = locations(
            &project,
            &file,
            source.find(needle).unwrap() + 1,
            false,
            false,
        )
        .unwrap();
        assert_eq!(targets.len(), 1, "{name}: {targets:?}");
        let target = Url::parse(targets[0]["uri"].as_str().unwrap())
            .unwrap()
            .to_file_path()
            .unwrap();
        assert_eq!(
            target,
            if matches!(name, "A.vue" | "B.svelte") {
                file
            } else {
                css.clone()
            }
        );
    }
    let raw = project.read(&css).unwrap();
    let key = locations(&project, &css, raw.find("pulse").unwrap() + 1, false, false).unwrap();
    assert_eq!(key.len(), 1);
    assert!(key[0]["uri"].as_str().unwrap().ends_with("motion.css"));
    let back = locations(&project, &variables, 12, true, false).unwrap();
    assert_eq!(back.len(), 1);
    assert!(back[0]["uri"].as_str().unwrap().ends_with("theme.css"));
    let class = locations(&project, &css, raw.find(".card").unwrap() + 2, true, false).unwrap();
    assert_eq!(class.len(), 2, "{class:?}");
    let jsx = root.join("App.tsx");
    let draft =
        "import './theme.css'; const fake=\"className='card'\"; const node=<p className={prop}/>";
    project.update(jsx.clone(), draft);
    assert!(
        locations(
            &project,
            &jsx,
            draft.find("card").unwrap() + 1,
            false,
            false
        )
        .is_none()
    );
    let class = locations(&project, &css, raw.find(".card").unwrap() + 2, true, false).unwrap();
    assert_eq!(class.len(), 1);
}

#[test]
fn static_expression_keys_and_utf16_ranges_exclude_conditions_and_class_lookalikes() {
    let temp = crate::navigation::tests::Fixture::new();
    let root = &temp.0;
    let css = root.join("theme.css");
    std::fs::write(
        &css,
        "/*🚀*/.ready, .other {animation: 1s ease spin;} @keyframes spin {}",
    )
    .unwrap();
    let vue = root.join("A.vue");
    let source = r#"<template><div :class="mode === 'wrong' ? ['ready'] : {'other': flag}"></div></template>"#;
    std::fs::write(&vue, source).unwrap();
    let project = Project::new(Framework::Styles, root.clone()).unwrap();
    let targets = locations(&project, &vue, source.find("ready").unwrap(), false, false).unwrap();
    assert_eq!(targets.len(), 1);
    assert_eq!(
        targets[0]["range"],
        json!({"start":{"line":0,"character":7},"end":{"line":0,"character":12}})
    );
    assert!(locations(&project, &vue, source.find("wrong").unwrap(), false, false).is_none());
    assert!(locations(&project, &vue, source.find("flag").unwrap(), false, false).is_none());
    let stylesheet = project.read(&css).unwrap();
    assert!(
        locations(
            &project,
            &css,
            stylesheet.find("ease").unwrap(),
            false,
            false
        )
        .is_none()
    );
    assert_eq!(
        locations(
            &project,
            &css,
            stylesheet.find("spin").unwrap(),
            false,
            false
        )
        .unwrap()
        .len(),
        1
    );
}
