fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        use std::{path::PathBuf, process::Command};
        println!("cargo:rerun-if-changed=src/macos_ui.m");
        println!("cargo:rerun-if-changed=macos-version.txt");
        println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");
        let v=std::fs::read_to_string("macos-version.txt").expect("macOS version");
        println!("cargo:rustc-env=PSX_MACOS_VERSION={}",v.trim());
        assert_eq!(std::env::var("CARGO_CFG_TARGET_ARCH").unwrap(),"aarch64","macOS beta is ARM64 only");
        let out=PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let obj=out.join("macos_ui.o"); let lib=out.join("libpsx_macos_ui.a");
        let target=format!("arm64-apple-macos{}",std::env::var("MACOSX_DEPLOYMENT_TARGET").unwrap_or_else(|_|"13.0".into()));
        assert!(Command::new("xcrun").args(["--sdk","macosx","clang","-target",&target,"-fobjc-arc","-fmodules","-O2","-c","src/macos_ui.m","-o"]).arg(&obj).status().expect("clang").success(),"AppKit compilation failed");
        assert!(Command::new("xcrun").args(["--sdk","macosx","ar","rcs"]).arg(&lib).arg(&obj).status().expect("ar").success(),"AppKit archive failed");
        println!("cargo:rustc-link-search=native={}",out.display());
        println!("cargo:rustc-link-lib=static=psx_macos_ui");
        println!("cargo:rustc-link-lib=framework=AppKit");
        println!("cargo:rustc-link-lib=framework=Foundation");
    }
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=psx.ico");
        let icon = "psx.ico";
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon(icon);
        resource.compile().expect("Could not embed PSX icon");
    }
}
