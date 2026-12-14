use std::{collections::BTreeSet, fs, path::Path};

#[test]
fn every_selectable_theme_has_a_react_layout() {
    let modules: BTreeSet<_> =
        fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("frontend/journal/src/themes"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "tsx"))
            .map(|path| path.file_stem().unwrap().to_str().unwrap().to_lowercase())
            .collect();

    let manifest = gpt_images::journal::themes();
    let options: BTreeSet<String> = manifest.iter().map(|theme| theme.id.clone()).collect();

    assert!(options.contains("journal"), "the default layout must exist");
    assert_eq!(options.len(), manifest.len(), "theme IDs must be unique");
    assert_eq!(
        options, modules,
        "the admin catalog and public layouts must match"
    );
}

#[test]
fn openapi_distinguishes_admin_and_public_blog_origins() {
    use gpt_images::openapi::ApiDoc;
    use utoipa::OpenApi;

    // Use the same stack budget as the docs controller for the complete application schema.
    let spec = std::thread::Builder::new()
        .stack_size(128 * 1024 * 1024)
        .spawn(|| serde_json::to_value(ApiDoc::openapi()).unwrap())
        .unwrap()
        .join()
        .unwrap();
    let paths = &spec["paths"];
    assert_eq!(
        spec["components"]["securitySchemes"]["bearer_auth"]["scheme"],
        "bearer"
    );
    for (path, method) in [
        ("/api/admin/blog-sites", "get"),
        ("/api/admin/blog-sites", "post"),
        ("/api/admin/blog-sites/{id}", "put"),
        ("/api/admin/blog-sites/{id}", "delete"),
    ] {
        let operation = &paths[path][method];
        assert_eq!(operation["tags"][0], "admin-content");
        assert!(operation["security"][0]["bearer_auth"].is_array());
    }
    for (path, methods) in paths.as_object().unwrap() {
        if path.starts_with("/api/admin/content-")
            || path.starts_with("/api/admin/blog-appearance")
            || path.starts_with("/api/admin/blog-comments")
        {
            for (method, op) in methods.as_object().unwrap() {
                if op["tags"][0] == "admin-content" {
                    assert!(
                        op["parameters"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|p| p["in"] == "query" && p["name"] == "site_id"),
                        "{method} {path}"
                    );
                }
            }
        }
    }
    for path in [
        "/api/site",
        "/api/journal",
        "/api/archive",
        "/api/articles/{slug}",
        "/api/articles/{slug}/comments",
        "/feed.xml",
        "/robots.txt",
        "/sitemap.xml",
    ] {
        let method = if path.ends_with("/comments") {
            "post"
        } else {
            "get"
        };
        let op = &paths[path][method];
        assert_eq!(op["tags"][0], "blog-public");
        assert_eq!(op["servers"][0]["url"], "{blogOrigin}");
        assert!(op["security"].is_null());
    }
}
