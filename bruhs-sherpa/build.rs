//! Fetches the pinned sherpa-onnx prebuilt on macOS, verifies it and links
//! it. The policy (what is pinned, where it is cached, how to override it)
//! is documented in `src/lib.rs`; this file only carries it out.

use std::env;
use std::error::Error;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

type BuildResult<T = ()> = Result<T, Box<dyn Error>>;

/// The sherpa-onnx release sherpa-rs 0.6.8 linked, so embeddings stay
/// bit-identical. Bumping it means bumping all four constants below and
/// rerunning `scripts/speaker-embedding-parity.sh`.
const VERSION: &str = "1.12.9";
/// The universal2 (arm64 + x86_64) shared-library build: the same archive
/// sherpa-rs-sys picked for `aarch64-apple-darwin` and `x86_64-apple-darwin`.
const ARCHIVE_STEM: &str = "sherpa-onnx-v1.12.9-osx-universal2-shared";
const URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.12.9/sherpa-onnx-v1.12.9-osx-universal2-shared.tar.bz2";
/// SHA-256 of the archive at [`URL`]; matches sherpa-rs-sys 0.6.8's
/// `checksum.txt` entry for the same file.
const SHA256: &str = "e3f3596b84c65eef8939a8a45ced3d7c4ed857455ba5ae1148ce7a1c93ff9a3c";

/// The C API library, and the ONNX Runtime it loads. Both are linked by
/// name so the binary records both as `@rpath` loads, which is what
/// `scripts/bundle-macos.sh` reads to decide what to ship.
const C_API_LIB: &str = "libsherpa-onnx-c-api.dylib";
const ONNXRUNTIME_LIB: &str = "libonnxruntime.1.17.1.dylib";
const RUNTIME_LIBS: [&str; 2] = [C_API_LIB, ONNXRUNTIME_LIB];

/// A directory holding [`RUNTIME_LIBS`] (and, optionally, `../include`) to
/// use instead of downloading. Nothing is verified: whoever sets it vouches
/// for the libraries.
const ENV_LIB_DIR: &str = "BRUHS_SHERPA_LIB_DIR";
/// Where verified archives are kept between builds and checkouts.
const ENV_CACHE_DIR: &str = "BRUHS_SHERPA_CACHE_DIR";

fn main() -> BuildResult {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed={ENV_LIB_DIR}");
    println!("cargo::rerun-if-env-changed={ENV_CACHE_DIR}");
    println!("cargo::rerun-if-env-changed=HOME");
    println!("cargo::rustc-env=BRUHS_SHERPA_ONNX_VERSION={VERSION}");
    if env::var("CARGO_CFG_TARGET_OS")? != "macos" {
        return Ok(());
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR")?);
    let (source, include_dir) = match env::var_os(ENV_LIB_DIR) {
        Some(dir) => provisioned(Path::new(&dir))?,
        None => downloaded(&out_dir)?,
    };

    // Link from a directory inside OUT_DIR even when the libraries come from
    // elsewhere: Cargo puts link-search paths inside the target directory on
    // the dynamic-library path of `cargo run` and `cargo test`, so binaries
    // find the libraries without an rpath.
    let link_dir = out_dir.join("lib");
    fs::create_dir_all(&link_dir)?;
    // `scripts/bundle-macos.sh` ships the libraries from `target/release`,
    // next to the binaries, as sherpa-rs-sys left them.
    let destinations = std::iter::once(link_dir.clone()).chain(profile_dir(&out_dir));
    for dir in destinations {
        for name in RUNTIME_LIBS {
            let to = dir.join(name);
            install(&source.join(name), &to)?;
            // Rerun when a copy goes missing (a partly restored or pruned
            // target directory) rather than fail to link or bundle.
            println!("cargo::rerun-if-changed={}", to.display());
        }
    }

    println!("cargo::rustc-link-search=native={}", link_dir.display());
    println!("cargo::rustc-link-lib=dylib=sherpa-onnx-c-api");
    // By its versioned file name, which is also its install name, so no
    // `libonnxruntime.dylib` symlink is needed.
    println!("cargo::rustc-link-lib=dylib=onnxruntime.1.17.1");
    if let Some(include_dir) = include_dir {
        println!(
            "cargo::rustc-env=BRUHS_SHERPA_INCLUDE_DIR={}",
            include_dir.display()
        );
    }
    Ok(())
}

/// Libraries from [`ENV_LIB_DIR`].
fn provisioned(dir: &Path) -> BuildResult<(PathBuf, Option<PathBuf>)> {
    for name in RUNTIME_LIBS {
        let path = dir.join(name);
        if !path.is_file() {
            return Err(format!("{ENV_LIB_DIR}={} has no {name}", dir.display()).into());
        }
        println!("cargo::rerun-if-changed={}", path.display());
    }
    let include_dir = dir
        .parent()
        .map(|root| root.join("include"))
        .filter(|include| include.join("sherpa-onnx/c-api/c-api.h").is_file());
    Ok((dir.to_path_buf(), include_dir))
}

/// The pinned archive, extracted under OUT_DIR (lib/ and include/ only).
fn downloaded(out_dir: &Path) -> BuildResult<(PathBuf, Option<PathBuf>)> {
    let root = out_dir.join(ARCHIVE_STEM);
    let stamp = root.join(".verified-sha256");
    if fs::read_to_string(&stamp).is_ok_and(|hash| hash == SHA256) {
        return Ok((root.join("lib"), Some(root.join("include"))));
    }

    let archive = cached_archive(out_dir)?;
    let staging = out_dir.join("extract");
    remove_dir_if_present(&staging)?;
    fs::create_dir_all(&staging)?;
    run(Command::new("/usr/bin/tar")
        .arg("-xjf")
        .arg(&archive)
        .arg("-C")
        .arg(&staging)
        .arg(format!("{ARCHIVE_STEM}/lib"))
        .arg(format!("{ARCHIVE_STEM}/include")))?;
    remove_dir_if_present(&root)?;
    fs::rename(staging.join(ARCHIVE_STEM), &root)?;
    fs::remove_dir(&staging)?;
    fs::write(&stamp, SHA256)?;
    Ok((root.join("lib"), Some(root.join("include"))))
}

/// The archive from the download cache, fetched into it when absent. A
/// cached copy is verified again before every use.
fn cached_archive(out_dir: &Path) -> BuildResult<PathBuf> {
    let mut dir = cache_root(out_dir).join(SHA256);
    if let Err(error) = fs::create_dir_all(&dir) {
        // A sandboxed build may not write the user cache; OUT_DIR always works.
        println!(
            "cargo::warning=cannot use {} ({error}); downloading into OUT_DIR",
            dir.display()
        );
        dir = out_dir.join("download").join(SHA256);
        fs::create_dir_all(&dir)?;
    }
    let path = dir.join(format!("{ARCHIVE_STEM}.tar.bz2"));
    if path.is_file() {
        if sha256_file(&path)? == SHA256 {
            return Ok(path);
        }
        println!(
            "cargo::warning=cached {} does not match its SHA-256; downloading it again",
            path.display()
        );
        fs::remove_file(&path)?;
    }

    let partial = dir.join(format!(
        "{ARCHIVE_STEM}.tar.bz2.{}.part",
        std::process::id()
    ));
    let fetched = run(Command::new("/usr/bin/curl")
        .args(["--fail", "--location", "--silent", "--show-error"])
        .args([
            "--retry",
            "3",
            "--connect-timeout",
            "30",
            "--max-time",
            "900",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
        ])
        .arg("--output")
        .arg(&partial)
        .arg(URL));
    if let Err(error) = fetched {
        // Best effort: the partial file is useless either way.
        let _ = fs::remove_file(&partial);
        return Err(format!(
            "downloading {URL} failed ({error}). Offline? Point {ENV_LIB_DIR} at a directory \
             holding {C_API_LIB} and {ONNXRUNTIME_LIB} from {ARCHIVE_STEM}."
        )
        .into());
    }
    let actual = sha256_file(&partial)?;
    if actual != SHA256 {
        fs::remove_file(&partial)?;
        return Err(
            format!("{URL} has SHA-256 {actual}, expected {SHA256}; refusing to link it").into(),
        );
    }
    fs::rename(&partial, &path)?;
    Ok(path)
}

/// [`ENV_CACHE_DIR`], else `~/Library/Caches/bruhs-sherpa`, else OUT_DIR.
fn cache_root(out_dir: &Path) -> PathBuf {
    if let Some(dir) = env::var_os(ENV_CACHE_DIR) {
        return PathBuf::from(dir);
    }
    env::var_os("HOME").map_or_else(
        || out_dir.join("download"),
        |home| PathBuf::from(home).join("Library/Caches/bruhs-sherpa"),
    )
}

/// `target/<profile>` (or `target/<triple>/<profile>`) for an OUT_DIR of
/// the form `<profile>/build/<package>-<hash>/out`.
fn profile_dir(out_dir: &Path) -> Option<PathBuf> {
    let build = out_dir.parent()?.parent()?;
    if build.file_name()? != "build" {
        return None;
    }
    build.parent().map(Path::to_path_buf)
}

/// Copy `from` to `to` unless `to` already has the same bytes. The copy is
/// renamed into place, so a process that has the old library mapped keeps a
/// valid file.
fn install(from: &Path, to: &Path) -> BuildResult {
    if to.is_file() && same_bytes(from, to)? {
        return Ok(());
    }
    let staging = to.with_extension(format!("{}.part", std::process::id()));
    fs::copy(from, &staging)?;
    fs::rename(&staging, to)?;
    Ok(())
}

fn same_bytes(a: &Path, b: &Path) -> BuildResult<bool> {
    if fs::metadata(a)?.len() != fs::metadata(b)?.len() {
        return Ok(false);
    }
    Ok(fs::read(a)? == fs::read(b)?)
}

fn sha256_file(path: &Path) -> BuildResult<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn remove_dir_if_present(dir: &Path) -> BuildResult {
    match fs::remove_dir_all(dir) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

fn run(command: &mut Command) -> BuildResult {
    let status = command.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{command:?} failed: {status}").into())
    }
}
