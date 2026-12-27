//! Build the upstream workspace independently. It uses its own Cargo.lock,
//! SQLite, TLS and compiler versions. Never link those into the server process.
use flate2::{write::GzEncoder, Compression};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
};

pub fn embed() {
    println!("cargo:rerun-if-env-changed=CLAURST_BIN");
    println!("cargo:rerun-if-env-changed=CLAURST_TOOLCHAIN");
    println!("cargo:rerun-if-changed=build_support/claurst.rs");
    let binary = env::var_os("CLAURST_BIN").map_or_else(build, PathBuf::from);
    assert!(
        binary.is_file(),
        "Claurst executable missing: {}",
        binary.display()
    );
    println!("cargo:rerun-if-changed={}", binary.display());
    let output =
        PathBuf::from(env::var_os("OUT_DIR").expect("cargo output directory")).join("claurst.gz");
    let mut input = fs::File::open(&binary).expect("open the Claurst executable");
    let mut gzip = GzEncoder::new(
        fs::File::create(output).expect("create embedded engine"),
        Compression::fast(),
    );
    io::copy(&mut input, &mut gzip).expect("compress Claurst");
    gzip.finish().expect("finish Claurst bundle");
}

fn build() -> PathBuf {
    let workspace = Path::new("claurst/src-rust");
    for path in ["Cargo.toml", "Cargo.lock", "crates"] {
        println!("cargo:rerun-if-changed={}", workspace.join(path).display());
    }
    assert!(
        workspace.join("Cargo.toml").is_file(),
        "Check out claurst/src-rust or set CLAURST_BIN to the target-specific Claurst executable"
    );
    let host = env::var("HOST").expect("cargo host");
    let target = env::var("TARGET").expect("cargo target");
    let mut output = env::current_dir()
        .expect("workspace path")
        .join("target/claurst-engine");
    let toolchain = env::var("CLAURST_TOOLCHAIN").ok().or_else(|| {
        // This application's original toolchain predates Claurst's MSRV.
        let version = Command::new(env::var_os("RUSTC")?)
            .arg("--version")
            .output()
            .ok()?;
        let minor = std::str::from_utf8(&version.stdout)
            .ok()?
            .split('.')
            .nth(1)?
            .parse::<u32>()
            .ok()?;
        (minor < 90).then(|| "1.95.0".to_owned())
    });
    let mut cmd = if let Some(tc) = toolchain {
        let mut cmd = Command::new("rustup");
        cmd.args(["run", &tc, "cargo"])
            .env_remove("RUSTC")
            .env_remove("RUSTDOC");
        cmd
    } else {
        Command::new(env::var_os("CARGO").expect("cargo executable"))
    };
    cmd.args([
        "build",
        "--locked",
        "--manifest-path",
        "claurst/src-rust/Cargo.toml",
        "-p",
        "claurst",
    ])
    .env("CARGO_TARGET_DIR", &output)
    .env("CARGO_PROFILE_DEV_DEBUG", "0")
    .env_remove("CARGO_ENCODED_RUSTFLAGS")
    .env_remove("CARGO_MAKEFLAGS")
    .env_remove("MAKEFLAGS")
    .env_remove("RUSTC_WORKSPACE_WRAPPER");
    if host != target {
        cmd.args(["--target", &target]);
        output.push(&target);
    }
    if env::var("PROFILE").as_deref() == Ok("release") {
        cmd.arg("--release");
        output.push("release");
    } else {
        output.push("debug");
    }
    let binary = output.join(if target.contains("windows") {
        "claurst.exe"
    } else {
        "claurst"
    });
    // Avoid a nested Cargo invocation for editor checks and front-end-only builds.
    if let Ok(built) = fs::metadata(&binary).and_then(|m| m.modified()) {
        if ["Cargo.lock", "Cargo.toml", "crates"]
            .iter()
            .all(|path| fresh(&workspace.join(path), built))
        {
            return binary;
        }
    }
    let status = cmd.status().expect("start Claurst compiler");
    assert!(
        status.success(),
        "Claurst build failed. Use Rust 1.95.0 or set CLAURST_BIN."
    );
    binary
}

fn fresh(path: &Path, built: std::time::SystemTime) -> bool {
    if path.is_dir() {
        return fs::read_dir(path).is_ok_and(|mut entries| {
            entries.all(|item| item.is_ok_and(|item| fresh(&item.path(), built)))
        });
    }
    fs::metadata(path)
        .and_then(|m| m.modified())
        .is_ok_and(|modified| modified <= built)
}
