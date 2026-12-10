//! Packaged builds check GitHub for updates. macOS stages an app bundle for
//! restart. Windows and Linux download a verified installer or package.
//!
//! Downloads must match the release's `SHA256SUMS`. The macOS app bundle
//! must pass `codesign --verify --deep --strict` against a requirement that
//! pins an Apple-issued Developer ID certificate with the running app's team
//! (checked again by the swap script right before the move). A build without
//! a team (ad-hoc or unsigned) never installs an update in place; it points
//! at the download page.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use bruhs_models::updates::{
    checksum_for, release_asset_names, AppUpdate, AppUpdateState, ReleaseUpdate, RELEASE_CHECKSUMS,
};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt as _;

use super::BuildInfo;

const API_TIMEOUT: Duration = Duration::from_secs(10);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const USER_AGENT: &str = concat!("bruhs-update-check/", env!("CARGO_PKG_VERSION"));

/// Whether macOS is translating this Intel executable on Apple silicon.
pub fn running_under_rosetta() -> bool {
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        let mut translated: libc::c_int = 0;
        let mut size = std::mem::size_of_val(&translated);
        // sysctlbyname writes one native integer. Older Intel systems may lack this key.
        let result = unsafe {
            libc::sysctlbyname(
                c"sysctl.proc_translated".as_ptr(),
                (&raw mut translated).cast(),
                &raw mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        result == 0 && size == std::mem::size_of_val(&translated) && translated == 1
    }
    #[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
    {
        false
    }
}

fn target_arch(binary: &'static str, translated: bool) -> &'static str {
    match binary {
        "x86_64" if translated => "arm64",
        "aarch64" => "arm64",
        other => other,
    }
}

/// Choose the native release asset, including for an Intel app running under Rosetta.
pub fn release_arch() -> &'static str {
    target_arch(std::env::consts::ARCH, running_under_rosetta())
}

/// The `.app` bundle this process runs from, if any.
pub fn current_app_bundle() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
    exe.ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .map(Path::to_path_buf)
}

/// A release artifact the user installs through the operating system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdatePackage {
    WindowsInstaller,
    DebianPackage,
}

impl UpdatePackage {
    pub fn current() -> Option<Self> {
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            Some(Self::WindowsInstaller)
        } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            Some(Self::DebianPackage)
        } else {
            None
        }
    }

    pub fn asset_name(self) -> &'static str {
        match self {
            Self::WindowsInstaller => "Bruhs-Windows-x64-Setup.exe",
            Self::DebianPackage => "Bruhs-Linux-x64.deb",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateTrack {
    #[default]
    Stable,
    Nightly,
}

impl UpdateTrack {
    pub fn for_installed(installed: &str) -> Self {
        if version(installed).is_ok_and(|v| v.pre.as_str().starts_with("nightly.")) {
            Self::Nightly
        } else {
            Self::Stable
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Nightly => "nightly",
        }
    }
}

fn version(tag: &str) -> Result<bruhs_models::semver::Version, String> {
    bruhs_models::semver::Version::parse(tag.strip_prefix('v').unwrap_or(tag))
        .map_err(|_| format!("Invalid release version {tag:?}."))
}

fn nightly_candidate(json: &serde_json::Value) -> Result<&serde_json::Value, String> {
    json.as_array()
        .ok_or("GitHub sent an unreadable release list.")?
        .iter()
        .filter(|r| r["draft"] == false)
        .filter_map(|r| {
            let v = version(r["tag_name"].as_str()?).ok()?;
            let allowed = if r["prerelease"] == true {
                v.pre.as_str().starts_with("nightly.")
            } else {
                v.pre.is_empty()
            };
            allowed.then_some((v, r))
        })
        .max_by(|a, b| a.0.cmp_precedence(&b.0))
        .map(|(_, r)| r)
        .ok_or_else(|| "No stable or nightly release has been published yet.".into())
}

/// What the latest release offers this platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LatestRelease {
    pub version: String,
    pub html_url: String,
    pub asset_url: Option<String>,
    pub checksums_url: Option<String>,
}

/// Read GitHub's `releases/latest` JSON.
pub(crate) fn parse_latest(
    json: &serde_json::Value,
    asset_name: Option<&str>,
) -> Result<LatestRelease, String> {
    let tag = json["tag_name"]
        .as_str()
        .ok_or("The latest release has no tag.")?;
    let version = version(tag)?.to_string();
    let asset = |name: &str| {
        json["assets"].as_array().and_then(|assets| {
            assets
                .iter()
                .find(|a| a["name"].as_str() == Some(name))
                .and_then(|a| a["browser_download_url"].as_str())
                .map(String::from)
        })
    };
    Ok(LatestRelease {
        version,
        html_url: json["html_url"].as_str().unwrap_or_default().to_string(),
        asset_url: asset_name.and_then(asset),
        checksums_url: asset(RELEASE_CHECKSUMS),
    })
}

fn client(timeout: Duration) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(timeout)
        .user_agent(USER_AGENT)
        .build()
        .map_err(|error| error.to_string())
}

/// Check the running packaged build against the latest release.
pub(crate) async fn check(
    build: &BuildInfo,
    installed: &str,
    online: bool,
    track: UpdateTrack,
) -> AppUpdate {
    let mut app = AppUpdate {
        state: AppUpdateState::Unknown,
        built_commit: build.commit.clone(),
        remote_commit: None,
        remote_branch: None,
        local_branch: None,
        repo_root: None,
        command: None,
        error: None,
        release: Some(ReleaseUpdate {
            current_version: installed.to_string(),
            latest_version: None,
            release_url: None,
            download_url: None,
            sha256: None,
        }),
    };
    if !online {
        return app;
    }
    let installed_version = match version(installed) {
        Ok(v) => v,
        Err(error) => {
            app.error = Some(error);
            return app;
        }
    };
    let asset_name = if cfg!(target_os = "macos") {
        Some(release_asset_names(release_arch()).1)
    } else {
        UpdatePackage::current().map(|package| package.asset_name().to_owned())
    };
    match latest(&build.release_repo, asset_name.as_deref(), track).await {
        Ok((latest, sha256)) => {
            app.state = if version(&latest.version)
                .is_ok_and(|v| v.cmp_precedence(&installed_version).is_gt())
            {
                AppUpdateState::Behind
            } else {
                AppUpdateState::UpToDate
            };
            if app.state == AppUpdateState::Behind
                && cfg!(target_os = "macos")
                && (latest.asset_url.is_none() || sha256.is_none())
            {
                app.error = Some(format!(
                    "v{} has no {} update for this Mac yet; download it from the release page.",
                    latest.version,
                    release_arch()
                ));
            }
            app.release = Some(ReleaseUpdate {
                current_version: installed.to_string(),
                latest_version: Some(latest.version),
                release_url: (!latest.html_url.is_empty()).then_some(latest.html_url),
                download_url: latest.asset_url,
                sha256,
            });
        }
        Err(error) => app.error = Some(error),
    }
    app
}

async fn latest(
    repo: &str,
    asset_name: Option<&str>,
    track: UpdateTrack,
) -> Result<(LatestRelease, Option<String>), String> {
    let client = client(API_TIMEOUT)?;
    let feed = match track {
        UpdateTrack::Stable => "releases/latest",
        UpdateTrack::Nightly => "releases?per_page=100",
    };
    let url = format!("https://api.github.com/repos/{repo}/{feed}");
    let response = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|error| format!("GitHub could not be reached: {error}"))?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Err("No release has been published yet.".into());
    }
    let json: serde_json::Value = response
        .error_for_status()
        .map_err(|error| format!("GitHub refused the release check: {error}"))?
        .json()
        .await
        .map_err(|error| format!("GitHub sent an unreadable release: {error}"))?;
    let candidate = match track {
        UpdateTrack::Stable => &json,
        UpdateTrack::Nightly => nightly_candidate(&json)?,
    };
    let latest = parse_latest(candidate, asset_name)?;
    let sha256 = match (asset_name, &latest.asset_url, &latest.checksums_url) {
        (Some(name), Some(_), Some(url)) => match client
            .get(url)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
        {
            Ok(response) => response
                .text()
                .await
                .ok()
                .and_then(|sums| checksum_for(&sums, name)),
            Err(_) => None,
        },
        _ => None,
    };
    Ok((latest, sha256))
}

// ---------------------------------------------------------------------------
// Download, verify, stage
// ---------------------------------------------------------------------------

async fn run(program: &str, args: &[&str]) -> Result<std::process::Output, String> {
    tokio::process::Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|error| format!("`{program}` could not run: {error}"))
}

const CODESIGN: &str = "/usr/bin/codesign";
const DITTO: &str = "/usr/bin/ditto";

/// The team id in `codesign -dv` output (it prints on stderr). Only a
/// well-formed Apple team id (ten uppercase letters or digits) counts, since
/// it ends up inside a code requirement and a shell script.
fn parse_team(codesign_stderr: &str) -> Option<String> {
    codesign_stderr
        .lines()
        .find_map(|line| line.strip_prefix("TeamIdentifier="))
        .map(str::trim)
        .filter(|team| {
            team.len() == 10
                && team
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        })
        .map(String::from)
}

/// The Developer ID team that signed `app`, if any.
pub async fn signing_team(app: &Path) -> Option<String> {
    let path = app.to_string_lossy();
    let out = run(CODESIGN, &["-dv", "--verbose=2", &path]).await.ok()?;
    parse_team(&String::from_utf8_lossy(&out.stderr))
}

/// [`signing_team`], for the quit path where no runtime is at hand.
pub fn signing_team_blocking(app: &Path) -> Option<String> {
    let out = std::process::Command::new(CODESIGN)
        .args(["-dv", "--verbose=2"])
        .arg(app)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    parse_team(&String::from_utf8_lossy(&out.stderr))
}

/// A code requirement that holds only for an app signed with an
/// Apple-issued Developer ID Application certificate from `team`.
pub(crate) fn developer_id_requirement(team: &str) -> String {
    format!(
        "=anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists \
         and certificate leaf[field.1.2.840.113635.100.6.1.13] exists \
         and certificate leaf[subject.OU] = \"{team}\""
    )
}

/// `codesign --verify` of `app` against [`developer_id_requirement`].
async fn verify_developer_id(app: &Path, team: &str) -> Result<(), String> {
    let requirement = format!("-R{}", developer_id_requirement(team));
    let out = run(
        CODESIGN,
        &[
            "--verify",
            "--deep",
            "--strict",
            &requirement,
            &app.to_string_lossy(),
        ],
    )
    .await?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "The update's signature does not verify: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

async fn bundle_version(app: &Path) -> Option<String> {
    let plist = app.join("Contents/Info.plist");
    let plist = plist.to_string_lossy();
    for command in [
        "Print :BruhsReleaseVersion",
        "Print :CFBundleShortVersionString",
    ] {
        let out = run("/usr/libexec/PlistBuddy", &["-c", command, &plist])
            .await
            .ok()?;
        if out.status.success() {
            return Some(String::from_utf8_lossy(&out.stdout).trim().to_owned());
        }
    }
    None
}

/// Where updates are staged: beside the app, so the swap is a rename on one
/// volume.
pub fn staging_dir(current_app: &Path) -> Option<PathBuf> {
    current_app.parent().map(|dir| dir.join(".bruhs-update"))
}

/// Progress of a packaged update before it can be installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageProgress {
    Downloading(Option<u8>),
    Verifying,
}

/// Download `release`'s update zip, check it, unpack it and verify the app
/// inside. Returns the staged app, ready for [`install_on_exit`].
pub async fn stage_update(release: &ReleaseUpdate, current_app: &Path) -> Result<PathBuf, String> {
    stage_update_with_progress(release, current_app, |_| {}).await
}

pub async fn stage_update_with_progress(
    release: &ReleaseUpdate,
    current_app: &Path,
    progress: impl FnMut(StageProgress),
) -> Result<PathBuf, String> {
    let (Some(url), Some(expected), Some(version)) = (
        release.download_url.as_deref(),
        release.sha256.as_deref(),
        release.latest_version.as_deref(),
    ) else {
        return Err("This release has no update for this Mac.".into());
    };
    let team = signing_team(current_app).await.ok_or(
        "This copy of Bruhs is not signed with a Developer ID, so it cannot update itself. Download the new version instead.",
    )?;
    let stage = staging_dir(current_app).ok_or("The app's folder could not be found.")?;
    match tokio::fs::remove_dir_all(&stage).await {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "Bruhs could not clear {}: {error}. Install the release DMG using Finder.",
                stage.display()
            ))
        }
    }
    let staged = download_and_verify(url, expected, version, &team, &stage, progress).await;
    if staged.is_err() {
        let _ = tokio::fs::remove_dir_all(&stage).await;
    }
    staged
}

async fn download_and_verify(
    url: &str,
    expected: &str,
    version: &str,
    team: &str,
    stage: &Path,
    progress: impl FnMut(StageProgress),
) -> Result<PathBuf, String> {
    tokio::fs::create_dir_all(stage).await.map_err(|error| {
        format!(
            "Bruhs cannot write to {}: {error}. Open the release DMG and use Finder to copy Bruhs into Applications. If Finder asks, authorize the replacement with an administrator account.",
            stage.parent().map_or_else(String::new, |p| p.display().to_string())
        )
    })?;

    let zip = stage.join("update.zip");
    let file = tokio::fs::File::create(&zip)
        .await
        .map_err(|error| format!("The update could not be saved: {error}"))?;
    download_checked(url, expected, file, progress).await?;

    // Unpack and verify.
    let unpacked = stage.join("unpacked");
    let out = run(
        DITTO,
        &[
            "-x",
            "-k",
            &zip.to_string_lossy(),
            &unpacked.to_string_lossy(),
        ],
    )
    .await?;
    if !out.status.success() {
        return Err("The update could not be unpacked.".into());
    }
    let new_app = std::fs::read_dir(&unpacked)
        .map_err(|error| format!("The update could not be read: {error}"))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|e| e == "app"))
        .ok_or("The update has no app inside.")?;
    // A symlinked .app would let the swap move something outside the stage.
    let is_dir = std::fs::symlink_metadata(&new_app).is_ok_and(|meta| meta.file_type().is_dir());
    if !is_dir {
        return Err("The update's app is not a folder; nothing was installed.".into());
    }
    verify_developer_id(&new_app, team).await?;
    if signing_team(&new_app).await.as_deref() != Some(team) {
        return Err("The update is signed by a different developer; nothing was installed.".into());
    }
    if bundle_version(&new_app).await.as_deref() != Some(version) {
        return Err(format!(
            "The update is not v{version}; nothing was installed."
        ));
    }
    let _ = tokio::fs::remove_file(&zip).await;
    Ok(new_app)
}

/// Save a verified release artifact to the user's download folder.
pub async fn download_package(
    release: &ReleaseUpdate,
    package: UpdatePackage,
    directory: &Path,
    progress: impl FnMut(StageProgress),
) -> Result<PathBuf, String> {
    let (Some(url), Some(expected), Some(tag)) = (
        release.download_url.as_deref(),
        release.sha256.as_deref(),
        release.latest_version.as_deref(),
    ) else {
        return Err("A verified download is unavailable. See the release page.".into());
    };
    let version = version(tag)?;
    tokio::fs::create_dir_all(directory)
        .await
        .map_err(|error| format!("The download folder could not be opened: {error}"))?;
    let partial = bruhs_os::temp::Builder::new()
        .prefix(".bruhs-update-")
        .suffix(".part")
        .tempfile_in(directory)
        .map_err(|error| format!("The download could not be saved: {error}"))?;
    let file = partial
        .reopen()
        .map(tokio::fs::File::from_std)
        .map_err(|error| format!("The download could not be saved: {error}"))?;
    download_checked(url, expected, file, progress).await?;

    // Preserve Windows' internet-file protections for a download made outside the browser.
    #[cfg(windows)]
    if package == UpdatePackage::WindowsInstaller {
        let mut zone = partial.path().as_os_str().to_owned();
        zone.push(":Zone.Identifier");
        tokio::fs::write(PathBuf::from(zone), b"[ZoneTransfer]\r\nZoneId=3\r\n")
            .await
            .map_err(|error| format!("The installer could not be marked as a download: {error}"))?;
    }

    let filename = |prefix: &str| package.asset_name().replacen("Bruhs-", prefix, 1);
    let mut path = directory.join(filename(&format!("Bruhs-v{version}-")));
    let mut partial = partial;
    let mut duplicate = 2_u64;
    loop {
        match partial.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
                partial = error.file;
                path.set_file_name(filename(&format!("Bruhs-v{version}-{duplicate}-")));
                duplicate += 1;
            }
            Err(error) => return Err(format!("The download could not be saved: {}", error.error)),
        }
    }
}

async fn download_checked(
    url: &str,
    expected: &str,
    mut file: tokio::fs::File,
    mut progress: impl FnMut(StageProgress),
) -> Result<(), String> {
    let mut response = client(DOWNLOAD_TIMEOUT)?
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| {
            format!(
                "The update could not be downloaded: {}",
                error.without_url()
            )
        })?;
    let total = response.content_length().filter(|total| *total > 0);
    let mut received = 0_u64;
    let mut last_percent = total.map(|_| 0);
    progress(StageProgress::Downloading(last_percent));
    let mut hasher = Sha256::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("The download stopped: {}", error.without_url()))?
    {
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|error| format!("The update could not be saved: {error}"))?;
        received = received.saturating_add(chunk.len() as u64);
        let percent =
            total.map(|length| (u128::from(received) * 100 / u128::from(length)).min(100) as u8);
        if percent != last_percent {
            progress(StageProgress::Downloading(percent));
            last_percent = percent;
        }
    }
    progress(StageProgress::Verifying);
    file.flush()
        .await
        .map_err(|error| format!("The update could not be saved: {error}"))?;
    let actual = format!("{:x}", hasher.finalize());
    if !actual.eq_ignore_ascii_case(expected) {
        return Err(
            "The download does not match the release's checksum; nothing was installed.".into(),
        );
    }

    Ok(())
}

fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The shell check the swap script runs on the staged app right before the
/// move, so a bundle changed after staging is not installed.
pub(crate) fn verify_command(staged: &Path, team: &str) -> String {
    format!(
        "{CODESIGN} --verify --deep --strict {} {} >/dev/null 2>&1",
        shell_quote(&format!("-R{}", developer_id_requirement(team))),
        shell_quote(&staged.to_string_lossy()),
    )
}

/// Kept in the user's desktop state directory, outside the app and its staging folder.
pub struct FailedRestart {
    pub version: String,
    pub message: String,
    pub first_launch: bool,
}

impl FailedRestart {
    pub fn read(path: &Path, running: &str) -> Option<Self> {
        version(running).ok()?;
        // Only the first window after the attempt shows a notification. Keep the
        // result for Settings and for automatic checks on subsequent launches.
        let seen = path.with_added_extension("seen");
        let first_launch = match std::fs::rename(path, &seen) {
            Ok(()) => true,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(_) => return Self::parse(&std::fs::read_to_string(path).ok()?, running, false),
        };
        Self::parse(&std::fs::read_to_string(seen).ok()?, running, first_launch)
    }

    fn parse(record: &str, running: &str, first_launch: bool) -> Option<Self> {
        let mut lines = record.lines();
        let from = lines.next()?;
        let target = lines.next()?;
        if from != running
            || !version(target)
                .ok()?
                .cmp_precedence(&version(from).ok()?)
                .is_gt()
        {
            return None;
        }
        let detail = match lines.next() {
            Some("signature") => "The downloaded app failed its final signature check. Retry the download or install the release DMG.",
            Some("replace") => "macOS could not replace Bruhs.app. In Settings → About, open the release page and download the DMG. Use Finder to replace Bruhs. If Finder asks, authorize the replacement with an administrator account.",
            Some("restore") => "Bruhs could not restore the previous app to its original location. Install the release DMG using Finder.",
            Some("installed") => "The installer replaced the app, but this copy is still running. Open the updated Bruhs.app from Finder.",
            _ => "The installer stopped before confirming the update. Retry in Settings → About or install the release DMG.",
        };
        Some(Self {
            first_launch,
            version: target.into(),
            message: format!("Bruhs is still on v{from} after the update to v{target}. {detail}"),
        })
    }
}

/// The child inherits this file as stdout. A killed helper leaves a pending
/// attempt, and a later attempt gets its own inode even if the first is still exiting.
fn restart_record(path: &Path, from: &str, target: &str) -> std::io::Result<std::fs::File> {
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::other("Missing update state folder"))?;
    std::fs::create_dir_all(parent)?;
    let mut file = bruhs_os::temp::NamedTempFile::new_in(parent)?;
    writeln!(file, "{from}\n{target}")?;
    file.persist(path).map_err(|error| error.error)
}

/// The script that waits for `pid` to exit, re-runs `verify` (a shell
/// command) on the staged app, swaps it in, restores the old one if the swap
/// fails, relaunches, and cleans up. A failed check reopens the old app and
/// drops the stage.
pub(crate) fn swap_script(
    pid: u32,
    current_app: &Path,
    staged: &Path,
    stage: &Path,
    verify: &str,
) -> String {
    let quote = |p: &Path| shell_quote(&p.to_string_lossy());
    let (app, new, dir) = (quote(current_app), quote(staged), quote(stage));
    let backup = quote(&stage.join("previous.app"));
    format!(
        r#"while kill -0 {pid} 2>/dev/null; do sleep 0.2; done
failed() {{
    echo "$1"
    /usr/bin/open {app}
    exit 1
}}
if ! {verify}; then
    /bin/rm -rf {dir}
    failed signature
elif [ -e {backup} ] || [ -L {backup} ] || ! /bin/mv {app} {backup}; then
    failed replace
elif /bin/mv {new} {app}; then
    echo installed
    /bin/rm -rf {dir}
elif /bin/mv {backup} {app}; then
    failed replace
else
    echo restore
    /usr/bin/open -R {backup}
    exit 1
fi
/usr/bin/open {app}
"#
    )
}

/// Swap `staged` into `current_app` after this process exits, then reopen
/// it. The caller quits right after.
pub fn install_on_exit(
    current_app: &Path,
    staged: &Path,
    from: &str,
    target: &str,
    record_path: &Path,
) -> Result<(), String> {
    let stage = staging_dir(current_app).ok_or("The app's folder could not be found.")?;
    let team = signing_team_blocking(current_app)
        .ok_or("This copy of Bruhs is not signed with a Developer ID.")?;
    let verify = verify_command(staged, &team);
    let script = swap_script(std::process::id(), current_app, staged, &stage, &verify);
    let record = restart_record(record_path, from, target)
        .map_err(|error| format!("Bruhs could not save the update attempt: {error}"))?;
    let mut command = std::process::Command::new("/bin/sh");
    command
        .arg("-c")
        .arg(script)
        .stdin(Stdio::null())
        .stdout(record)
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command.spawn().map(drop).map_err(|error| {
        let _ = std::fs::remove_file(record_path);
        format!("The update could not be installed: {error}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_translated_install_requests_the_native_update_zip() {
        let release = serde_json::json!({
            "tag_name": "v0.2.0",
            "assets": [
                {"name": "Bruhs-macOS-arm64.zip", "browser_download_url": "native"},
                {"name": "Bruhs-macOS-x86_64.zip", "browser_download_url": "intel"}
            ]
        });
        for (binary, translated, expected) in [
            ("x86_64", true, "native"),
            ("x86_64", false, "intel"),
            ("aarch64", false, "native"),
        ] {
            let target = target_arch(binary, translated);
            assert_eq!(
                parse_latest(&release, Some(&release_asset_names(target).1))
                    .unwrap()
                    .asset_url
                    .as_deref(),
                Some(expected)
            );
        }
    }

    #[test]
    fn latest_release_json_is_read_for_this_arch() {
        let json = serde_json::json!({
            "tag_name": "v0.2.0",
            "html_url": "https://github.com/bryantleft/bruhs-ai/releases/tag/v0.2.0",
            "assets": [
                {"name": "Bruhs-macOS-arm64.dmg", "browser_download_url": "https://x/dmg"},
                {"name": "Bruhs-macOS-arm64.zip", "browser_download_url": "https://x/zip"},
                {"name": "SHA256SUMS", "browser_download_url": "https://x/sums"}
            ]
        });
        let latest = parse_latest(&json, Some("Bruhs-macOS-arm64.zip")).unwrap();
        assert_eq!(latest.version, "0.2.0");
        assert_eq!(latest.asset_url.as_deref(), Some("https://x/zip"));
        assert_eq!(latest.checksums_url.as_deref(), Some("https://x/sums"));
        assert_eq!(
            parse_latest(&json, Some("Bruhs-macOS-x86_64.zip"))
                .unwrap()
                .asset_url,
            None
        );
        assert!(parse_latest(&serde_json::json!({"tag_name": "nightly"}), None).is_err());
    }

    #[test]
    fn release_assets_are_matched_by_platform() {
        let json = serde_json::json!({
            "tag_name": "v0.4.0",
            "assets": [
                {"name": "Bruhs-Windows-x64-Setup.exe", "browser_download_url": "https://x/setup"},
                {"name": "Bruhs-Linux-x64.deb", "browser_download_url": "https://x/deb"}
            ]
        });
        for (package, url) in [
            (UpdatePackage::WindowsInstaller, "https://x/setup"),
            (UpdatePackage::DebianPackage, "https://x/deb"),
        ] {
            let release = parse_latest(&json, Some(package.asset_name())).unwrap();
            assert_eq!(release.asset_url.as_deref(), Some(url));
        }
        assert!(parse_latest(&json, None).unwrap().asset_url.is_none());
    }

    async fn package_fixture_url(bytes: &'static [u8]) -> String {
        use tokio::io::AsyncReadExt as _;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = [0; 1024];
            assert!(stream.read(&mut request).await.unwrap() > 0);
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bytes.len()
            );
            stream.write_all(header.as_bytes()).await.unwrap();
            stream.write_all(bytes).await.unwrap();
        });
        format!("http://{address}/update")
    }

    #[tokio::test]
    async fn a_package_is_published_only_after_checksum_verification() {
        let directory = bruhs_os::temp::tempdir().unwrap();
        let package = UpdatePackage::WindowsInstaller;
        let bytes = b"release artifact";
        let mut release = ReleaseUpdate {
            current_version: "0.3.0".into(),
            latest_version: Some("0.4.0".into()),
            release_url: None,
            download_url: Some(package_fixture_url(bytes).await),
            sha256: Some("0".repeat(64)),
        };
        let error = download_package(&release, package, directory.path(), |_| {})
            .await
            .unwrap_err();
        assert!(error.contains("checksum"), "{error}");
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);

        release.download_url = Some(package_fixture_url(bytes).await);
        release.sha256 = Some(format!("{:x}", Sha256::digest(bytes)));
        let mut stages = Vec::new();
        let path = download_package(&release, package, directory.path(), |step| {
            stages.push(step)
        })
        .await
        .unwrap();
        assert_eq!(stages.last(), Some(&StageProgress::Verifying));
        assert_eq!(
            path.file_name().unwrap(),
            "Bruhs-v0.4.0-Windows-x64-Setup.exe"
        );
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
        release.download_url = Some(package_fixture_url(bytes).await);
        let duplicate_path = download_package(&release, package, directory.path(), |_| {})
            .await
            .unwrap();
        assert_eq!(
            duplicate_path.file_name().unwrap(),
            "Bruhs-v0.4.0-2-Windows-x64-Setup.exe"
        );
        assert_eq!(std::fs::read(&duplicate_path).unwrap(), bytes);
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 2);
        #[cfg(windows)]
        {
            let mut zone = path.into_os_string();
            zone.push(":Zone.Identifier");
            assert!(std::fs::read_to_string(PathBuf::from(zone))
                .unwrap()
                .contains("ZoneId=3"));
        }
    }

    #[test]
    fn nightly_feed_compares_prerelease_versions_and_skips_other_tracks_and_drafts() {
        assert_eq!(
            UpdateTrack::for_installed("1.3.0-nightly.2"),
            UpdateTrack::Nightly
        );
        assert_eq!(UpdateTrack::for_installed("1.3.0"), UpdateTrack::Stable);
        assert_eq!(UpdateTrack::for_installed(""), UpdateTrack::Stable);
        let mut releases = serde_json::json!([
            {"tag_name":"v1.3.0-nightly.11","draft":false,"prerelease":true},
            {"tag_name":"v1.3.0-nightly.2","draft":false,"prerelease":true},
            {"tag_name":"v1.3.0-beta.7","draft":false,"prerelease":true},
            {"tag_name":"v2.0.0-nightly.1","draft":true,"prerelease":true},
            {"tag_name":"nightly","draft":false,"prerelease":true},
            {"tag_name":"v1.2.0","draft":false,"prerelease":false}
        ]);
        let selected = nightly_candidate(&releases).unwrap();
        assert_eq!(
            parse_latest(selected, None).unwrap().version,
            "1.3.0-nightly.11"
        );
        releases.as_array_mut().unwrap().push(serde_json::json!({
            "tag_name":"v1.3.0", "draft":false, "prerelease":false
        }));
        assert_eq!(nightly_candidate(&releases).unwrap()["tag_name"], "v1.3.0");
        assert!(nightly_candidate(&serde_json::json!([])).is_err());
    }

    #[test]
    fn the_swap_script_waits_restores_and_quotes() {
        let staged = Path::new("/Applications/.bruhs-update/unpacked/Bruhs.app");
        let script = swap_script(
            42,
            Path::new("/Applications/Bruhs.app"),
            staged,
            Path::new("/Applications/.bruhs-update"),
            &verify_command(staged, "KW4434WNW9"),
        );
        assert!(script.starts_with("while kill -0 42 "));
        assert!(script
            .contains("if ! /usr/bin/codesign --verify --deep --strict '-R=anchor apple generic"));
        assert!(script.contains(
            r#"leaf[subject.OU] = "KW4434WNW9"' '/Applications/.bruhs-update/unpacked/Bruhs.app'"#
        ));
        assert!(script.contains(
            "/bin/mv '/Applications/Bruhs.app' '/Applications/.bruhs-update/previous.app'"
        ));
        assert!(script.contains(
            "elif /bin/mv '/Applications/.bruhs-update/previous.app' '/Applications/Bruhs.app'; then"
        ));
        assert!(script.ends_with("/usr/bin/open '/Applications/Bruhs.app'\n"));
        let odd = swap_script(
            1,
            Path::new("/x/it's.app"),
            Path::new("/y"),
            Path::new("/z"),
            "true",
        );
        assert!(odd.contains(r"'/x/it'\''s.app'"));
    }

    /// The swap really moves bundles and restores on failure.
    #[test]
    fn the_swap_script_moves_the_bundle() {
        let dir = bruhs_os::temp::tempdir().unwrap();
        let app = dir.path().join("Bruhs.app");
        let stage = dir.path().join(".bruhs-update");
        let staged = stage.join("unpacked/Bruhs.app");
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        std::fs::write(app.join("Contents/v"), "old").unwrap();
        std::fs::create_dir_all(staged.join("Contents")).unwrap();
        std::fs::write(staged.join("Contents/v"), "new").unwrap();
        // u32::MAX is no live pid, so the wait ends at once; skip `open`.
        let record = dir.path().join("state/update.install");
        let run = |verify: &str| {
            let script = swap_script(u32::MAX, &app, &staged, &stage, verify)
                .replace("/usr/bin/open ", "true ");
            let stdout = restart_record(&record, "0.5.0", "0.6.0").unwrap();
            assert!(FailedRestart::parse(
                &std::fs::read_to_string(&record).unwrap(),
                "0.5.0",
                true
            )
            .unwrap()
            .message
            .contains("stopped"));
            std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(script)
                .stdout(stdout)
                .status()
                .unwrap()
                .success()
        };
        let failure = || FailedRestart::read(&record, "0.5.0").unwrap().message;
        assert!(!run("false"));
        let first = FailedRestart::read(&record, "0.5.0").unwrap();
        assert!(first.first_launch && first.message.contains("signature"));
        assert!(!FailedRestart::read(&record, "0.5.0").unwrap().first_launch);
        assert!(!stage.exists());
        // A failure moving the candidate into place restores the old bundle.
        std::fs::create_dir(&stage).unwrap();
        assert!(!run("true"));
        assert!(failure().contains("Finder"));
        assert_eq!(
            std::fs::read_to_string(app.join("Contents/v")).unwrap(),
            "old"
        );
        std::fs::create_dir_all(staged.join("Contents")).unwrap();
        std::fs::write(staged.join("Contents/v"), "new").unwrap();
        // A blocked first rename leaves the original bundle in place as well.
        std::fs::write(stage.join("previous.app"), b"blocked").unwrap();
        assert!(!run("true"));
        assert!(failure().contains("Finder"));
        assert_eq!(
            std::fs::read_to_string(app.join("Contents/v")).unwrap(),
            "old"
        );
        std::fs::remove_file(stage.join("previous.app")).unwrap();
        assert!(run("true"));
        assert!(FailedRestart::read(&record, "0.6.0").is_none());
        assert_eq!(
            std::fs::read_to_string(app.join("Contents/v")).unwrap(),
            "new"
        );
        assert!(!stage.exists());
    }

    #[test]
    fn only_a_well_formed_team_id_is_read() {
        let out = "Executable=/x\nAuthority=Developer ID Application: A (KW4434WNW9)\nTeamIdentifier=KW4434WNW9\n";
        assert_eq!(parse_team(out).as_deref(), Some("KW4434WNW9"));
        assert_eq!(parse_team("TeamIdentifier=not set\n"), None);
        assert_eq!(parse_team("TeamIdentifier=AB\"; x\n"), None);
        assert_eq!(parse_team("Signature=adhoc\n"), None);
    }

    #[test]
    fn the_requirement_pins_apple_developer_id_and_the_team() {
        let requirement = developer_id_requirement("KW4434WNW9");
        assert!(requirement.starts_with("=anchor apple generic and "));
        assert!(requirement.contains("certificate 1[field.1.2.840.113635.100.6.2.6] exists"));
        assert!(requirement.contains("certificate leaf[field.1.2.840.113635.100.6.1.13] exists"));
        assert!(requirement.ends_with(r#"certificate leaf[subject.OU] = "KW4434WNW9""#));
    }
}

/// End-to-end against a real signed build, served locally:
///
/// ```sh
/// scripts/bundle-macos.sh 0.1.0 --sign
/// (cd dist && python3 -m http.server 8124) &
/// BRUHS_TEST_APP=$PWD/dist/Bruhs.app BRUHS_TEST_ZIP_URL=http://127.0.0.1:8124/Bruhs-macOS-arm64.zip \
///   BRUHS_TEST_ZIP_SHA=$(shasum -a 256 dist/Bruhs-macOS-arm64.zip | cut -d' ' -f1) \
///   cargo test -p bruhs-core --lib stage_a_real_signed_update -- --ignored
/// ```
#[cfg(test)]
mod live {
    use super::*;

    #[tokio::test]
    #[ignore = "needs a signed dist/Bruhs.app and a local server; see the doc comment"]
    async fn stage_a_real_signed_update() {
        let app = PathBuf::from(std::env::var("BRUHS_TEST_APP").unwrap());
        let url = std::env::var("BRUHS_TEST_ZIP_URL").unwrap();
        let version = std::env::var("BRUHS_TEST_VERSION").unwrap_or_else(|_| "0.1.0".into());
        let sha = std::env::var("BRUHS_TEST_ZIP_SHA").unwrap();
        // Stage beside a copy, so the build in dist/ stays as it is.
        let dir = bruhs_os::temp::tempdir().unwrap();
        let current = dir.path().join("Bruhs.app");
        assert!(std::process::Command::new("ditto")
            .arg(&app)
            .arg(&current)
            .status()
            .unwrap()
            .success());
        let release = |sha: &str| ReleaseUpdate {
            current_version: "0.0.9".into(),
            latest_version: Some(version.clone()),
            release_url: None,
            download_url: Some(url.clone()),
            sha256: Some(sha.into()),
        };
        let bad = stage_update(&release(&"0".repeat(64)), &current)
            .await
            .unwrap_err();
        assert!(bad.contains("checksum"), "{bad}");
        let mut progress = Vec::new();
        let staged =
            stage_update_with_progress(&release(&sha), &current, |step| progress.push(step))
                .await
                .unwrap();
        assert_eq!(progress.last(), Some(&StageProgress::Verifying));
        assert!(
            progress.contains(&StageProgress::Downloading(Some(100)))
                || progress.contains(&StageProgress::Downloading(None))
        );
        assert!(progress.windows(2).all(|pair| pair[0] != pair[1]));
        assert!(staged.ends_with("Bruhs.app"), "{}", staged.display());
        assert_eq!(signing_team(&staged).await, signing_team(&app).await);
        // The swap moves it into place.
        let stage = staging_dir(&current).unwrap();
        let team = signing_team(&app).await.unwrap();
        let script = swap_script(
            u32::MAX,
            &current,
            &staged,
            &stage,
            &verify_command(&staged, &team),
        )
        .replace("/usr/bin/open ", "true ");
        let receipt_dir = bruhs_os::temp::tempdir().unwrap();
        let receipt = receipt_dir.path().join("update.install");
        let run = || {
            let output = restart_record(&receipt, "0.0.9", &version).unwrap();
            std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(&script)
                .stdout(output)
                .status()
                .unwrap()
        };
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let permissions = std::fs::metadata(dir.path()).unwrap().permissions();
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
            // Root can rename entries even in this folder.
            if std::fs::File::create(dir.path().join("write-probe")).is_err() {
                let result = run();
                std::fs::set_permissions(dir.path(), permissions).unwrap();
                assert!(!result.success());
                assert!(FailedRestart::read(&receipt, "0.0.9")
                    .unwrap()
                    .message
                    .contains("Finder"));
                assert!(current.is_dir() && staged.is_dir());
            } else {
                std::fs::set_permissions(dir.path(), permissions).unwrap();
            }
        }
        assert!(run().success());
        assert!(FailedRestart::read(&receipt, &version).is_none());
        assert!(current.join("Contents/MacOS/bruhs-desktop").is_file());
        assert_eq!(
            bundle_version(&current).await.as_deref(),
            Some(version.as_str())
        );
        assert!(!stage.exists());
    }
}
