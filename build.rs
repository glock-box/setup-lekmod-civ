use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=windows/lekmod-setup.rc");
    println!("cargo:rerun-if-changed=windows/lekmod-setup.manifest");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let win_dir = manifest_dir.join("windows");
    let rc = win_dir.join("lekmod-setup.rc");
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "gnu" {
        // MinGW target: compile the resource with windres and link the object into the exe.
        let windres = env::var("WINDRES").unwrap_or_else(|_| {
            if cfg!(windows) {
                "windres".to_string()
            } else {
                "x86_64-w64-mingw32-windres".to_string()
            }
        });
        let obj = out_dir.join("lekmod-setup-manifest.o");
        let status = Command::new(&windres)
            .current_dir(&win_dir)
            .arg("-I")
            .arg(&win_dir)
            .args(["-O", "coff", "-i"])
            .arg(&rc)
            .arg("-o")
            .arg(&obj)
            .status()
            .unwrap_or_else(|e| panic!("failed to run {windres}: {e} (install mingw-w64)"));
        assert!(
            status.success(),
            "{windres} failed to compile the Windows manifest"
        );
        println!("cargo:rustc-link-arg-bins={}", obj.display());
    } else {
        // MSVC (e.g. GitHub Actions windows-latest): compile with rc.exe via embed-resource.
        let res = embed_resource::compile(&rc, embed_resource::NONE);
        if let Err(e) = res.manifest_optional() {
            panic!("failed to embed Windows manifest: {e}");
        }
    }
}
