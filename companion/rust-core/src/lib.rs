use reqwest::{
    blocking::{Client, Response},
    StatusCode,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

const EXTENSION_ID: &str = "nifpakplfpdbabogkojdegnnkkpkckpd";
const FFMPEG_REDIRECT: &str =
    "https://ffmpeg.martin-riedl.de/redirect/latest/macos/arm64/release/ffmpeg.zip";

#[derive(Debug, Clone)]
pub struct SetupPaths {
    pub home: PathBuf,
    pub app_support: PathBuf,
    pub extension: PathBuf,
    pub captures: PathBuf,
    pub logs: PathBuf,
}

impl SetupPaths {
    pub fn macos(home: &Path) -> Self {
        let support = home.join("Library/Application Support/Video Downloadest");
        Self {
            home: home.to_path_buf(),
            extension: support.join("Extension"),
            app_support: support,
            captures: home.join("Videos/Video Downloadest/completed"),
            logs: home.join("Library/Logs/Video Downloadest/native-host.log"),
        }
    }

    pub fn windows(local: &Path, profile: &Path) -> Self {
        let support = local.join("Video Downloadest");
        Self {
            home: profile.to_path_buf(),
            extension: support.join("Extension"),
            app_support: support.clone(),
            captures: profile.join("Videos/Video Downloadest/completed"),
            logs: support.join("Logs/native-host.log"),
        }
    }
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::prepare_windows;

#[derive(Debug, Clone)]
pub struct Update {
    pub status: String,
    pub detail: String,
    pub download: Option<String>,
    pub progress: Option<f32>,
}

pub type Reporter<'a> = &'a mut dyn FnMut(Update);

#[derive(Debug, Clone)]
pub struct SetupResult {
    pub node_version: String,
    pub ffmpeg_version: String,
    pub note: Option<String>,
}

fn report(reporter: Reporter<'_>, status: &str, detail: &str) {
    reporter(Update {
        status: status.into(),
        detail: detail.into(),
        download: None,
        progress: None,
    });
}

fn client() -> Result<Client, String> {
    Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(300))
        .user_agent("Video Downloadest Companion/0.1")
        .build()
        .map_err(|e| e.to_string())
}

fn get(client: &Client, url: &str) -> Result<Response, String> {
    let response = client.get(url).send().map_err(|e| e.to_string())?;
    ensure_success(response.status())?;
    Ok(response)
}

fn ensure_success(status: StatusCode) -> Result<(), String> {
    if status.is_success() {
        Ok(())
    } else {
        Err(format!("Request returned HTTP {status}."))
    }
}

fn download(
    client: &Client,
    url: &str,
    label: &str,
    reporter: Reporter<'_>,
) -> Result<PathBuf, String> {
    let mut response = get(client, url)?;
    let total = response.content_length();
    let path = std::env::temp_dir().join(format!("VideoDownloadest-{}.download", uuid()));
    let mut out = File::create(&path).map_err(|e| e.to_string())?;
    if let Err(error) = stream_download(&mut response, total, &mut out, label, reporter) {
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    Ok(path)
}

fn stream_download<R: Read, W: Write>(
    response: &mut R,
    total: Option<u64>,
    output: &mut W,
    label: &str,
    reporter: Reporter<'_>,
) -> Result<(), String> {
    let mut buf = [0u8; 128 * 1024];
    let mut read_total = 0u64;
    loop {
        let n = response.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        output.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        read_total += n as u64;
        reporter(Update {
            status: format!("Downloading {label}…"),
            detail: "Downloading and verifying the runtime. This may take a minute.".into(),
            download: Some(label.into()),
            progress: total
                .filter(|n| *n > 0)
                .map(|n| (read_total as f32 / n as f32).min(1.0)),
        });
    }
    Ok(())
}

fn uuid() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!(
        "{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

fn sha256(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn valid_node(s: &str) -> bool {
    let s = s.strip_prefix('v').unwrap_or(s);
    let p: Vec<_> = s.split('.').collect();
    p.len() == 3
        && p.iter()
            .all(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
}

fn valid_ffmpeg_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() < 80
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn latest_node(client: &Client) -> Result<String, String> {
    let index = get(client, "https://nodejs.org/dist/index.json")?
        .bytes()
        .map_err(|e| e.to_string())?;
    parse_latest_node_index(&index)
}

#[derive(Deserialize)]
struct NodeRelease {
    version: String,
    lts: Option<serde_json::Value>,
    files: Vec<String>,
}

fn parse_latest_node_index(data: &[u8]) -> Result<String, String> {
    let releases: Vec<NodeRelease> = serde_json::from_slice(data).map_err(|e| e.to_string())?;
    releases
        .into_iter()
        .find(|r| {
            matches!(r.lts, Some(serde_json::Value::String(_)))
                && r.files.iter().any(|f| f == "osx-arm64-tar")
                && valid_node(&r.version)
        })
        .map(|r| r.version)
        .ok_or_else(|| "Could not find an Apple Silicon Node.js LTS release.".into())
}

fn cached(
    root: &Path,
    pointer: &str,
    version_valid: impl Fn(&str) -> bool,
    binary: &str,
) -> Option<(PathBuf, String)> {
    let v = fs::read_to_string(root.join(pointer))
        .ok()?
        .trim()
        .to_string();
    if !version_valid(&v) {
        return None;
    }
    let path = root.join("versions").join(&v).join(binary);
    if path.is_file() {
        Some((path, v))
    } else {
        None
    }
}

fn node_install(
    client: &Client,
    version: &str,
    root: &Path,
    reporter: Reporter<'_>,
) -> Result<PathBuf, String> {
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let archive_name = format!("node-{version}-darwin-arm64.tar.xz");
    let archive = download(
        client,
        &format!("https://nodejs.org/dist/{version}/{archive_name}"),
        &format!("Node.js {version} LTS"),
        reporter,
    )?;
    let result = (|| {
        let checksums = get(
            client,
            &format!("https://nodejs.org/dist/{version}/SHASUMS256.txt"),
        )?
        .text()
        .map_err(|e| e.to_string())?;
        let expected = node_checksum(&checksums, &archive_name)
            .ok_or("Official checksum list did not contain the archive.")?;
        install_node_archive(version, root, &archive, &expected, reporter)
    })();
    let _ = fs::remove_file(archive);
    result
}

fn install_node_archive(
    version: &str,
    root: &Path,
    archive: &Path,
    expected_checksum: &str,
    reporter: Reporter<'_>,
) -> Result<PathBuf, String> {
    if !sha256(archive)?.eq_ignore_ascii_case(expected_checksum) {
        return Err("Node.js archive checksum verification failed.".into());
    }
    report(
        reporter,
        &format!("Installing Node.js {version}…"),
        "Extracting the verified runtime.",
    );
    let stage = root.join(format!(".install-{}", uuid()));
    fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    let extraction = Command::new("/usr/bin/tar")
        .args([
            "-xJf",
            archive.to_str().ok_or("Invalid archive path")?,
            "-C",
            stage.to_str().ok_or("Invalid install path")?,
            "--strip-components",
            "1",
            &format!("node-{version}-darwin-arm64/bin/node"),
            &format!("node-{version}-darwin-arm64/LICENSE"),
        ])
        .status();
    if !matches!(extraction, Ok(status) if status.success()) {
        let _ = fs::remove_dir_all(&stage);
        return Err("Could not extract the Node.js runtime.".into());
    }
    let versions = root.join("versions");
    fs::create_dir_all(&versions).map_err(|e| e.to_string())?;
    let installed = versions.join(version);
    if installed.exists() {
        fs::remove_dir_all(&installed).map_err(|e| e.to_string())?;
    }
    fs::rename(&stage, &installed).map_err(|e| e.to_string())?;
    fs::write(root.join("latest-lts"), version).map_err(|e| e.to_string())?;
    Ok(installed.join("bin/node"))
}

fn parse_ffmpeg_url(url: &str) -> Option<(String, String)> {
    let u = reqwest::Url::parse(url).ok()?;
    if u.host_str()? != "ffmpeg.martin-riedl.de" {
        return None;
    }
    let p: Vec<_> = u.path_segments()?.collect();
    if p.len() < 5 || p[1] != "macos" || p[2] != "arm64" || p.last()? != &"ffmpeg.zip" {
        return None;
    }
    let version = p[p.len() - 2].rsplit('_').next()?.to_string();
    if !version
        .split('.')
        .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    Some((version, url.to_string()))
}

fn latest_ffmpeg(client: &Client) -> Result<(String, String), String> {
    let response = client
        .head(FFMPEG_REDIRECT)
        .timeout(Duration::from_secs(30))
        .send();
    if let Ok(r) = response {
        if r.status().is_success() {
            if let Some(v) = parse_ffmpeg_url(r.url().as_str()) {
                return Ok(v);
            }
        }
    }
    let r = client
        .get(FFMPEG_REDIRECT)
        .header("Range", "bytes=0-0")
        .timeout(Duration::from_secs(120))
        .send()
        .map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(format!(
            "Could not resolve FFmpeg release (HTTP {}).",
            r.status()
        ));
    }
    let resolved = r.url().as_str().to_string();
    parse_ffmpeg_url(&resolved)
        .ok_or_else(|| "Could not resolve a valid Apple Silicon FFmpeg release URL.".into())
}

fn safe_zip_path(s: &str) -> bool {
    let p = Path::new(s);
    !s.is_empty() && !p.is_absolute() && p.components().all(|c| matches!(c, Component::Normal(_)))
}

fn ffmpeg_archive_entry(listing: &str) -> Option<&str> {
    listing.lines().find(|entry| {
        safe_zip_path(entry) && Path::new(entry).file_name().is_some_and(|n| n == "ffmpeg")
    })
}

fn node_checksum(text: &str, archive_name: &str) -> Option<String> {
    text.lines()
        .find(|line| line.ends_with(&format!("  {archive_name}")))
        .and_then(|line| line.split_whitespace().next())
        .filter(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_string)
}

fn ffmpeg_checksum(text: &str) -> Option<String> {
    text.split_whitespace()
        .find(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_string)
}

fn ffmpeg_install(
    client: &Client,
    version: &str,
    url: &str,
    root: &Path,
    reporter: Reporter<'_>,
) -> Result<PathBuf, String> {
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let archive = download(client, url, &format!("FFmpeg {version}"), reporter)?;
    let result = (|| {
        let hash = get(client, &format!("{url}.sha256"))?
            .text()
            .map_err(|e| e.to_string())?;
        let expected = ffmpeg_checksum(&hash)
            .ok_or("The FFmpeg checksum file did not contain a SHA-256 hash.")?;
        install_ffmpeg_archive(version, root, &archive, &expected, reporter)
    })();
    let _ = fs::remove_file(archive);
    result
}

fn install_ffmpeg_archive(
    version: &str,
    root: &Path,
    archive: &Path,
    expected_checksum: &str,
    reporter: Reporter<'_>,
) -> Result<PathBuf, String> {
    if !sha256(archive)?.eq_ignore_ascii_case(expected_checksum) {
        return Err("FFmpeg archive checksum verification failed.".into());
    }
    let listing = Command::new("/usr/bin/unzip")
        .args(["-Z1", archive.to_str().ok_or("Invalid archive path")?])
        .output()
        .map_err(|e| e.to_string())?;
    if !listing.status.success() {
        return Err("Could not inspect the FFmpeg archive.".into());
    }
    let listing = String::from_utf8_lossy(&listing.stdout);
    let entry = ffmpeg_archive_entry(&listing)
        .ok_or("FFmpeg archive did not contain a safe ffmpeg executable.")?;
    report(
        reporter,
        &format!("Installing FFmpeg {version}…"),
        "Extracting the verified runtime.",
    );
    let stage = root.join(format!(".install-{}", uuid()));
    fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    let result = (|| {
        let binary = stage.join("ffmpeg");
        let output = File::create(&binary).map_err(|e| e.to_string())?;
        let status = Command::new("/usr/bin/unzip")
            .args(["-p", archive.to_str().ok_or("Invalid archive path")?, entry])
            .stdout(Stdio::from(output))
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("Could not extract FFmpeg.".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&binary, fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
        if !Command::new(&binary)
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| e.to_string())?
            .success()
        {
            return Err("The downloaded FFmpeg binary could not run.".into());
        }
        let versions = root.join("versions");
        fs::create_dir_all(&versions).map_err(|e| e.to_string())?;
        let installed = versions.join(version);
        if installed.exists() {
            fs::remove_dir_all(&installed).map_err(|e| e.to_string())?;
        }
        fs::rename(&stage, &installed).map_err(|e| e.to_string())?;
        fs::write(root.join("latest-release"), version).map_err(|e| e.to_string())?;
        Ok(installed.join("ffmpeg"))
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&stage);
    }
    result
}

pub fn prepare_macos(
    paths: &SetupPaths,
    launcher: &Path,
    host_script: &Path,
    reporter: Reporter<'_>,
) -> Result<SetupResult, String> {
    fs::create_dir_all(&paths.captures).map_err(|e| e.to_string())?;
    fs::create_dir_all(&paths.logs.parent().ok_or("Invalid log directory")?)
        .map_err(|e| e.to_string())?;
    install_extension(&paths.extension)?;
    append_log(&paths.logs, "Preparing Chrome Native Messaging host.");
    let client = client()?;
    let node_root = paths.app_support.join("Node");
    let ffmpeg_root = paths.app_support.join("FFmpeg");
    report(
        reporter,
        "Checking for the latest Node.js LTS…",
        "Connecting to the official Node.js release service.",
    );
    let (node, node_version, mut note) = match latest_node(&client) {
        Ok(v) => match cached(&node_root, "latest-lts", valid_node, "bin/node")
            .filter(|(_, cv)| cv == &v)
        {
            Some((p, _)) => (p, v, None),
            None => (node_install(&client, &v, &node_root, reporter)?, v, None),
        },
        Err(e) => match cached(&node_root, "latest-lts", valid_node, "bin/node") {
            Some((p, v)) => {
                append_log(&paths.logs, &format!("Node.js update check failed: {e}"));
                (
                    p,
                    v.clone(),
                    Some(format!(
                        "Could not check for a Node.js update. Using cached {v}."
                    )),
                )
            }
            None => return Err(e),
        },
    };
    report(
        reporter,
        "Checking for the latest FFmpeg release…",
        "Connecting to the Apple Silicon FFmpeg build provider.",
    );
    let (ffmpeg, ffmpeg_version) = match latest_ffmpeg(&client) {
        Ok((version, url)) => match cached(
            &ffmpeg_root,
            "latest-release",
            valid_ffmpeg_version,
            "ffmpeg",
        )
        .filter(|(_, cv)| cv == &version)
        {
            Some((p, _)) => (p, version),
            None => (
                ffmpeg_install(&client, &version, &url, &ffmpeg_root, reporter)?,
                version,
            ),
        },
        Err(e) => match cached(
            &ffmpeg_root,
            "latest-release",
            valid_ffmpeg_version,
            "ffmpeg",
        ) {
            Some((p, v)) => {
                append_log(&paths.logs, &format!("FFmpeg update check failed: {e}"));
                note = Some(
                    format!(
                        "{} Could not check for an FFmpeg update. Using cached {v}.",
                        note.unwrap_or_default()
                    )
                    .trim()
                    .to_string(),
                );
                (p, v)
            }
            None => return Err(e),
        },
    };
    if !node.is_file() || !ffmpeg.is_file() || !launcher.is_file() || !host_script.is_file() {
        return Err("The host launcher or a managed runtime is missing.".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut p = fs::metadata(launcher)
            .map_err(|e| e.to_string())?
            .permissions();
        p.set_mode(0o755);
        fs::set_permissions(launcher, p).map_err(|e| e.to_string())?;
    }
    let host_dir = paths
        .home
        .join("Library/Application Support/Google/Chrome/NativeMessagingHosts");
    fs::create_dir_all(&host_dir).map_err(|e| e.to_string())?;
    let manifest = host_dir.join("com.videodownloadest.host.json");
    let body = native_host_manifest(launcher);
    fs::write(
        &manifest,
        serde_json::to_vec_pretty(&body).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    append_log(&paths.logs, &format!("Registered Chrome Native Messaging host at {}. Node.js {node_version}; FFmpeg {ffmpeg_version}.",manifest.display()));
    Ok(SetupResult {
        node_version,
        ffmpeg_version,
        note,
    })
}

fn install_extension(target: &Path) -> Result<(), String> {
    let resources = resource_root();
    let bundled =
        bundled_extension_dir(&resources).ok_or("The bundled Chrome extension is missing.")?;
    install_extension_from(&bundled, target)
}

fn bundled_extension_dir(resources: &Path) -> Option<PathBuf> {
    ["Extension", "extension"]
        .into_iter()
        .map(|directory| resources.join(directory))
        .find(|directory| directory.join("manifest.json").is_file())
}

fn install_extension_from(bundled: &Path, target: &Path) -> Result<(), String> {
    if !bundled.join("manifest.json").is_file() {
        return Err("The bundled Chrome extension is missing.".into());
    }
    fs::create_dir_all(target).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(target).map_err(|e| e.to_string())? {
        let p = entry.map_err(|e| e.to_string())?.path();
        if p.is_file() {
            fs::remove_file(p).map_err(|e| e.to_string())?;
        }
    }
    for entry in fs::read_dir(&bundled).map_err(|e| e.to_string())? {
        let p = entry.map_err(|e| e.to_string())?.path();
        if p.is_file() {
            fs::copy(
                &p,
                target.join(p.file_name().ok_or("Invalid extension file")?),
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn native_host_manifest(launcher: &Path) -> serde_json::Value {
    serde_json::json!({
        "name": "com.videodownloadest.host",
        "description": "Video Downloadest capture host",
        "path": launcher,
        "type": "stdio",
        "allowed_origins": [format!("chrome-extension://{EXTENSION_ID}/")]
    })
}

pub fn resource_root() -> PathBuf {
    let override_path = std::env::var_os("VIDEO_DOWNLOADEST_RESOURCES").map(PathBuf::from);
    #[cfg(windows)]
    let default_path = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."));
    #[cfg(not(windows))]
    let default_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    override_path.unwrap_or(default_path)
}

#[cfg(test)]
fn resource_root_for(override_path: Option<PathBuf>) -> PathBuf {
    override_path.unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

pub fn append_log(path: &Path, message: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[{}] {message}", chrono_like_time());
    }
}
fn chrono_like_time() -> String {
    format!(
        "unix:{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_dir() -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "videodownloadest-rust-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).expect("create temporary test directory");
        path
    }

    #[cfg(target_os = "macos")]
    fn make_ffmpeg_archive(root: &Path, script: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;

        let source = root.join("ffmpeg-source/ffmpeg-macos/bin");
        fs::create_dir_all(&source).unwrap();
        let binary = source.join("ffmpeg");
        fs::write(&binary, script).unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();
        let archive = root.join("ffmpeg.zip");
        let status = Command::new("/usr/bin/zip")
            .args(["-q", "-r", archive.to_str().unwrap(), "ffmpeg-macos"])
            .current_dir(root.join("ffmpeg-source"))
            .status()
            .unwrap();
        assert!(status.success(), "create FFmpeg ZIP fixture");
        archive
    }

    #[test]
    fn macos_paths_use_expected_locations() {
        let paths = SetupPaths::macos(Path::new("/Users/example"));

        assert_eq!(paths.home, PathBuf::from("/Users/example"));
        assert_eq!(
            paths.app_support,
            PathBuf::from("/Users/example/Library/Application Support/Video Downloadest")
        );
        assert_eq!(paths.extension, paths.app_support.join("Extension"));
        assert_eq!(
            paths.captures,
            PathBuf::from("/Users/example/Videos/Video Downloadest/completed")
        );
        assert_eq!(
            paths.logs,
            PathBuf::from("/Users/example/Library/Logs/Video Downloadest/native-host.log")
        );
    }

    #[test]
    fn node_versions_require_three_numeric_parts() {
        for version in ["v22.13.1", "22.13.1", "0.1.0"] {
            assert!(valid_node(version), "expected {version} to be valid");
        }
        for version in ["", "v22.13", "22.13.1-rc.1", "22.x.1", "22.13.1.0"] {
            assert!(!valid_node(version), "expected {version} to be invalid");
        }
    }

    #[test]
    fn ffmpeg_cache_versions_allow_safe_labels_only() {
        assert!(valid_ffmpeg_version("2026.10.1-abc_build"));
        assert!(!valid_ffmpeg_version(""));
        assert!(!valid_ffmpeg_version("../bin/ffmpeg"));
        assert!(!valid_ffmpeg_version("version with spaces"));
        assert!(!valid_ffmpeg_version(&"v".repeat(80)));
    }

    #[test]
    fn node_index_selects_first_valid_apple_silicon_lts_release() {
        let index = br#"[
            {"version":"v26.1.0","lts":false,"files":["osx-arm64-tar"]},
            {"version":"../v24.12.0","lts":"Krypton","files":["osx-arm64-tar"]},
            {"version":"v24.11.0","lts":"Krypton","files":["linux-arm64"]},
            {"version":"v24.10.1","lts":"Krypton","files":["osx-arm64-tar"]},
            {"version":"v22.21.1","lts":"Jod","files":["osx-arm64-tar"]}
        ]"#;

        assert_eq!(parse_latest_node_index(index).unwrap(), "v24.10.1");
    }

    #[test]
    fn node_index_reports_invalid_json_and_missing_compatible_release() {
        assert!(parse_latest_node_index(b"not JSON").is_err());
        let index = br#"[
            {"version":"v24.11.0","lts":"Krypton","files":["linux-arm64"]}
        ]"#;

        assert_eq!(
            parse_latest_node_index(index).unwrap_err(),
            "Could not find an Apple Silicon Node.js LTS release."
        );
    }

    #[test]
    fn ffmpeg_redirect_parser_accepts_only_expected_host_and_version_path() {
        let url = "https://ffmpeg.martin-riedl.de/download/macos/arm64/build_7.1.2/ffmpeg.zip";
        assert_eq!(parse_ffmpeg_url(url), Some(("7.1.2".into(), url.into())));
        assert!(parse_ffmpeg_url(
            "https://example.com/download/macos/arm64/build_7.1.2/ffmpeg.zip"
        )
        .is_none());
        assert!(parse_ffmpeg_url(
            "https://ffmpeg.martin-riedl.de/download/windows/arm64/build_7.1.2/ffmpeg.zip"
        )
        .is_none());
        assert!(parse_ffmpeg_url(
            "https://ffmpeg.martin-riedl.de/download/macos/arm64/build_latest/ffmpeg.zip"
        )
        .is_none());
    }

    #[test]
    fn archive_paths_reject_absolute_and_parent_components() {
        assert!(safe_zip_path("ffmpeg-macos/ffmpeg"));
        assert!(safe_zip_path("ffmpeg"));
        assert!(!safe_zip_path("../ffmpeg"));
        assert!(!safe_zip_path("nested/../../ffmpeg"));
        assert!(!safe_zip_path("/tmp/ffmpeg"));
        assert!(!safe_zip_path(""));
    }

    #[test]
    fn ffmpeg_zip_listing_selects_only_a_safe_ffmpeg_executable() {
        let listing = "../outside/ffmpeg\n/absolute/ffmpeg\nreadme.txt\nrelease/bin/ffmpeg\n";
        assert_eq!(ffmpeg_archive_entry(listing), Some("release/bin/ffmpeg"));
        assert_eq!(ffmpeg_archive_entry("../ffmpeg\nffmpeg-helper\n"), None);
    }

    #[test]
    fn checksum_parsers_match_the_requested_archive_and_require_sha256() {
        let hash = "A".repeat(64);
        let other_hash = "0".repeat(64);
        let text =
            format!("{other_hash}  other.tar.xz\n{hash}  node-v24.11.1-darwin-arm64.tar.xz\n");

        assert_eq!(
            node_checksum(&text, "node-v24.11.1-darwin-arm64.tar.xz"),
            Some(hash.clone())
        );
        assert_eq!(node_checksum(&text, "missing.tar.xz"), None);
        assert_eq!(
            node_checksum(
                "short  node-v24.11.1-darwin-arm64.tar.xz",
                "node-v24.11.1-darwin-arm64.tar.xz"
            ),
            None
        );
        assert_eq!(
            ffmpeg_checksum(&format!("SHA256 (ffmpeg.zip) = {hash}")),
            Some(hash)
        );
        assert_eq!(ffmpeg_checksum("no SHA-256 value here"), None);
    }

    #[test]
    fn cache_requires_a_valid_version_and_existing_binary() {
        let root = temp_dir();
        let binary = root.join("versions/22.13.1/bin/node");
        fs::create_dir_all(binary.parent().expect("binary parent")).unwrap();
        fs::write(&binary, b"node").unwrap();
        fs::write(root.join("latest-lts"), "22.13.1\n").unwrap();

        assert_eq!(
            cached(&root, "latest-lts", valid_node, "bin/node"),
            Some((binary, "22.13.1".into()))
        );

        fs::write(root.join("latest-lts"), "not-a-version").unwrap();
        assert!(cached(&root, "latest-lts", valid_node, "bin/node").is_none());
        fs::write(root.join("latest-lts"), "22.13.2").unwrap();
        assert!(cached(&root, "latest-lts", valid_node, "bin/node").is_none());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sha256_reads_file_contents() {
        let root = temp_dir();
        let file = root.join("checksum-input");
        fs::write(&file, b"hello").unwrap();

        assert_eq!(
            sha256(&file).unwrap(),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn verified_node_archive_installs_runtime_and_updates_version_pointer() {
        use std::os::unix::fs::PermissionsExt;

        let root = temp_dir();
        let source = root.join("source");
        let version = "v24.11.1";
        let package = source.join(format!("node-{version}-darwin-arm64"));
        let binary = package.join("bin/node");
        fs::create_dir_all(binary.parent().unwrap()).unwrap();
        fs::write(&binary, b"fixture node executable").unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(package.join("LICENSE"), b"fixture license").unwrap();
        let archive = root.join("node.tar.xz");
        let status = Command::new("/usr/bin/tar")
            .args([
                "-cJf",
                archive.to_str().unwrap(),
                "-C",
                source.to_str().unwrap(),
                &format!("node-{version}-darwin-arm64"),
            ])
            .status()
            .unwrap();
        assert!(
            status.success(),
            "create compressed Node.js fixture archive"
        );
        let checksum = sha256(&archive).unwrap();
        let install_root = root.join("managed/Node");
        let mut updates = Vec::new();

        let installed_binary =
            install_node_archive(version, &install_root, &archive, &checksum, &mut |update| {
                updates.push(update)
            })
            .unwrap();

        assert_eq!(
            installed_binary,
            install_root.join("versions/v24.11.1/bin/node")
        );
        assert_eq!(
            fs::read(&installed_binary).unwrap(),
            b"fixture node executable"
        );
        assert_eq!(
            fs::read(install_root.join("versions/v24.11.1/LICENSE")).unwrap(),
            b"fixture license"
        );
        assert_eq!(
            fs::read_to_string(install_root.join("latest-lts")).unwrap(),
            version
        );
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].status, "Installing Node.js v24.11.1…");
        assert_eq!(updates[0].progress, None);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn node_archive_install_rejects_bad_checksum_before_extracting() {
        let root = temp_dir();
        let archive = root.join("node.tar.xz");
        fs::write(&archive, b"not a real archive").unwrap();
        let install_root = root.join("managed/Node");
        let mut updates = Vec::new();

        assert_eq!(
            install_node_archive(
                "v24.11.1",
                &install_root,
                &archive,
                &"0".repeat(64),
                &mut |update| updates.push(update)
            )
            .unwrap_err(),
            "Node.js archive checksum verification failed."
        );
        assert!(updates.is_empty());
        assert!(!install_root.exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn verified_ffmpeg_archive_installs_executable_and_version_pointer() {
        use std::os::unix::fs::PermissionsExt;

        let root = temp_dir();
        let archive = make_ffmpeg_archive(&root, "#!/bin/sh\n[ \"$1\" = \"-version\" ]\n");
        let checksum = sha256(&archive).unwrap();
        let install_root = root.join("managed/FFmpeg");
        let mut updates = Vec::new();

        let installed = install_ffmpeg_archive(
            "2026.10.1",
            &install_root,
            &archive,
            &checksum,
            &mut |update| updates.push(update),
        )
        .unwrap();

        assert_eq!(installed, install_root.join("versions/2026.10.1/ffmpeg"));
        assert_eq!(
            fs::read_to_string(&installed).unwrap(),
            "#!/bin/sh\n[ \"$1\" = \"-version\" ]\n"
        );
        assert_eq!(
            fs::metadata(&installed).unwrap().permissions().mode() & 0o777,
            0o755
        );
        assert_eq!(
            fs::read_to_string(install_root.join("latest-release")).unwrap(),
            "2026.10.1"
        );
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].status, "Installing FFmpeg 2026.10.1…");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ffmpeg_archive_install_rejects_bad_checksum_before_inspection() {
        let root = temp_dir();
        let archive = root.join("ffmpeg.zip");
        fs::write(&archive, b"not a ZIP archive").unwrap();
        let install_root = root.join("managed/FFmpeg");
        let mut updates = Vec::new();

        assert_eq!(
            install_ffmpeg_archive(
                "2026.10.1",
                &install_root,
                &archive,
                &"0".repeat(64),
                &mut |update| updates.push(update)
            )
            .unwrap_err(),
            "FFmpeg archive checksum verification failed."
        );
        assert!(updates.is_empty());
        assert!(!install_root.exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn ffmpeg_archive_install_rejects_nonworking_binary_and_cleans_stage() {
        let root = temp_dir();
        let archive = make_ffmpeg_archive(&root, "#!/bin/sh\nexit 1\n");
        let checksum = sha256(&archive).unwrap();
        let install_root = root.join("managed/FFmpeg");
        let mut updates = Vec::new();

        assert_eq!(
            install_ffmpeg_archive(
                "2026.10.1",
                &install_root,
                &archive,
                &checksum,
                &mut |update| updates.push(update)
            )
            .unwrap_err(),
            "The downloaded FFmpeg binary could not run."
        );
        let entries = fs::read_dir(&install_root)
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert!(
            entries.is_empty(),
            "failed install must not leave a staged runtime"
        );
        assert_eq!(updates.len(), 1);
        assert!(!install_root.join("latest-release").exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn extension_install_copies_bundle_and_removes_stale_files() {
        let root = temp_dir();
        let bundled = root.join("bundle");
        let target = root.join("installed");
        fs::create_dir_all(&bundled).unwrap();
        fs::create_dir_all(&target).unwrap();
        fs::write(bundled.join("manifest.json"), b"{\"manifest_version\":3}").unwrap();
        fs::write(bundled.join("content.js"), b"current extension script").unwrap();
        fs::write(target.join("old.js"), b"stale script").unwrap();

        install_extension_from(&bundled, &target).unwrap();

        assert_eq!(
            fs::read(target.join("manifest.json")).unwrap(),
            b"{\"manifest_version\":3}"
        );
        assert_eq!(
            fs::read(target.join("content.js")).unwrap(),
            b"current extension script"
        );
        assert!(!target.join("old.js").exists());
        let installed_files = fs::read_dir(&target)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<std::collections::HashSet<_>>();
        let expected_files = ["manifest.json", "content.js"]
            .into_iter()
            .map(std::ffi::OsString::from)
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(installed_files, expected_files);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn extension_install_requires_manifest_before_creating_target() {
        let root = temp_dir();
        let bundled = root.join("bundle");
        let target = root.join("installed");
        fs::create_dir_all(&bundled).unwrap();

        assert_eq!(
            install_extension_from(&bundled, &target).unwrap_err(),
            "The bundled Chrome extension is missing."
        );
        assert!(!target.exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn bundled_extension_prefers_packaged_name_and_supports_checkout_name() {
        let root = temp_dir();
        let packaged_root = root.join("packaged");
        let checkout_root = root.join("checkout");
        let packaged = packaged_root.join("Extension");
        let checkout = checkout_root.join("extension");
        fs::create_dir_all(&packaged).unwrap();
        fs::create_dir_all(&checkout).unwrap();
        fs::write(packaged.join("manifest.json"), b"{}").unwrap();
        fs::write(checkout.join("manifest.json"), b"{}").unwrap();

        assert_eq!(bundled_extension_dir(&packaged_root), Some(packaged));
        assert!(bundled_extension_dir(&checkout_root)
            .is_some_and(|directory| directory.join("manifest.json").is_file()));
        assert_eq!(bundled_extension_dir(&root), None);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn native_host_manifest_contains_chrome_protocol_fields() {
        let launcher = Path::new("/Users/example/Video Downloadest/native-host-launcher.sh");
        let manifest = native_host_manifest(launcher);

        assert_eq!(manifest["name"], "com.videodownloadest.host");
        assert_eq!(manifest["description"], "Video Downloadest capture host");
        assert_eq!(manifest["path"], launcher.to_str().unwrap());
        assert_eq!(manifest["type"], "stdio");
        assert_eq!(
            manifest["allowed_origins"],
            serde_json::json!([format!("chrome-extension://{EXTENSION_ID}/")])
        );
    }

    #[test]
    fn resource_root_honors_bundle_override_and_defaults_to_repo_root() {
        let override_path = PathBuf::from("/Applications/Video Downloadest.app/Contents/Resources");
        assert_eq!(
            resource_root_for(Some(override_path.clone())),
            override_path
        );
        assert_eq!(
            resource_root_for(None),
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
        );
    }

    #[test]
    fn append_log_creates_parent_and_appends_timestamped_messages() {
        let root = temp_dir();
        let path = root.join("nested/logs/host.log");

        append_log(&path, "first setup event");
        append_log(&path, "second setup event");

        let contents = fs::read_to_string(&path).unwrap();
        let lines = contents.lines().collect::<Vec<_>>();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("[unix:"));
        assert!(lines[0].ends_with("] first setup event"));
        assert!(lines[1].starts_with("[unix:"));
        assert!(lines[1].ends_with("] second setup event"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn http_status_validation_accepts_success_and_describes_failures() {
        assert_eq!(ensure_success(StatusCode::OK), Ok(()));
        assert_eq!(
            ensure_success(StatusCode::SERVICE_UNAVAILABLE).unwrap_err(),
            "Request returned HTTP 503 Service Unavailable."
        );
    }

    struct LimitedReader<R> {
        inner: R,
        max_chunk: usize,
    }

    impl<R: Read> Read for LimitedReader<R> {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let limit = buffer.len().min(self.max_chunk);
            self.inner.read(&mut buffer[..limit])
        }
    }

    #[test]
    fn stream_download_writes_all_bytes_and_reports_each_chunk_progress() {
        let bytes = b"abcdefgh";
        let mut input = LimitedReader {
            inner: std::io::Cursor::new(bytes),
            max_chunk: 3,
        };
        let mut output = Vec::new();
        let mut updates = Vec::new();

        stream_download(
            &mut input,
            Some(bytes.len() as u64),
            &mut output,
            "runtime",
            &mut |update| updates.push(update),
        )
        .unwrap();

        assert_eq!(output, bytes);
        assert_eq!(updates.len(), 3);
        assert_eq!(
            updates
                .iter()
                .map(|update| update.progress.unwrap())
                .collect::<Vec<_>>(),
            vec![0.375, 0.75, 1.0]
        );
        assert!(updates
            .iter()
            .all(|update| update.status == "Downloading runtime…"));
    }

    #[test]
    fn stream_download_reports_no_percentage_for_unknown_total() {
        let bytes = b"runtime bytes";
        let mut input = std::io::Cursor::new(bytes);
        let mut output = Vec::new();
        let mut updates = Vec::new();

        stream_download(&mut input, None, &mut output, "runtime", &mut |update| {
            updates.push(update)
        })
        .unwrap();

        assert_eq!(output, bytes);
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].progress, None);
    }

    #[test]
    fn report_clears_download_specific_fields() {
        let mut updates = Vec::new();
        report(
            &mut |update| updates.push(update),
            "Preparing host",
            "Checking installation",
        );

        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].status, "Preparing host");
        assert_eq!(updates[0].detail, "Checking installation");
        assert_eq!(updates[0].download, None);
        assert_eq!(updates[0].progress, None);
    }
}
