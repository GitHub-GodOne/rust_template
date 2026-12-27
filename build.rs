#[path = "build_support/claurst.rs"]
mod claurst;

fn main() {
    native_window();
    claurst::embed();

    // include_dir! embeds these assets; Cargo must rebuild when they change.
    println!("cargo:rerun-if-changed=frontend/dist");
    println!("cargo:rerun-if-changed=frontend/journal/dist");
    assert!(std::path::Path::new("frontend/journal/dist/index.html").is_file(),
        "Build reader assets: npm --prefix frontend/journal ci && npm --prefix frontend/journal run build");
    println!("cargo:rerun-if-changed=src/fixtures");
    let manifest =
        std::env::var("CARGO_MANIFEST_DIR").expect("Cargo provides the manifest directory");
    assert!(
        std::path::Path::new(&manifest)
            .join("frontend/dist/index.html")
            .is_file(),
        "Build frontend assets before Rust: npm --prefix frontend run build"
    );
}

fn native_window() {
    let dir = "src/services/remote_browser/native";
    println!("cargo:rerun-if-changed={dir}");
    let mut build = cc::Build::new();
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("windows") => {
            build
                .cpp(true)
                .file(format!("{dir}/windows.cpp"))
                .compile("browser_window");
            for lib in ["gdiplus", "ole32", "user32", "gdi32"] {
                println!("cargo:rustc-link-lib={lib}");
            }
        }
        Ok("macos") => {
            build
                .file(format!("{dir}/macos.m"))
                .flag("-fobjc-arc")
                .flag("-fblocks")
                .compile("browser_window");
            for name in [
                "Foundation",
                "ApplicationServices",
                "ScreenCaptureKit",
                "ImageIO",
                "CoreMedia",
            ] {
                println!("cargo:rustc-link-lib=framework={name}");
            }
            println!("cargo:rustc-link-lib=objc");
        }
        _ => {}
    }
}
