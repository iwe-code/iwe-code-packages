use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub(super) struct Fixture(pub(super) PathBuf);

impl Fixture {
    pub(super) fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "iwe-framework-test-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }
    pub(super) fn file(&self, path: &str, content: &str) -> PathBuf {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn follows_next_link_import_alias_and_route_groups() {
    let f = Fixture::new();
    let p = Project::new(Framework::Next, f.0.clone()).unwrap();
    let source =
        "import Go from 'next/link';\nexport default () => <Go href=\"/billing?tab=all\"/>;";
    let src = f.file("components/nav.tsx", source);
    let page = f.file("src/app/(private)/billing/page.tsx", "");
    let hits = p.definitions(&src, 1, 35).unwrap();
    assert_eq!(hits[0]["uri"], Url::from_file_path(page).unwrap().as_str());
    assert!(reference(Framework::Next, r#"<a href="/billing">"#, 10).is_none());
}

#[test]
fn uses_unsaved_django_route_and_namespace() {
    let f = Fixture::new();
    let mut p = Project::new(Framework::Django, f.0.clone()).unwrap();
    let src = f.file("views.py", "url = reverse('accounts:pay')");
    let target = f.file(
        "accounts/urls.py",
        "app_name = 'accounts'\nurlpatterns = [path('a/', view, name='old')]",
    );
    let replacement = "app_name = 'accounts'\nurlpatterns = [path('a/', view, name='pay')]";
    assert!(p.definitions(&src, 0, 20).unwrap().is_empty());
    p.update(target.clone(), replacement);
    let hits = p.definitions(&src, 0, 20).unwrap();
    assert_eq!(
        hits[0]["uri"],
        Url::from_file_path(target).unwrap().as_str()
    );
    assert_eq!(hits[0]["range"]["start"]["line"], 1);
}

#[test]
fn selects_laravel_view_and_named_route_declaration() {
    let f = Fixture::new();
    let p = Project::new(Framework::Laravel, f.0.clone()).unwrap();
    let src = f.file(
        "app/C.php",
        "<?php\nview('shop.details');\nroute('shop.show');",
    );
    let view = f.file("resources/views/shop/details.blade.php", "");
    let route = f.file(
        "routes/web.php",
        "<?php\n// ->name('shop.show')\nRoute::get('/', $fn)->name('shop.show');",
    );
    assert_eq!(
        p.definitions(&src, 1, 8).unwrap()[0]["uri"],
        Url::from_file_path(view).unwrap().as_str()
    );
    let hits = p.definitions(&src, 2, 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["uri"], Url::from_file_path(route).unwrap().as_str());
    assert_eq!(hits[0]["range"]["start"]["line"], 2);
}

#[test]
fn blade_directives_open_only_their_static_view_argument() {
    let f = Fixture::new();
    let project = Project::new(Framework::Laravel, f.0.clone()).unwrap();
    let target = f.file("resources/views/shared/card.blade.php", "");
    let uri = Url::from_file_path(target).unwrap();
    for (line, expected) in [
        ("@include('shared.card', ['theme' => 'dark'])", true),
        (r#"@extends( "shared.card" )"#, true),
        ("@@include('shared.card')", false),
        ("{{-- @include('shared.card') --}}", false),
        ("@verbatim @include('shared.card') @endverbatim", false),
        ("@include('shared.card' . $suffix)", false),
        ("@includeWhen($enabled, 'shared.card')", true),
        ("@includeUnless(check($a, $b), 'shared.card')", true),
        ("@includeWhen('shared.card', $dynamic)", false),
        ("@include('unknown', ['name' => 'shared.card'])", false),
    ] {
        let p = f.file("resources/views/page.blade.php", line);
        let hits = project
            .definitions(&p, 0, line.find("shared.card").unwrap() + 2)
            .unwrap_or_default();
        if expected {
            assert_eq!(hits.len(), 1, "{line}");
            assert_eq!(hits[0]["uri"], uri.as_str());
        } else {
            assert!(hits.is_empty(), "{line}");
        }
    }
}

#[test]
fn django_templates_and_utf16_offsets() {
    let f = Fixture::new();
    let p = Project::new(Framework::Django, f.0.clone()).unwrap();
    let src = f.file("views.py", "render(request, 'orders/list.html')");
    f.file("shop/templates/orders/list.html", "{{ value }}");
    assert_eq!(p.definitions(&src, 0, 19).unwrap().len(), 1);
    assert_eq!(byte_offset("🌳β", 0, 2), Some(4));
    assert_eq!(byte_offset("🌳β", 0, 1), None);
    assert!(!valid_relative("../outside"));
}

#[test]
fn next_ranks_literal_segments_and_preserves_equally_specific_targets() {
    let f = Fixture::new();
    let p = Project::new(Framework::Next, f.0.clone()).unwrap();
    for name in [
        "app/(public)/posts/[id]/page.tsx",
        "app/(other)/posts/[slug]/page.jsx",
        "app/(public)/posts/[id]/layout.tsx",
        "app/@modal/posts/[id]/page.tsx",
        "app/(.)posts/[id]/page.tsx",
        "app/_private/page.tsx",
        "src/app/ignored/page.tsx",
        "pages/posts/index.tsx",
        "pages/posts/new.tsx",
        "pages/posts/[...parts].tsx",
        "pages/docs/[[...path]].tsx",
        "pages/docs.tsx",
        "pages/_app.tsx",
        "pages/api/data.ts",
        "pages/definitions.d.ts",
    ] {
        f.file(name, "");
    }
    for (href, mut expected) in [
        ("/posts/new/?tab=all#comments", vec!["pages/posts/new.tsx"]),
        ("/posts", vec!["pages/posts/index.tsx"]),
        (
            "/posts/42",
            vec![
                "app/(other)/posts/[slug]/page.jsx",
                "app/(public)/posts/[id]/page.tsx",
            ],
        ),
        ("/posts/about/2026", vec!["pages/posts/[...parts].tsx"]),
        ("/posts/[id]", vec!["app/(public)/posts/[id]/page.tsx"]),
        ("/docs", vec!["pages/docs.tsx"]),
        ("/docs/intro", vec!["pages/docs/[[...path]].tsx"]),
        ("/api/data", vec![]),
        ("/_app", vec![]),
        ("/_private", vec![]),
        ("/ignored", vec![]),
        ("/definitions.d", vec![]),
    ] {
        let mut files: Vec<_> = next::pages(&p, href)
            .unwrap()
            .into_iter()
            .map(|file| {
                file.strip_prefix(&f.0)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        files.sort();
        expected.sort();
        assert_eq!(files, expected, "{href}");
    }
    assert!(next::pages(&p, "//external.com/home").is_none());
    assert!(next::pages(&p, "/../outside").is_none());
    assert!(next::pages(&p, "/a//b").is_none());
}

#[test]
fn next_reads_pages_under_src_and_declines_runtime_destinations() {
    let f = Fixture::new();
    let mut p = Project::new(Framework::Next, f.0.clone()).unwrap();
    let file = f.file("nav.tsx", "");
    let target = f.file("src/pages/catalog/[sku].tsx", "");
    let hrefs = [
        (r#"<Go href="/catalog/red"/>"#, true),
        (r#"<Go href={`/catalog/red`}/>"#, true),
        (
            r#"<Go href={{pathname: "/catalog/[sku]", query: {sku: "red"}}}/>"#,
            true,
        ),
        (r#"<Go href={'/catalog/red' + unknown}/>"#, false),
        (r#"<Go href={`/catalog/${sku}`}/>"#, false),
        (r#"<Go.Image href="/catalog/red"/>"#, false),
        (r#"<a href="/catalog/red"/>"#, false),
    ];
    for (jsx, works) in hrefs {
        let source = format!("import Go from 'next/link';\nconst link = {jsx};");
        p.update(file.clone(), &source);
        let found = p
            .definitions(
                &file,
                1,
                "const link = ".len() + jsx.find("catalog").unwrap() + 1,
            )
            .unwrap_or_default();
        if works {
            assert_eq!(found.len(), 1, "{jsx}");
            assert_eq!(
                found[0]["uri"],
                Url::from_file_path(&target).unwrap().as_str()
            );
        } else {
            assert!(found.is_empty(), "{jsx}");
        }
    }
    f.file("pages/root.tsx", "");
    assert!(next::pages(&p, "/catalog/red").unwrap().is_empty());
}

#[test]
fn nuxt_source_navigation_preserves_scopes_and_unsaved_exports() {
    let f = Fixture::new();
    let mut p = Project::new(Framework::Nuxt, f.0.clone()).unwrap();
    let file = f.file("app.vue", "");
    let composable = f.file("composables/useGreeting.ts", "export const stale = 0");
    let component = f.file("components/account/Card.vue", "");
    f.file(
        "composables/nested/skipped.ts",
        "export const useGreeting = () => 42;",
    );
    p.update(
        composable.clone(),
        "// 🌳\nexport function useGreeting() { return 42 }",
    );
    for (source, token, target) in [
        (
            "<script setup>useGreeting()</script>",
            "useGreeting",
            Some(&composable),
        ),
        (
            "<script setup>const useGreeting = factory(); useGreeting()</script>",
            "useGreeting()",
            None,
        ),
        (
            "<script setup>import { useGreeting } from './local'; useGreeting()</script>",
            "useGreeting()",
            None,
        ),
        (
            "<script setup>console.log('useGreeting()')</script>",
            "useGreeting",
            None,
        ),
        (
            "<template><account-card /></template>",
            "account-card",
            Some(&component),
        ),
        (
            "<script setup>import AccountCard from './other.vue'</script><template><AccountCard/></template>",
            "<AccountCard",
            None,
        ),
        ("<!-- <account-card /> -->", "account-card", None),
    ] {
        p.update(file.clone(), source);
        let hits = p
            .definitions(&file, 0, source.find(token).unwrap() + 1)
            .unwrap_or_default();
        assert_eq!(hits.len(), usize::from(target.is_some()), "{source}");
        if let Some(target) = target {
            assert_eq!(
                hits[0]["uri"],
                Url::from_file_path(target).unwrap().as_str()
            );
            if target == &composable {
                assert_eq!(hits[0]["range"]["start"], json!({"line":1,"character":16}));
            }
        }
    }
    let generic = f.file("plugin.ts", "const values = useGreeting() as Array<string>");
    assert_eq!(
        p.definitions(&generic, 0, 17).unwrap()[0]["range"]["start"]["line"],
        1
    );
}

#[test]
fn nuxt_reads_generated_locations_for_custom_directories() {
    let f = Fixture::new();
    let p = Project::new(Framework::Nuxt, f.0.clone()).unwrap();
    let file = f.file(
        "app.vue",
        "<script setup>usePricing()</script>\n<template><LazyRateCard/></template>",
    );
    let rate = f.file("features/rate.ts", "export const usePricing = () => 20;");
    let card = f.file("features/ui/RateCard.vue", "");
    assert!(p.definitions(&file, 0, 18).unwrap_or_default().is_empty());
    f.file(
        ".nuxt/imports.d.ts",
        "export { usePricing } from '../features/rate';",
    );
    f.file(".nuxt/components.d.ts","export const LazyRateCard: LazyComponent<typeof import(\"../features/ui/RateCard.vue\")['default']>");
    assert_eq!(
        p.definitions(&file, 0, 18).unwrap()[0]["uri"],
        Url::from_file_path(rate).unwrap().as_str()
    );
    assert_eq!(
        p.definitions(&file, 1, 15).unwrap()[0]["uri"],
        Url::from_file_path(card).unwrap().as_str()
    );
}

#[test]
fn nuxt_and_sveltekit_resolve_literal_urls_and_decline_bound_destinations() {
    let f = Fixture::new();
    for (framework, source, attribute, page, dynamic) in [
        (
            Framework::Nuxt,
            "app.vue",
            "<NuxtLink to=",
            "app/pages/posts/edit.vue",
            "app/pages/posts/[id].vue",
        ),
        (
            Framework::SvelteKit,
            "src/routes/+page.svelte",
            "<a href=",
            "src/routes/(group)/posts/edit/+page.svelte",
            "src/routes/(group)/posts/[id]/+page.svelte",
        ),
    ] {
        let mut p = Project::new(framework, f.0.clone()).unwrap();
        let src = f.file(source, "");
        let exact = f.file(page, "");
        let param = f.file(dynamic, "");
        for (link, target) in [
            ("/posts/edit#top", Some(&exact)),
            ("/posts/42?x=y", Some(&param)),
            ("//host/posts/edit", None),
            ("/posts/{id}", None),
            ("/../posts/edit", None),
        ] {
            let text = format!("{attribute}\"{link}\"/>");
            p.update(src.clone(), &text);
            let hits = p
                .definitions(&src, 0, attribute.len() + 2)
                .unwrap_or_default();
            assert_eq!(hits.len(), usize::from(target.is_some()), "{link}");
            if let Some(target) = target {
                assert_eq!(
                    hits[0]["uri"],
                    Url::from_file_path(target).unwrap().as_str()
                );
            }
        }
    }
}

#[test]
fn less_follows_reachable_exports_and_uses_open_buffers() {
    let f = Fixture::new();
    let mut project = Project::new(Framework::Less, f.0.clone()).unwrap();
    let card = f.file("src/card.less", "@import (reference) '../theme';\n.card { .ring(@brand); color: @brand; content: '@brand'; }");
    let theme = f.file("theme.less", "@import 'tokens';");
    let tokens = f.file(
        "tokens.less",
        "@import 'theme';\n@old: red;\n.ring(@x) { outline-color: @x; }",
    );
    f.file("isolated.less", "@brand: red;\n.ring(@x) {}");
    assert_eq!(
        project.definitions(&card, 0, 25).unwrap()[0]["uri"],
        Url::from_file_path(theme).unwrap().as_str()
    );
    assert!(project.definitions(&card, 1, 17).unwrap().is_empty());
    project.update(
        tokens.clone(),
        "@import 'theme';\n/* 🌳 */ @brand: red;\n.ring(@x) { outline-color: @x; }",
    );
    for (col, line, start) in [(10, 2, 0), (17, 1, 9), (32, 1, 9)] {
        let locations = project.definitions(&card, 1, col).unwrap();
        assert_eq!(locations.len(), 1);
        assert_eq!(
            locations[0]["uri"],
            Url::from_file_path(&tokens).unwrap().as_str()
        );
        assert_eq!(
            locations[0]["range"]["start"],
            json!({"line": line, "character": start})
        );
    }
    assert!(project.definitions(&card, 1, 51).is_none());
    let media = f.file(
        "media.less",
        "@import 'theme'; @media (min-width: 1px) { .x { color: @brand; } }",
    );
    assert!(project.definitions(&media, 0, 19).is_none());
}

#[test]
fn optional_framework_routes_remain_specific_and_decline_unresolved_matchers() {
    let f = Fixture::new();
    let p = Project::new(Framework::SvelteKit, f.0.clone()).unwrap();
    let exact = f.file("src/routes/shop/+page.svelte", "");
    let optional = f.file("src/routes/[[locale]]/shop/+page.svelte", "");
    f.file("src/routes/[slug=integer]/+page.svelte", "");
    f.file("src/routes/[first]-[last]/+page.svelte", "");
    let src = f.file(
        "src/routes/+page.svelte",
        "<a href='/shop'>Shop</a>\n<a href='/en/shop'>English</a>\n<a href='/invalid'>Unknown</a>",
    );
    for (line, expected) in [(0, Some(&exact)), (1, Some(&optional)), (2, None)] {
        let hits = p.definitions(&src, line, 11).unwrap();
        assert_eq!(hits.len(), usize::from(expected.is_some()));
        if let Some(file) = expected {
            assert_eq!(hits[0]["uri"], Url::from_file_path(file).unwrap().as_str());
        }
    }
}

#[test]
fn project_configuration_constrains_the_directory_for_static_routes() {
    let f = Fixture::new();
    for (framework, path, attr, config, settings, expected, decoy) in [
        (
            Framework::Nuxt,
            "app.vue",
            "<NuxtLink to=",
            "nuxt.config.ts",
            "export default defineNuxtConfig({ srcDir: './client/' })",
            "client/pages/help.vue",
            "pages/help.vue",
        ),
        (
            Framework::SvelteKit,
            "src/routes/+page.svelte",
            "<a href=",
            "svelte.config.js",
            "export default { kit: { files: { routes: 'pages' } }, extra: { routes: 'ignored' } }",
            "pages/help/+page.svelte",
            "src/routes/help/+page.svelte",
        ),
    ] {
        let mut p = Project::new(framework, f.0.clone()).unwrap();
        let src = f.file(path, &format!("{attr}\"/help\"/>"));
        let config = f.file(config, settings);
        let target = f.file(expected, "");
        f.file(decoy, "");
        let found = p.definitions(&src, 0, attr.len() + 2).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0]["uri"],
            Url::from_file_path(target).unwrap().as_str()
        );
        let dynamic = settings
            .replace("'./client/'", "computeDirectory()")
            .replace("'pages'", "computeDirectory()");
        p.update(config, dynamic.as_str());
        assert!(
            p.definitions(&src, 0, attr.len() + 2)
                .unwrap_or_default()
                .is_empty()
        );
    }
}
