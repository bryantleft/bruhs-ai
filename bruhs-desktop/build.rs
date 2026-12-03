include!("../bruhs-core/build_info.rs");

fn main() {
    emit_build_info();
    let target_os = std::env::var("CARGO_CFG_TARGET_OS");
    if target_os.as_deref() == Ok("windows") {
        embed_windows_icon();
    }
    if target_os.as_deref() == Ok("macos") {
        embed_macos_info_plist();
        println!("cargo:rerun-if-changed=src/snapshot_text.m");
        println!("cargo:rerun-if-changed=src/snapshot_shortcut.m");
        println!("cargo:rustc-link-lib=framework=Carbon");
        println!("cargo:rerun-if-changed=src/snapshot_window.m");
        println!("cargo:rustc-link-lib=framework=ApplicationServices");
        println!("cargo:rustc-link-lib=framework=QuartzCore");
        cc::Build::new()
            .file("src/snapshot_window.m")
            .file("src/snapshot_text.m")
            .file("src/snapshot_shortcut.m")
            .flag("-fobjc-arc")
            .compile("snapshot_text");
        println!("cargo:rustc-link-lib=framework=Vision");
        println!("cargo:rustc-link-lib=framework=Foundation");
    }
}

fn embed_windows_icon() {
    let resource_dir = "../packaging/windows";
    let rc = format!("{resource_dir}/bruhs.rc");
    println!("cargo:rerun-if-changed={rc}");
    println!("cargo:rerun-if-changed={resource_dir}/AppIcon.ico");
    embed_resource::compile_for(
        rc,
        ["bruhs-desktop"],
        embed_resource::ParamsIncludeDirs([resource_dir]),
    )
    .manifest_required()
    .expect("embed the Bruhs Windows icon");
}

fn embed_macos_info_plist() {
    // `cargo run` has no app bundle. Give the binary the same microphone
    // usage description as the packaged app before it requests access.
    println!("cargo:rerun-if-changed=../packaging/macos/Info.plist.in");
    let version = std::env::var("CARGO_PKG_VERSION").expect("package version");
    let plist = include_str!("../packaging/macos/Info.plist.in")
        .replace("@MARKETING_VERSION@", &version)
        .replace("@VERSION@", &version)
        .replace("@BUILD@", "1");
    let path = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("build output dir"))
        .join("Info.plist");
    std::fs::write(&path, plist).expect("write embedded Info.plist");
    println!(
        "cargo:rustc-link-arg-bin=bruhs-desktop=-Wl,-sectcreate,__TEXT,__info_plist,{}",
        path.display()
    );
}
