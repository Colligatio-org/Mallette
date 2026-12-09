// 用 windres 把 mallette.rc 编成 COFF 目标文件，图标和版本信息靠它进 exe。
// 找不到 windres 就只给个警告，不中断编译。

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn find_windres() -> Option<PathBuf> {
    if let Some(p) = env::var_os("WINDRES").map(PathBuf::from) {
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(path) = env::var_os("PATH") {
        for dir in env::split_paths(&path) {
            let p = dir.join("windres.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    for guess in [
        r"C:\msys64\mingw64\bin\windres.exe",
        r"C:\msys64\ucrt64\bin\windres.exe",
        r"C:\mingw64\bin\windres.exe",
    ] {
        let p = PathBuf::from(guess);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=src/mallette.rc");
    println!("cargo:rerun-if-env-changed=WINDRES");

    if !env::var("TARGET").unwrap_or_default().contains("windows-gnu") {
        return;
    }

    let Some(windres) = find_windres() else {
        println!("cargo:warning=windres not found, no icon and version resource");
        return;
    };

    let obj = PathBuf::from(env::var("OUT_DIR").unwrap()).join("mallette_version.o");
    let st = Command::new(windres)
        .args(["-c", "65001", "-I", "src", "-O", "coff"])
        .arg("-o")
        .arg(&obj)
        .arg("src/mallette.rc")
        .status()
        .expect("windres");
    assert!(st.success(), "windres failed: {st}");

    println!("cargo:rustc-link-arg={}", obj.display());
}
