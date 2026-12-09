use super::*;

const NODE_INDEX: &str = "https://nodejs.org/dist/index.json";
const FFMPEG_PAGE: &str = "https://www.gyan.dev/ffmpeg/builds/";

fn node_release(client: &Client) -> Result<String, String> {
    #[derive(Deserialize)]
    struct Release {
        version: String,
        lts: Option<serde_json::Value>,
        files: Vec<String>,
    }
    let bytes = get(client, NODE_INDEX)?
        .bytes()
        .map_err(|e| e.to_string())?;
    let releases: Vec<Release> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    releases
        .into_iter()
        .find(|r| {
            matches!(r.lts, Some(serde_json::Value::String(_)))
                && r.files.iter().any(|f| f == "win-x64-zip")
                && valid_node(&r.version)
        })
        .map(|r| r.version)
        .ok_or_else(|| "Could not find a Windows x64 Node.js LTS release.".into())
}

fn cached_windows(
    root: &Path,
    pointer: &str,
    valid: impl Fn(&str) -> bool,
    binary: &str,
) -> Option<(PathBuf, String)> {
    let version = fs::read_to_string(root.join(pointer))
        .ok()?
        .trim()
        .to_string();
    if !valid(&version) {
        return None;
    }
    let path = root.join("versions").join(&version).join(binary);
    path.is_file().then_some((path, version))
}

fn extract_entry<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    suffix: &str,
    destination: &Path,
) -> Result<bool, String> {
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().replace('\\', "/");
        if !name.ends_with(suffix) {
            continue;
        }
        if !safe_zip_path(&name) {
            continue;
        }
        let mut out = File::create(destination).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        return Ok(true);
    }
    Ok(false)
}

fn install_zip_runtime(
    version: &str,
    root: &Path,
    archive: &Path,
    expected: &str,
    binaries: &[(&str, &str)],
    reporter: Reporter<'_>,
    label: &str,
) -> Result<Vec<PathBuf>, String> {
    if !sha256(archive)?.eq_ignore_ascii_case(expected) {
        return Err(format!("{label} archive checksum verification failed."));
    }
    report(
        reporter,
        &format!("Installing {label} {version}…"),
        "Extracting the verified runtime.",
    );
    let stage = root.join(format!(".install-{}", uuid()));
    fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    let result = (|| {
        let file = File::open(archive).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        for (suffix, name) in binaries {
            if !extract_entry(&mut zip, suffix, &stage.join(name))? {
                return Err(format!("{label} archive did not contain {name}."));
            }
        }
        let versions = root.join("versions");
        fs::create_dir_all(&versions).map_err(|e| e.to_string())?;
        let installed = versions.join(version);
        if installed.exists() {
            fs::remove_dir_all(&installed).map_err(|e| e.to_string())?;
        }
        fs::rename(&stage, &installed).map_err(|e| e.to_string())?;
        let pointer = if label == "Node.js" {
            "latest-lts"
        } else {
            "latest-release"
        };
        fs::write(root.join(pointer), version).map_err(|e| e.to_string())?;
        Ok(binaries
            .iter()
            .map(|(_, name)| installed.join(name))
            .collect())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&stage);
    }
    result
}

fn node_install(
    client: &Client,
    version: &str,
    root: &Path,
    reporter: Reporter<'_>,
) -> Result<PathBuf, String> {
    let name = format!("node-{version}-win-x64.zip");
    let archive = download(
        client,
        &format!("https://nodejs.org/dist/{version}/{name}"),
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
        let expected = node_checksum(&checksums, &name)
            .ok_or("Official checksum list did not contain the archive.")?;
        Ok(install_zip_runtime(
            version,
            root,
            &archive,
            &expected,
            &[("/node.exe", "node.exe")],
            reporter,
            "Node.js",
        )?
        .remove(0))
    })();
    let _ = fs::remove_file(archive);
    result
}

fn ffmpeg_release(client: &Client) -> Result<(String, String), String> {
    let html = get(client, FFMPEG_PAGE)?
        .text()
        .map_err(|e| e.to_string())?;
    let marker = "ffmpeg-release-essentials.zip";
    let start = html
        .find(marker)
        .ok_or("Could not find the latest FFmpeg Windows essentials build.")?;
    let before = &html[..start];
    let href_start = before
        .rfind("href=")
        .ok_or("FFmpeg download link was malformed.")?
        + 5;
    let quote = before
        .as_bytes()
        .get(href_start)
        .copied()
        .ok_or("FFmpeg download link was malformed.")? as char;
    let full_start = href_start + usize::from(quote == '\'' || quote == '"');
    let relative = &html[full_start..start + marker.len()];
    let end = relative.find(quote).unwrap_or(relative.len());
    let url = reqwest::Url::parse(FFMPEG_PAGE)
        .and_then(|u| u.join(&relative[..end]))
        .map_err(|e| e.to_string())?
        .to_string();
    let version = get(client, &format!("{url}.ver"))?
        .text()
        .map_err(|e| e.to_string())?;
    let version: String = version
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "._-".contains(*c))
        .collect();
    if !valid_ffmpeg_version(&version) {
        return Err("The FFmpeg version file contained an invalid version.".into());
    }
    Ok((version, url))
}

fn ffmpeg_install(
    client: &Client,
    version: &str,
    url: &str,
    root: &Path,
    reporter: Reporter<'_>,
) -> Result<PathBuf, String> {
    let archive = download(client, url, &format!("FFmpeg {version}"), reporter)?;
    let result = (|| {
        let hash = get(client, &format!("{url}.sha256"))?
            .text()
            .map_err(|e| e.to_string())?;
        let expected = ffmpeg_checksum(&hash)
            .ok_or("The FFmpeg checksum file did not contain a SHA-256 hash.")?;
        let paths = install_zip_runtime(
            version,
            root,
            &archive,
            &expected,
            &[("/bin/ffmpeg.exe", "ffmpeg.exe")],
            reporter,
            "FFmpeg",
        )?;
        if !Command::new(&paths[0])
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| e.to_string())?
            .success()
        {
            return Err("The downloaded FFmpeg binary could not run.".into());
        }
        Ok(paths.into_iter().next().unwrap())
    })();
    let _ = fs::remove_file(archive);
    result
}

pub fn prepare_windows(paths: &SetupPaths, reporter: Reporter<'_>) -> Result<SetupResult, String> {
    fs::create_dir_all(&paths.captures).map_err(|e| e.to_string())?;
    fs::create_dir_all(paths.logs.parent().ok_or("Invalid log directory")?)
        .map_err(|e| e.to_string())?;
    install_extension(&paths.extension)?;
    let resources = resource_root();
    let host_dir = resources.join("NativeHost");
    let launcher = host_dir.join("VideoDownloadestNativeHost.exe");
    let script = host_dir.join("native-host.js");
    if !launcher.is_file() || !script.is_file() {
        return Err("The bundled Native Messaging host is missing.".into());
    }
    let client = client()?;
    report(
        reporter,
        "Checking for the latest Node.js LTS…",
        "Connecting to the official Node.js release service.",
    );
    let node_root = paths.app_support.join("Node");
    let (node, node_version, mut note) = match node_release(&client) {
        Ok(v) => match cached_windows(&node_root, "latest-lts", valid_node, "node.exe")
            .filter(|(_, x)| x == &v)
        {
            Some((p, _)) => (p, v, None),
            None => (node_install(&client, &v, &node_root, reporter)?, v, None),
        },
        Err(e) => match cached_windows(&node_root, "latest-lts", valid_node, "node.exe") {
            Some((p, v)) => (
                p.clone(),
                v.clone(),
                Some(format!(
                    "Could not check for a Node.js update. Using cached {v}."
                )),
            ),
            None => return Err(e),
        },
    };
    report(
        reporter,
        "Checking for the latest FFmpeg release…",
        "Connecting to the Windows FFmpeg build provider.",
    );
    let ffmpeg_root = paths.app_support.join("FFmpeg");
    let (ffmpeg, ffmpeg_version) = match ffmpeg_release(&client) {
        Ok((v, url)) => match cached_windows(
            &ffmpeg_root,
            "latest-release",
            valid_ffmpeg_version,
            "ffmpeg.exe",
        )
        .filter(|(_, x)| x == &v)
        {
            Some((p, _)) => (p, v),
            None => (
                ffmpeg_install(&client, &v, &url, &ffmpeg_root, reporter)?,
                v,
            ),
        },
        Err(e) => match cached_windows(
            &ffmpeg_root,
            "latest-release",
            valid_ffmpeg_version,
            "ffmpeg.exe",
        ) {
            Some((p, v)) => {
                append_log(&paths.logs, &format!("FFmpeg update check failed: {e}"));
                note = Some(
                    format!(
                        "{} Could not check for an FFmpeg update. Using cached {v}.",
                        note.take().unwrap_or_default()
                    )
                    .trim()
                    .to_string(),
                );
                (p, v)
            }
            None => return Err(e),
        },
    };
    let target = paths.app_support.join("NativeHost");
    fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(&host_dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.path().is_file() {
            fs::copy(entry.path(), target.join(entry.file_name())).map_err(|e| e.to_string())?;
        }
    }
    let installed_launcher = target.join("VideoDownloadestNativeHost.exe");
    fs::write(target.join("runtime.json"), serde_json::to_vec(&serde_json::json!({"node":node,"ffmpeg":ffmpeg,"dataDirectory":paths.captures,"logPath":paths.logs})).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    let manifest = target.join("com.videodownloadest.host.json");
    fs::write(
        &manifest,
        serde_json::to_vec_pretty(&native_host_manifest(&installed_launcher))
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let status = Command::new("reg.exe")
        .args([
            "add",
            r"HKCU\Software\Google\Chrome\NativeMessagingHosts\com.videodownloadest.host",
            "/ve",
            "/t",
            "REG_SZ",
            "/d",
            manifest.to_str().ok_or("Invalid manifest path")?,
            "/f",
        ])
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("Could not register the Chrome Native Messaging host.".into());
    }
    append_log(&paths.logs,&format!("Registered Chrome Native Messaging host. Node.js {node_version}; FFmpeg {ffmpeg_version}."));
    Ok(SetupResult {
        node_version,
        ffmpeg_version,
        note,
    })
}
