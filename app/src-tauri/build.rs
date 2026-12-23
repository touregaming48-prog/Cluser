fn main() {
    #[cfg(target_os = "macos")]
    compile_macos_perception_helper();

    tauri_build::build()
}

#[cfg(target_os = "macos")]
fn compile_macos_perception_helper() {
    use std::path::PathBuf;
    use std::process::Command;

    println!("cargo:rerun-if-changed=native/macos_perception.swift");

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR set by cargo"));
    let out_bin = out_dir.join("noname-macos-perception");

    let status = Command::new("swiftc")
        .args([
            "-O",
            "native/macos_perception.swift",
            "-o",
            out_bin.to_str().expect("valid utf-8 out path"),
        ])
        .status();

    match status {
        Ok(s) if s.success() => {
            println!(
                "cargo:rustc-env=NONAME_MACOS_PERCEPTION_BIN={}",
                out_bin.display()
            );
        }
        Ok(s) => {
            println!(
                "cargo:warning=swiftc failed with status {s}; macOS perception will fall back to osascript"
            );
        }
        Err(e) => {
            println!(
                "cargo:warning=swiftc unavailable ({e}); macOS perception will fall back to osascript"
            );
        }
    }
}
