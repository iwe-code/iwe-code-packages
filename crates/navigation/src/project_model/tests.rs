use super::{cargo, composer, go, node};
use serde_json::json;
use std::{fs, path::Path};

#[test]
fn pnpm_importers_keep_their_own_locked_versions_without_installed_packages() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::write(
        root.join("package.json"),
        r#"{"name":"workspace","private":true}"#,
    )
    .unwrap();
    fs::write(root.join("pnpm-workspace.yaml"), "packages: ['apps/*']\n").unwrap();
    for (name, version) in [("one", "^1"), ("two", "^2")] {
        let dir = root.join("apps").join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("package.json"),
            json!({"name":name,"dependencies":{"label":version}}).to_string(),
        )
        .unwrap();
    }
    let lock = "lockfileVersion: '9.0'\nimporters:\n  .: {}\n  apps/one:\n    dependencies:\n      label: {specifier: ^1, version: 1.0.0}\n  apps/two:\n    dependencies:\n      label: {specifier: ^2, version: 2.0.0}\npackages:\n  label@1.0.0: {}\n  label@2.0.0: {}\nsnapshots:\n  label@1.0.0: {}\n  label@2.0.0: {}\n";
    fs::write(root.join("pnpm-lock.yaml"), lock).unwrap();
    let graph = node::load(&root.join("apps/one")).unwrap();
    for (name, version) in [("one", "1.0.0"), ("two", "2.0.0")] {
        let directory = root.join("apps").join(name);
        let member = &graph["packages"][directory.to_str().unwrap()];
        let id = member["dependencies"][0]["package"].as_str().unwrap();
        let selected = &graph["packages"][id];
        assert_eq!(selected["name"], "label");
        assert_eq!(selected["version"], version);
        assert_eq!(selected["installed"], false);
        let line = selected["locked"]["line"].as_u64().unwrap() as usize;
        let col = selected["locked"]["character"].as_u64().unwrap() as usize;
        assert!(lock.lines().nth(line).unwrap()[col..].starts_with(&format!("label@{version}")));
    }
    assert!(!root.join("node_modules").exists());
    assert_eq!(
        fs::read_to_string(root.join("pnpm-lock.yaml")).unwrap(),
        lock
    );
}

#[test]
fn cargo_graph_matches_the_resolved_member_its_source_and_its_locked_entry() {
    let cwd = std::env::current_dir().unwrap();
    let root = cwd
        .ancestors()
        .map(|dir| dir.join("tests/projects/rust"))
        .find(|dir| dir.join("Cargo.toml").is_file())
        .unwrap()
        .canonicalize()
        .unwrap();
    let lock = root.join("Cargo.lock");
    let before = std::fs::read_to_string(&lock).unwrap();
    let model = cargo::load(&root.join("app"), "").unwrap();
    let packages = model["packages"].as_object().unwrap();
    let app = packages.values().find(|p| p["name"] == "demo").unwrap();
    let edge = &app["dependencies"][0];
    let library = &packages[edge["package"].as_str().unwrap()];
    assert_eq!(edge["alias"], "badges");
    assert_eq!(edge["requirement"], "*");
    assert_eq!(library["version"], "0.1.0");
    assert_eq!(library["origin"], "workspace");
    let source = Path::new(library["source"].as_str().unwrap());
    assert_eq!(
        source.canonicalize().unwrap(),
        root.join("badges/src/lib.rs").canonicalize().unwrap()
    );
    let entry = &library["locked"];
    assert_eq!(
        Path::new(entry["path"].as_str().unwrap())
            .canonicalize()
            .unwrap(),
        lock.canonicalize().unwrap()
    );
    assert_eq!(
        before
            .lines()
            .nth(entry["line"].as_u64().unwrap() as usize)
            .unwrap(),
        "name = \"badges\""
    );
    assert_eq!(before, std::fs::read_to_string(lock).unwrap());
}

#[test]
fn cargo_lists_real_target_sources_and_resolves_the_selected_features() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("Cargo.toml"), "[package]\nname='demo'\nversion='0.1.0'\nedition='2021'\n[workspace]\nmembers=['derive']\n[features]\nbright=[]\n[[example]]\nname='display'\nrequired-features=['bright']\n").unwrap();
    for file in [
        "src/lib.rs",
        "src/main.rs",
        "examples/display.rs",
        "tests/api.rs",
        "benches/timing.rs",
        "build.rs",
        "derive/src/lib.rs",
    ] {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }
    fs::write(
        root.join("derive/Cargo.toml"),
        "[package]\nname='derive'\nversion='0.1.0'\nedition='2021'\n[lib]\nproc-macro=true\n",
    )
    .unwrap();
    assert!(
        std::process::Command::new("cargo")
            .args(["generate-lockfile", "--offline"])
            .current_dir(root)
            .status()
            .unwrap()
            .success()
    );
    for features in ["", "bright"] {
        let model = cargo::load(root, features).unwrap();
        let members: Vec<_> = model["members"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| &model["packages"][id.as_str().unwrap()])
            .collect();
        let package = members.iter().find(|p| p["name"] == "demo").unwrap();
        let active = package["activeFeatures"].as_array().unwrap();
        assert_eq!(active.iter().any(|v| v == "bright"), !features.is_empty());
        for (kind, file) in [
            ("lib", "src/lib.rs"),
            ("bin", "src/main.rs"),
            ("example", "examples/display.rs"),
            ("test", "tests/api.rs"),
            ("bench", "benches/timing.rs"),
            ("proc-macro", "derive/src/lib.rs"),
            ("custom-build", "build.rs"),
        ] {
            let target = members
                .iter()
                .flat_map(|p| p["buildTargets"].as_array().unwrap())
                .find(|t| t["kind"] == kind)
                .unwrap();
            assert_eq!(
                Path::new(target["source"].as_str().unwrap())
                    .canonicalize()
                    .unwrap(),
                root.join(file).canonicalize().unwrap()
            );
            assert_eq!(target["edition"], "2021");
            if kind == "example" {
                assert_eq!(target["requires"], json!(["bright"]));
            }
        }
    }
}

#[test]
fn composer_resolves_a_virtual_package_and_separates_the_locked_and_installed_versions() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let dir = root.join("deps/fixture/badges");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(root.join("deps/composer")).unwrap();
    fs::write(root.join("composer.json"), json!({"name":"fixture/app","config":{"vendor-dir":"deps"},"require":{"fixture/api":"^1","ext-pdo":"*"}}).to_string()).unwrap();
    let record = json!({"name":"fixture/badges","version":"1.2.3","description":"🏷","provide":{"fixture/api":"1.2.3"},"autoload":{"psr-4":{"BadgeKit\\":"src/"}}});
    fs::write(dir.join("composer.json"), record.to_string()).unwrap();
    fs::write(dir.join("src/Badge.php"), "<?php class Badge {}").unwrap();
    fs::write(root.join("deps/composer/installed.json"),json!({"packages":[{"name":"fixture/badges","version":"1.1.0","install-path":"../fixture/badges"}]}).to_string()).unwrap();
    let lock =
        json!({"packages":[record],"packages-dev":[],"platform":{"ext-pdo":"*"},"platform-dev":{}})
            .to_string();
    fs::write(root.join("composer.lock"), &lock).unwrap();
    assert_eq!(
        composer::owner(&dir, &root).as_deref(),
        Some(root.as_path())
    );
    assert_eq!(composer::owner(&dir, &dir), None);
    let independent = root.join("deps/unregistered/application");
    fs::create_dir_all(&independent).unwrap();
    fs::write(
        independent.join("composer.json"),
        r#"{"name":"fixture/independent"}"#,
    )
    .unwrap();
    assert_eq!(composer::owner(&independent, &root), None);
    let graph = composer::load(&root).unwrap();
    let packages = &graph["packages"];
    let edge = packages["workspace:fixture/app"]["dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["alias"] == "fixture/api")
        .unwrap();
    assert_eq!(edge["package"], "fixture/badges");
    assert_eq!(packages["ext-pdo"]["origin"], "extension");
    let package = &packages["fixture/badges"];
    assert_eq!(package["version"], "1.2.3");
    assert_eq!(package["installedVersion"], "1.1.0");
    assert_eq!(package["installed"], true);
    assert_eq!(
        Path::new(package["source"].as_str().unwrap()),
        dir.join("src/Badge.php")
    );
    let column = package["locked"]["character"].as_u64().unwrap() as usize;
    let encoded = lock.encode_utf16().collect::<Vec<_>>();
    assert!(
        String::from_utf16(&encoded[column..])
            .unwrap()
            .starts_with("\"1.2.3\"")
    );
    fs::remove_file(dir.join("composer.json")).unwrap();
    let graph = composer::load(&root).unwrap();
    assert_eq!(graph["packages"]["fixture/badges"]["installed"], false);
    assert!(graph["packages"]["fixture/badges"]["source"].is_null());
}

#[test]
#[ignore = "requires a Go toolchain supporting workspaces"]
fn go_uses_workspace_and_relative_replacements_without_writing_project_files() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    for (name, body) in [
        (
            "app",
            "module example.test/app\n\ngo 1.18\n\nrequire example.test/lib v1.0.0\n",
        ),
        ("lib", "module example.test/lib\n\ngo 1.18\n"),
    ] {
        fs::create_dir(root.join(name)).unwrap();
        fs::write(root.join(name).join("go.mod"), body).unwrap();
        fs::write(
            root.join(name).join("example.go"),
            format!("package {name}\n"),
        )
        .unwrap();
    }
    let work = root.join("go.work");
    let original = "go 1.18\n\nuse ./app\n\nreplace example.test/lib => ./lib\n";
    fs::write(&work, original).unwrap();
    let assert_model = |graph: serde_json::Value| {
        let pkg = &graph["packages"]["example.test/lib"];
        assert_eq!(pkg["version"], "v1.0.0");
        assert_eq!(pkg["origin"], "local");
        assert_eq!(
            Path::new(pkg["source"].as_str().unwrap())
                .canonicalize()
                .unwrap(),
            root.join("lib/example.go")
        );
        let edge = &graph["packages"]["example.test/app"]["dependencies"][0];
        assert_eq!(edge["package"], "example.test/lib");
        assert_eq!(edge["requirement"], "v1.0.0");
    };
    assert_model(go::load(&root.join("app")).unwrap());
    assert_eq!(fs::read_to_string(&work).unwrap(), original);
    assert!(!root.join("go.work.sum").exists());
    fs::remove_file(work).unwrap();
    let manifest = root.join("app/go.mod");
    let mut single = fs::read_to_string(&manifest).unwrap();
    single.push_str("\nreplace example.test/lib => ../lib\n");
    fs::write(&manifest, &single).unwrap();
    assert_model(go::load(&root.join("app")).unwrap());
    assert_eq!(fs::read_to_string(manifest).unwrap(), single);
    assert!(!root.join("app/go.sum").exists());
}

#[test]
fn node_resolves_hoisted_and_nested_versions_from_each_consumer_offline() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let app = root.join("apps/site");
    let manifest = json!({"name":"fixture","workspaces":["apps/*"]});
    let site = json!({"name":"site","dependencies":{"helper":"1","badge":"2"}});
    let helper = json!({"name":"helper","version":"1.0.0","dependencies":{"badge":"1"},"peerDependencies":{"missing":"^3"},"peerDependenciesMeta":{"missing":{"optional":true}}});
    let nested = json!({"name":"badge","version":"1.0.1","main":"badge.cjs"});
    for (dir, metadata) in [
        (&root, manifest.clone()),
        (&app, site.clone()),
        (&root.join("node_modules/helper"), helper.clone()),
        (
            &root.join("node_modules/helper/node_modules/badge"),
            nested.clone(),
        ),
    ] {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("package.json"), metadata.to_string()).unwrap();
    }
    let source = root.join("node_modules/helper/node_modules/badge/badge.cjs");
    fs::write(&source, "module.exports = 1\n").unwrap();
    let lock = json!({"lockfileVersion":3,"packages":{"":manifest,"apps/site":site,
        "node_modules/site":{"link":true,"resolved":"apps/site"},
        "node_modules/helper":helper,"node_modules/badge":{"version":"2.0.0"},
        "node_modules/helper/node_modules/badge":{"version":"1.0.0"}}})
    .to_string();
    fs::write(root.join("package-lock.json"), &lock).unwrap();
    let graph = node::load(&app).unwrap();
    let packages = &graph["packages"];
    let edge = |owner: &serde_json::Value, alias: &str| {
        owner["dependencies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|edge| edge["alias"] == alias)
            .unwrap()
            .clone()
    };
    let site = &packages[app.to_str().unwrap()];
    let hoisted = &packages[edge(site, "badge")["package"].as_str().unwrap()];
    assert_eq!(hoisted["version"], "2.0.0");
    assert_eq!(hoisted["installed"], false);
    let helper = &packages[edge(site, "helper")["package"].as_str().unwrap()];
    let nested = &packages[edge(helper, "badge")["package"].as_str().unwrap()];
    assert_eq!(nested["version"], "1.0.0");
    assert_eq!(nested["installedVersion"], "1.0.1");
    assert_eq!(Path::new(nested["source"].as_str().unwrap()), source);
    let offset = nested["locked"]["character"].as_u64().unwrap() as usize;
    assert!(lock[offset..].starts_with("\"1.0.0\""));
    let missing = edge(helper, "missing");
    assert_eq!(missing["optional"], true);
    assert_eq!(missing["kind"], "peer");
    assert_eq!(
        fs::read_to_string(root.join("package-lock.json")).unwrap(),
        lock
    );
}

#[test]
fn opening_a_new_cargo_project_lists_declarations_without_writing_a_lockfile() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/lib.rs"), "").unwrap();
    fs::write(root.join("Cargo.toml"),"[package]\nname='fresh'\nversion='0.1.0'\nedition='2021'\n[dev-dependencies]\nprobe={package='unknown-package',version='7.0'}").unwrap();
    let model = cargo::load(root, "").unwrap();
    let member = model["members"][0].as_str().unwrap();
    let edge = &model["packages"][member]["dependencies"][0];
    assert_eq!(edge["alias"], "probe");
    assert_eq!(edge["kind"], "dev");
    assert_eq!(edge["requirement"], "^7.0");
    let package = &model["packages"][edge["package"].as_str().unwrap()];
    assert_eq!(package["name"], "unknown-package");
    assert_eq!(package["version"], "");
    assert!(!root.join("Cargo.lock").exists());
}

#[test]
fn an_installed_node_package_opens_its_consuming_workspace_member() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let member = root.join("apps/client");
    let dependency = member.join("node_modules/@scope/ui/node_modules/library");
    fs::create_dir_all(&dependency).unwrap();
    fs::write(member.join("package.json"), "{}").unwrap();
    assert_eq!(
        node::installed_owner(&dependency, root).as_deref(),
        Some(member.as_path())
    );
    assert_eq!(node::installed_owner(&member, root), None);
    assert_eq!(node::installed_owner(&dependency, &dependency), None);
}

#[test]
fn bun_lock_maps_each_workspace_import_to_its_version_without_an_installation() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::write(
        root.join("package.json"),
        r#"{"name":"root","workspaces":["apps/*"]}"#,
    )
    .unwrap();
    for (package, constraint) in [("one", "^1"), ("two", "^2")] {
        let path = root.join("apps").join(package);
        fs::create_dir_all(&path).unwrap();
        fs::write(
            path.join("package.json"),
            json!({"name":package,"dependencies":{"@acme/leaf":constraint}}).to_string(),
        )
        .unwrap();
    }
    let lock = r#"{
      "lockfileVersion": 2,
      "packages": {
        "one/@acme/leaf": /* 🌍 */ ["@acme/leaf@1.2.0", "", {}, "sha512-test"],
        "two/@acme/leaf": ["@acme/leaf@2.3.0", "", {}, "sha512-test"], // saved
      },
    }"#;
    fs::write(root.join("bun.lock"), lock).unwrap();
    let graph = node::load(&root.join("apps/one")).unwrap();
    for (name, version) in [("one", "1.2.0"), ("two", "2.3.0")] {
        let member = &graph["packages"][root.join("apps").join(name).to_str().unwrap()];
        let edge = &member["dependencies"][0];
        let package = &graph["packages"][edge["package"].as_str().unwrap()];
        assert_eq!(package["version"], version);
        assert_eq!(package["installed"], false);
        let pos = &package["locked"];
        let line = lock
            .lines()
            .nth(pos["line"].as_u64().unwrap() as usize)
            .unwrap();
        let column = pos["character"].as_u64().unwrap() as usize;
        assert_eq!(
            column,
            line[..line.find(&format!("\"@acme/leaf@{version}")).unwrap()]
                .encode_utf16()
                .count()
        );
    }
}

#[test]
fn external_yarn_pnp_maps_virtual_peer_instances_and_aliases_to_their_lock_entry() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::write(
        root.join("package.json"),
        r#"{"name":"root","dependencies":{"alias":"npm:leaf@^1"}}"#,
    )
    .unwrap();
    fs::write(root.join("yarn.lock"),"__metadata:\n  version: 8\n\"leaf@npm:^1\":\n  version: 1.2.0\n  resolution: \"leaf@npm:1.2.0\"\n").unwrap();
    let reference = "virtual:abc#npm:1.2.0";
    fs::write(root.join(".pnp.data.json"),json!({
        "dependencyTreeRoots":[{"name":"root","reference":"workspace:."}],
        "packageRegistryData":[["root",[["workspace:.",{"packageLocation":"./","packageDependencies":[["alias",["leaf",reference]],["root","workspace:."]]}]]],
        ["leaf",[[reference,{"packageLocation":"./.yarn/__virtual__/leaf-virtual/0/cache/leaf.zip/node_modules/leaf","packageDependencies":[["leaf",reference]]}]]]]
    }).to_string()).unwrap();
    let graph = node::load(&root).unwrap();
    let member = &graph["packages"][graph["members"][0].as_str().unwrap()];
    let edge = &member["dependencies"][0];
    assert_eq!(edge["alias"], "alias");
    assert_eq!(edge["requirement"], "npm:leaf@^1");
    let package = &graph["packages"][edge["package"].as_str().unwrap()];
    assert_eq!(package["name"], "leaf");
    assert_eq!(package["version"], "1.2.0");
    assert_eq!(package["installed"], false);
    assert_eq!(package["locked"]["line"], 2);
    assert!(package["source"].is_null());
}
