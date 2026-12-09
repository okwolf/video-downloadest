use serde_json::Value;
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    thread,
};

fn forward<R: Read, W: Write>(mut source: R, mut destination: W) -> io::Result<()> {
    let mut buffer = [0; 16 * 1024];
    loop {
        let count = source.read(&mut buffer)?;
        if count == 0 {
            return Ok(());
        }
        destination.write_all(&buffer[..count])?;
        // Chrome waits for complete Native Messaging frames; don't hold them in stdout's buffer.
        destination.flush()?;
    }
}

fn config_value<'a>(config: &'a Value, name: &str) -> Result<&'a str, String> {
    config
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Missing runtime setting: {name}"))
}

fn host_directory() -> Result<PathBuf, String> {
    env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "Could not determine the Native Messaging host directory.".into())
}

fn run() -> Result<ExitStatus, String> {
    let root = host_directory()?;
    let config: Value =
        serde_json::from_slice(&fs::read(root.join("runtime.json")).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let node = config_value(&config, "node")?;
    let data_directory = config_value(&config, "dataDirectory")?;
    let log_path = config_value(&config, "logPath")?;
    let ffmpeg = config_value(&config, "ffmpeg")?;
    let script = root.join("native-host.js");
    if !script.is_file() {
        return Err("The JavaScript Native Messaging host is missing.".into());
    }

    let mut child = Command::new(node)
        .arg(script)
        .current_dir(&root)
        .env("VIDEO_DOWNLOADEST_DATA_DIR", data_directory)
        .env("VIDEO_DOWNLOADEST_LOG_PATH", log_path)
        .env("FFMPEG_PATH", ffmpeg)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start the capture host: {e}"))?;

    let mut child_stdin = child
        .stdin
        .take()
        .ok_or("Could not open capture host stdin.")?;
    let input = thread::spawn(move || {
        let mut chrome = io::stdin().lock();
        let _ = io::copy(&mut chrome, &mut child_stdin);
        // Dropping child_stdin signals Chrome's disconnect to the Node host.
    });
    let mut child_stdout = child
        .stdout
        .take()
        .ok_or("Could not open capture host stdout.")?;
    let output = thread::spawn(move || {
        let mut chrome = io::stdout().lock();
        forward(&mut child_stdout, &mut chrome)
    });
    let mut child_stderr = child
        .stderr
        .take()
        .ok_or("Could not open capture host stderr.")?;
    let errors = thread::spawn(move || {
        let mut chrome = io::stderr().lock();
        forward(&mut child_stderr, &mut chrome)
    });

    let status = child.wait().map_err(|e| e.to_string())?;
    output
        .join()
        .map_err(|_| "Capture host stdout forwarding stopped unexpectedly.".to_string())?
        .map_err(|e| e.to_string())?;
    errors
        .join()
        .map_err(|_| "Capture host stderr forwarding stopped unexpectedly.".to_string())?
        .map_err(|e| e.to_string())?;
    // If Chrome disconnected, stdin forwarding is already complete. If the host exited
    // independently, leave the input thread detached so it cannot hold process shutdown.
    if input.is_finished() {
        let _ = input.join();
    }
    Ok(status)
}

fn main() {
    match run() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(error) => {
            let _ = writeln!(io::stderr(), "{error}");
            std::process::exit(1);
        }
    }
}
