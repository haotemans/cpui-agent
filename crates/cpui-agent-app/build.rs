use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/windows.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    // Keep the icon alongside the resource script so both rc and windres can
    // resolve it without embedding absolute paths in the resource source.
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let numeric = concat!(
        env!("CARGO_PKG_VERSION_MAJOR"),
        ",",
        env!("CARGO_PKG_VERSION_MINOR"),
        ",",
        env!("CARGO_PKG_VERSION_PATCH"),
        ",0"
    );
    let script = include_str!("assets/windows.rc")
        .replace("@NUMERIC_VERSION@", numeric)
        .replace("@VERSION@", env!("CARGO_PKG_VERSION"));
    fs::write(out.join("yi.rc"), script).unwrap();
    fs::copy("assets/icon.ico", out.join("icon.ico")).unwrap();

    let target = env::var("TARGET").unwrap();
    let (mut command, object) = if target.ends_with("-msvc") {
        let mut rc =
            find_msvc_tools::find(&target, "rc.exe").unwrap_or_else(|| Command::new("rc.exe"));
        rc.args(["/nologo", "/fo", "yi.res", "yi.rc"]);
        (rc, "yi.res")
    } else {
        println!("cargo:rerun-if-env-changed=WINDRES");
        let mut windres = Command::new(env::var_os("WINDRES").unwrap_or_else(|| "windres".into()));
        windres.args([
            "--codepage=65001",
            "-O",
            "coff",
            "-i",
            "yi.rc",
            "-o",
            "yi.o",
        ]);
        (windres, "yi.o")
    };
    let status = command
        .current_dir(&out)
        .status()
        .expect("run the Windows resource compiler");
    assert!(
        status.success(),
        "Windows resource compilation failed: {status}"
    );
    println!("cargo:rustc-link-arg-bin=yi={}", out.join(object).display());
}
