//! Embed VERSIONINFO in the Windows cdylib using the Windows SDK.
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn resource_compiler() -> PathBuf {
    for name in [
        "RC",
        "WindowsSdkVerBinPath",
        "WindowsSdkDir",
        "ProgramFiles(x86)",
    ] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    if let Some(rc) = env::var_os("RC") {
        return rc.into();
    }
    if let Some(bin) = env::var_os("WindowsSdkVerBinPath") {
        let path = PathBuf::from(bin).join("x64/rc.exe");
        if path.is_file() {
            return path;
        }
    }
    // A regular PowerShell session doesn't have the developer prompt's PATH.
    let sdk = env::var_os("WindowsSdkDir").map(PathBuf::from).or_else(|| {
        env::var_os("ProgramFiles(x86)").map(|path| PathBuf::from(path).join("Windows Kits/10"))
    });
    if let Some(sdk) = sdk {
        if let Ok(entries) = fs::read_dir(sdk.join("bin")) {
            if let Some(rc) = entries
                .flatten()
                .filter(|entry| entry.file_name().to_string_lossy().starts_with("10."))
                .map(|entry| entry.path().join("x64/rc.exe"))
                .filter(|path| path.is_file())
                .max()
            {
                return rc;
            }
        }
    }
    "rc.exe".into()
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=installer/version.rc");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }
    let version = env!("CARGO_PKG_VERSION");
    let (base, revision) = version.split_once("-rc.").unwrap_or((version, "0"));
    let file_version = format!("{base}.{revision}");
    assert!(
        file_version.split('.').count() == 4
            && file_version
                .split('.')
                .all(|part| part.parse::<u16>().is_ok()),
        "expected a Windows-compatible release or RC version, got {version}"
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let source = out.join("version.rc");
    let res = out.join("version.res");
    let rc = fs::read_to_string("installer/version.rc")
        .unwrap()
        .replace("@NUMERIC@", &file_version.replace('.', ","))
        .replace("@FILE@", &file_version)
        .replace("@VERSION@", version)
        .replace("@FLAGS@", if version == base { "0" } else { "2" });
    fs::write(&source, rc).unwrap();
    let status = Command::new(resource_compiler())
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg(&source)
        .status()
        .expect("install the Windows SDK or set RC to its rc.exe path");
    assert!(
        status.success(),
        "failed to compile the DLL version resource"
    );
    println!("cargo:rustc-link-arg-cdylib={}", res.display());
}
