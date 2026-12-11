use std::{env, path::PathBuf};

fn main() {
    // CoreSimulator's Security.framework reads simulated entitlements from
    // the executable. Signing the macOS-hosted process with iOS entitlements
    // instead can prevent the simulator from launching it.
    println!("cargo:rerun-if-changed=ios/Simulator.entitlements");
    let target = env::var("TARGET").expect("Cargo target");
    if target.ends_with("apple-ios-sim") || target == "x86_64-apple-ios" {
        let entitlement =
            PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo package directory"))
                .join("ios/Simulator.entitlements");
        for arg in [
            "-Xlinker",
            "-sectcreate",
            "-Xlinker",
            "__TEXT",
            "-Xlinker",
            "__entitlements",
            "-Xlinker",
        ] {
            println!("cargo:rustc-link-arg-bin=bruhs-mobile={arg}");
        }
        println!(
            "cargo:rustc-link-arg-bin=bruhs-mobile={}",
            entitlement.display()
        );
    }
}
