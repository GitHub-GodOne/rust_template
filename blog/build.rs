fn main() {
    println!("cargo:rerun-if-changed=front/dist");
    assert!(
        std::path::Path::new("front/dist/index.html").is_file(),
        "Build the blog UI first: npm --prefix blog/front ci && npm --prefix blog/front run build"
    );
}
