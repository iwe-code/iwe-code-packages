use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "iwe-framework-test-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }
    fn file(&self, path: &str, content: &str) -> PathBuf {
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
