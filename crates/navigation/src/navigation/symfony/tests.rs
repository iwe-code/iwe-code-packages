use super::*;
use crate::navigation::{Framework, tests::Fixture};
use url::Url;

#[test]
fn twig_links_respect_expression_roles_and_skip_dynamic_names() {
    for (source, expected) in [
        (
            "{% extends 'a.twig' %}",
            Some(Reference::Template("a.twig")),
        ),
        (
            "{% include 'a.twig' with {'key': true} %}",
            Some(Reference::Template("a.twig")),
        ),
        (
            "{{ include('a.twig', {'x': 1}) }}",
            Some(Reference::Template("a.twig")),
        ),
        (
            "{% from 'a.twig' import title %}",
            Some(Reference::Template("a.twig")),
        ),
        (
            "{% embed 'a.twig' %}{% endembed %}",
            Some(Reference::Template("a.twig")),
        ),
        (
            "{% import 'a.twig' as card %}",
            Some(Reference::Template("a.twig")),
        ),
        ("{% use 'a.twig' %}", Some(Reference::Template("a.twig"))),
        ("{{ path('a.twig') }}", Some(Reference::Route("a.twig"))),
        ("{# {% include 'a.twig' %} #}", None),
        (
            "{% verbatim %}{% include 'a.twig' %}{% endverbatim %}",
            None,
        ),
        ("{{ helper.include('a.twig') }}", None),
        ("{% include 'a.twig' ~ suffix %}", None),
        ("{{ include('other', {'key': 'a.twig'}) }}", None),
        ("{% include \"a.twig#{suffix}\" %}", None),
    ] {
        assert_eq!(
            twig(source, source.find("a.twig").unwrap() + 1),
            expected,
            "{source}"
        );
    }
}

#[test]
fn php_uses_static_arguments_on_framework_calls() {
    for (expr, expected) in [
        (
            "$this->render('card', [])",
            Some(Reference::Template("card")),
        ),
        (
            "$this->render(parameters: [], view: 'card')",
            Some(Reference::Template("card")),
        ),
        (
            "$this->container->get('card')",
            Some(Reference::Service("card")),
        ),
        (
            "#[Autowire(service: 'card')] $x",
            Some(Reference::Service("card")),
        ),
        (
            "$this->redirectToRoute('card')",
            Some(Reference::Route("card")),
        ),
        ("$request->get('card')", None),
        ("$this->render('card' . $other)", None),
        ("$container->get(\"card$id\")", None),
        ("$this->render('layout', ['id' => 'card'])", None),
        ("// $this->render('card')", None),
    ] {
        let source = format!(
            "<?php use Symfony\\Component\\DependencyInjection\\Attribute\\Autowire; class C extends \\Symfony\\Bundle\\FrameworkBundle\\Controller\\AbstractController {{public function page(\\Psr\\Container\\ContainerInterface $container, {}) {{ {}; }} }}",
            if expr.starts_with('#') { expr } else { "" },
            if expr.starts_with('#') { "" } else { expr }
        );
        assert_eq!(
            php(&source, source.find("card").unwrap() + 1),
            expected,
            "{expr}"
        );
    }
}

#[test]
fn follows_configured_template_order_and_exact_service_position() {
    let f = Fixture::new();
    let mut project = Project::new(Framework::Symfony, f.0.clone()).unwrap();
    let src = f.file("Controller.php", "<?php function run(\\Psr\\Container\\ContainerInterface $box) {\n $box->get('shop.badge'); }");
    let services = f.file(
        "config/services.yaml",
        "imports:\n  - { resource: services/shop.yaml }\nparameters:\n  shop.badge: ignored\n",
    );
    let imported = f.file(
        "config/services/shop.yaml",
        "services:\n  'shop.badge': { class: Badge }\n",
    );
    let hits = project.definitions(&src, 1, 15).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(
        hits[0]["uri"],
        Url::from_file_path(&imported).unwrap().as_str()
    );
    assert_eq!(
        hits[0]["range"]["start"],
        serde_json::json!({"line":1,"character":3})
    );
    project.update(services.clone(), "services:\n  shop.badge: '@other'\n");
    assert_eq!(
        project.definitions(&src, 1, 15).unwrap()[0]["uri"],
        Url::from_file_path(&services).unwrap().as_str()
    );

    let cfg = f.file("config/packages/twig.yaml", "twig:\n  default_path: '%kernel.project_dir%/custom'\n  paths:\n    '%kernel.project_dir%/z-first': Design\n    'a-second': Design\n");
    f.file("z-first/card.twig", "first");
    f.file("a-second/card.twig", "second");
    f.file("custom/card.twig", "default");
    let page = f.file(
        "custom/home.twig",
        "{% include '@Design/card.twig' %}\n{% extends 'card.twig' %}",
    );
    assert_eq!(
        project.definitions(&page, 0, 18).unwrap()[0]["uri"],
        Url::from_file_path(f.0.join("z-first/card.twig"))
            .unwrap()
            .as_str()
    );
    assert_eq!(
        project.definitions(&page, 1, 14).unwrap()[0]["uri"],
        Url::from_file_path(f.0.join("custom/card.twig"))
            .unwrap()
            .as_str()
    );
    project.update(cfg, "twig: {paths: {'a-second': Design}}");
    assert_eq!(
        project.definitions(&page, 0, 18).unwrap()[0]["uri"],
        Url::from_file_path(f.0.join("a-second/card.twig"))
            .unwrap()
            .as_str()
    );
    project.update(page.clone(), "{% include '../config/services.yaml' %}");
    assert!(project.definitions(&page, 0, 18).unwrap().is_empty());
}

#[test]
fn php_resolves_aliases_and_checks_receiver_types() {
    for (source, expected) in [
        (
            r"<?php use Twig\Environment as View; function show(View $templates){ $templates->render('badge'); }",
            Some(Reference::Template("badge")),
        ),
        (
            r"<?php class C {function __construct(private \Twig\Environment $views){} function show(){ $this->views->render('badge'); }}",
            Some(Reference::Template("badge")),
        ),
        (
            r"<?php use Symfony\Component\DependencyInjection\Attribute\{Autowire as Inject}; function sample(#[Inject(service:'badge')] $x) {}",
            Some(Reference::Service("badge")),
        ),
        (
            r"<?php namespace Other; #[Autowire(service:'badge')] class Wrong {}",
            None,
        ),
        (
            r"<?php class Page { function run(){ $this->render('badge'); }}",
            None,
        ),
        (
            r"<?php function show(Other $twig){ $twig->render('badge'); }",
            None,
        ),
    ] {
        assert_eq!(
            php(source, source.find("badge").unwrap() + 2),
            expected,
            "{source}"
        );
    }
}

#[test]
fn attribute_routes_apply_import_and_class_prefixes_and_use_the_method_name_span() {
    let f = Fixture::new();
    let project = Project::new(Framework::Symfony, f.0.clone()).unwrap();
    f.file(
        "config/routes.yaml",
        "attributes:\n  resource: ../controllers/\n  type: attribute\n  name_prefix: app_\n",
    );
    let controller = f.file(
        "controllers/Shop.php",
        r"<?php
namespace App;
use Symfony\Component\Routing\Attribute\Route as Page;
#[Page(name: 'shop_')]
final class Shop {
    #[Page('/offers', name: 'offers')]
    public function show() {}
    #[\Other\Route('/wrong', name: 'wrong')]
    public function other() {}
}",
    );
    for (id, present) in [
        ("app_shop_offers", true),
        ("shop_offers", false),
        ("app_offers", false),
        ("app_shop_wrong", false),
    ] {
        let found = config::definition(&project, id, true);
        if present {
            assert_eq!(found, Some((controller.clone(), 5, 29)));
        } else {
            assert!(found.is_none(), "{id}");
        }
    }
}
