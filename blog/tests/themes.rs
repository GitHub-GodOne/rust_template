use std::{collections::BTreeSet, fs, path::Path};

#[test]
fn every_selectable_theme_has_a_react_layout() {
    let modules: BTreeSet<_> =
        fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("front/src/themes"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "tsx"))
            .map(|path| path.file_stem().unwrap().to_str().unwrap().to_lowercase())
            .collect();

    let manifest = timefold_blog::themes();
    let options: BTreeSet<String> = manifest.iter().map(|theme| theme.id.clone()).collect();

    assert!(options.contains("journal"), "the default layout must exist");
    assert_eq!(options.len(), manifest.len(), "theme IDs must be unique");
    assert_eq!(
        options, modules,
        "the admin catalog and public layouts must match"
    );
}
