use super::*;

#[test]
fn updating_a_scoped_alias_keeps_its_original_registry_package_and_dependency_group() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::write(
        root.join("package.json"),
        r#"{"name":"test","devDependencies":{"pretty":"npm:@acme/printer@^1"}}"#,
    )
    .unwrap();
    let request:Request=serde_json::from_value(serde_json::json!({"action":"update","name":"@acme/printer","alias":"pretty","version":"2.0.0"})).unwrap();
    let plan = javascript(root, &request).unwrap();
    assert_eq!(plan.program, "npm");
    assert_eq!(
        plan.arguments,
        ["install", "pretty@npm:@acme/printer@2.0.0", "-D"]
    );
}

#[test]
fn a_new_project_uses_its_configured_manager_before_any_lockfile_exists() {
    for (config, manager, lock) in [
        ("bunfig.toml", "bun", "bun.lock"),
        (".yarnrc.yml", "yarn", "yarn.lock"),
        ("pnpm-workspace.yaml", "pnpm", "pnpm-lock.yaml"),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::write(root.join("package.json"), r#"{"name":"fresh"}"#).unwrap();
        std::fs::write(root.join(config), "").unwrap();
        let request: Request =
            serde_json::from_value(serde_json::json!({"action":"add","name":"zod","version":""}))
                .unwrap();
        let plan = javascript(root, &request).unwrap();
        assert_eq!(plan.program, manager);
        assert!(plan.files.contains(&root.join(lock)));
        assert!(!root.join(lock).exists());
    }
}
