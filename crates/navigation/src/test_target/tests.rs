use super::*;

#[test]
fn go_test_lens_selects_its_function_body() {
    let file = std::env::current_dir().unwrap().join("badge_test.go");
    let uri = url::Url::from_file_path(&file).unwrap();
    let mut r = Request {
        build_names: vec!["alternate".into()],
        file,
        text: "package p\nfunc TestBadge(t *T) {\n   check()\n}\n\nfunc TestOther(t *T) {}".into(),
        position: Position {
            line: 2,
            character: 3,
        },
        response: json!([{"range":{"start":{"line":1}},"command":{"command":"gopls.run_tests","arguments":[{"URI":uri.as_str(),"Tests":["TestBadge"]}]}}]),
    };
    assert_eq!(go(&r).unwrap()["name"], "TestBadge");
    assert!(
        go(&r).unwrap()["arguments"]
            .as_array()
            .unwrap()
            .contains(&json!("-tags=alternate"))
    );
    r.position.line = 4;
    r.position.character = 0;
    assert!(go(&r).is_none());
}

#[test]
fn go_selects_the_named_nested_subtest_and_escapes_each_filter_component() {
    let file = std::env::current_dir().unwrap().join("badge_test.go");
    let uri = url::Url::from_file_path(&file).unwrap();
    let mut req = Request {
        build_names: vec![],
        file,
        text: r#"package p
func TestBadge(top *testing.T) {
    top.Run("labels", func(child *testing.T) {
        child.Run(`first case.+`, func(t *testing.T) {
            check()
        })
        child.Run("first caseX", func(t *testing.T) {})
    })
}"#
        .to_owned(),
        position: Position {
            line: 4,
            character: 13,
        },
        response: json!([{"range":{"start":{"line":1}},"command":{"command":"gopls.run_tests","arguments":[{"URI":uri.as_str(),"Tests":["TestBadge"]}]}}]),
    };
    let test = go(&req).unwrap();
    assert_eq!(test["name"], "TestBadge/labels/first_case.+");
    assert_eq!(
        test["arguments"][4],
        r"^TestBadge$/^labels$/^first_case\.\+$"
    );
    req.text = req.text.replace("first caseX", "first case.+");
    assert!(go(&req).is_none());
    req.text = req.text.replace("`first case.+`", "dynamicName");
    assert!(go(&req).is_none());
}

#[test]
fn fuzz_targets_require_the_testing_import_and_signature() {
    let path = std::env::current_dir().unwrap().join("modes_test.go");
    for (import, declaration, valid) in [
        (
            "stdtest \"testing\"",
            "func FuzzName(f *stdtest.F) {}",
            true,
        ),
        (
            "stdtest \"example.org/testing\"",
            "func FuzzName(f *stdtest.F) {}",
            false,
        ),
        ("\"testing\"", "func FuzzName(f *testing.T) {}", false),
        (
            "\"testing\"",
            "func FuzzName(f, other *testing.F) {}",
            false,
        ),
        (
            "\"testing\"",
            "func FuzzName(f *testing.F) error { return nil }",
            false,
        ),
        ("\"testing\"", "func Fuzzname(f *testing.F) {}", false),
        (". \"testing\"", "func FuzzName(f *F) {}", true),
    ] {
        let req = Request {
            file: path.clone(),
            text: format!("package modes\nimport {import}\n{declaration}\n"),
            position: Position {
                line: 2,
                character: 6,
            },
            response: json!([]),
            build_names: vec![],
        };
        assert_eq!(go(&req).is_some(), valid, "{declaration} with {import}");
        if valid {
            let target = go(&req).unwrap();
            assert_eq!(target["format"], "go-json");
            assert!(target["choices"].as_array().unwrap().iter().any(|c| {
                c["mode"] == "fuzz"
                    && c["arguments"]
                        .as_array()
                        .unwrap()
                        .contains(&json!("-fuzztime=10s"))
            }));
        }
    }
}

#[test]
fn pest_data_sets_and_phpunit_attributes_use_static_names_and_the_declared_import() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("vendor/bin");
    std::fs::create_dir_all(&bin).unwrap();
    for name in ["pest", "phpunit"] {
        std::fs::write(bin.join(name), "").unwrap();
    }
    std::fs::write(root.path().join("composer.json"), "{}").unwrap();
    let cases = [
        (
            "<?php it('works', function () {})->with(['a/b' => [1]]);",
            "a/b",
            Some("it works with data set \"dataset \"a/b\"\""),
        ),
        (
            "<?php it('works', function () {})->with(['a/b' => [1]])->with('another');",
            "a/b",
            None,
        ),
        (
            "<?php it('works', function () {})->with($data);",
            "data",
            None,
        ),
        ("<?php it(\"number $i\", function () {});", "number", None),
        (
            "<?php use PHPUnit\\Framework\\Attributes\\TestWith as Row; class Sample { #[Row([1], 'one')] function testValue($x) {} }",
            "one",
            Some("testValue with data set \"one\""),
        ),
        (
            "<?php use Project\\Test; class Sample { #[Test] function sample() {} }",
            "sample()",
            None,
        ),
    ];
    for (source, marker, expected) in cases {
        let req = Request {
            file: root.path().join("SampleTest.php"),
            text: source.into(),
            position: Position {
                line: 0,
                character: source.find(marker).unwrap() as u32 + 1,
            },
            response: Value::Null,
            build_names: vec![],
        };
        let test = scripts::phpunit(&req, root.path());
        assert_eq!(
            test.as_ref().and_then(|v| v["name"].as_str()),
            expected,
            "{source}"
        );
        if marker == "a/b" && expected.is_some() {
            assert!(
                test.unwrap()["arguments"][4]
                    .as_str()
                    .unwrap()
                    .contains("a\\/b")
            );
        }
    }
}
