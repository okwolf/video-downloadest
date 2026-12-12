using System.Diagnostics;
using Microsoft.Win32;
using System.IO.Compression;
using System.Net;
using System.Runtime.InteropServices;
using System.Threading;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Windows.Automation;
using VideoDownloadestCompanion.Core;

namespace VideoDownloadestCompanion;

internal static class Program
{
    [STAThread]
    private static void Main()
    {
        ApplicationConfiguration.Initialize();
        Application.Run(new CompanionForm());
    }
}

internal sealed class CompanionForm : Form
{
    private readonly Label stateLabel = new() { AutoSize = true, Font = new Font("Segoe UI", 11, FontStyle.Bold) };
    private readonly Label detailLabel = new() { AutoSize = false, Width = 510, Height = 48, ForeColor = Color.DimGray };
    private readonly Label extensionPath = new() { AutoSize = false, Width = 510, Height = 38, ForeColor = Color.DimGray };
    private readonly Label capturesPath = new() { AutoSize = false, Width = 510, Height = 38, ForeColor = Color.DimGray };
    private readonly Label downloadLabel = new() { AutoSize = true, ForeColor = Color.DimGray };
    private readonly ProgressBar progress = new() { Width = 510, Height = 12, Visible = false };
    private readonly Button startButton = new() { Text = "Retry setup", AutoSize = true, Visible = false };
    private readonly HttpClient http = new() { Timeout = TimeSpan.FromMinutes(5) };
    private readonly string dataDirectory = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.MyVideos), "Video Downloadest");
    private readonly string supportDirectory = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Video Downloadest");
    private readonly string extensionDirectory;
    private readonly string capturesDirectory;
    private readonly string nodeDirectory;
    private readonly string ffmpegDirectory;
    private readonly string logPath;
    private bool preparing;
    private string nodeVersion = "";
    private string ffmpegVersion = "";
    private string? launchNote;
    private CaptureLogForm? captureLogForm;
    private bool openingExtensionsPage;

    public CompanionForm()
    {
        Text = "Video Downloadest";
        Icon = System.Drawing.Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        StartPosition = FormStartPosition.CenterScreen;
        ClientSize = new Size(570, 650);
        MinimumSize = new Size(570, 650);
        Font = new Font("Segoe UI", 9);
        AutoScaleMode = AutoScaleMode.Font;

        capturesDirectory = Path.Combine(dataDirectory, "completed");
        nodeDirectory = Path.Combine(supportDirectory, "Node");
        ffmpegDirectory = Path.Combine(supportDirectory, "FFmpeg");
        logPath = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Video Downloadest", "Logs", "native-host.log");
        extensionDirectory = Path.Combine(supportDirectory, "Extension");
        Directory.CreateDirectory(capturesDirectory);
        Directory.CreateDirectory(Path.GetDirectoryName(logPath)!);

        var layout = new FlowLayoutPanel
        {
            Dock = DockStyle.Fill,
            FlowDirection = FlowDirection.TopDown,
            WrapContents = false,
            AutoScroll = true,
            Padding = new Padding(24),
            BackColor = SystemColors.Window
        };
        Controls.Add(layout);

        var menu = new MenuStrip();
        var help = new ToolStripMenuItem("&Help");
        help.DropDownItems.Add("&About Video Downloadest…", null, (_, _) => ShowAbout());
        menu.Items.Add(help);
        MainMenuStrip = menu;
        Controls.Add(menu);

        var header = new FlowLayoutPanel { Width = 510, Height = 52, WrapContents = false };
        var badge = new Label { Text = "●", ForeColor = Color.DarkOrange, Font = new Font("Segoe UI", 22, FontStyle.Bold), AutoSize = true, Margin = new Padding(0, 0, 14, 0) };
        header.Controls.Add(badge);
        var heading = new FlowLayoutPanel { FlowDirection = FlowDirection.TopDown, Width = 440, Height = 50, WrapContents = false };
        heading.Controls.Add(new Label { Text = "Video Downloadest", Font = new Font("Segoe UI", 16, FontStyle.Bold), AutoSize = true });
        heading.Controls.Add(stateLabel);
        header.Controls.Add(heading);
        layout.Controls.Add(header);
        layout.Controls.Add(detailLabel);
        layout.Controls.Add(downloadLabel);
        layout.Controls.Add(progress);
        layout.Controls.Add(new Label { Text = "────────────────────────────────────────────────────────", ForeColor = Color.LightGray, AutoSize = true, Margin = new Padding(0, 8, 0, 8) });

        layout.Controls.Add(new Label { Text = "Add the extension to Chrome", Font = new Font("Segoe UI", 11, FontStyle.Bold), AutoSize = true });
        layout.Controls.Add(new Label { Text = "1. Copy the extension path with the button below.\n2. Open chrome://extensions in Chrome and turn on Developer mode.\n3. Choose Load unpacked, paste the path into the folder picker, then select the folder.", Width = 510, Height = 64 });
        extensionPath.Text = extensionDirectory;
        layout.Controls.Add(extensionPath);
        var extensionButtons = new FlowLayoutPanel { Width = 520, Height = 36, WrapContents = false };
        extensionButtons.Controls.Add(Button("Open Chrome extensions", async () => await OpenExtensionsPageAsync()));
        extensionButtons.Controls.Add(Button("Show extension folder", () => ShellOpen(extensionDirectory)));
        extensionButtons.Controls.Add(Button("Copy folder path", CopyExtensionPath));
        layout.Controls.Add(extensionButtons);
        layout.Controls.Add(new Label { Text = "Chrome asks you to approve this local extension. This app does not change browser settings for you.", Width = 510, Height = 34, ForeColor = Color.DimGray });
        layout.Controls.Add(new Label { Text = "────────────────────────────────────────────────────────", ForeColor = Color.LightGray, AutoSize = true, Margin = new Padding(0, 6, 0, 8) });

        layout.Controls.Add(new Label { Text = "Saved videos", Font = new Font("Segoe UI", 11, FontStyle.Bold), AutoSize = true });
        capturesPath.Text = capturesDirectory;
        layout.Controls.Add(capturesPath);
        layout.Controls.Add(Button("Open folder", () => ShellOpen(capturesDirectory)));
        layout.Controls.Add(new Label { Text = "Node.js and FFmpeg are downloaded and updated by this app.", ForeColor = Color.DimGray, AutoSize = true, Margin = new Padding(0, 10, 0, 0) });
        var bottom = new FlowLayoutPanel { Width = 520, Height = 40, WrapContents = false, Margin = new Padding(0, 8, 0, 0) };
        bottom.Controls.Add(Button("Open capture logs", ShowCaptureLogs));
        startButton.Click += async (_, _) => await PrepareHostAsync();
        bottom.Controls.Add(startButton);
        layout.Controls.Add(bottom);

        Shown += async (_, _) => await PrepareHostAsync();
    }

    private void ShowAbout()
    {
        // ProductVersion comes from the release version embedded during publishing.
        // Keep source revision/build metadata out of the user-facing version.
        var version = Application.ProductVersion.Split('+')[0];
        MessageBox.Show(this, $"Video Downloadest\nVersion {version}",
            "About Video Downloadest", MessageBoxButtons.OK, MessageBoxIcon.Information);
    }

    private static Button Button(string text, Action action)
    {
        var button = new Button { Text = text, AutoSize = true, Height = 30, Margin = new Padding(0, 0, 8, 0) };
        button.Click += (_, _) => action();
        return button;
    }

    private string InstallExtension()
    {
        var bundled = Path.Combine(AppContext.BaseDirectory, "Extension");
        var target = Path.Combine(supportDirectory, "Extension");
        if (!File.Exists(Path.Combine(bundled, "manifest.json"))) throw new FileNotFoundException("The bundled Chrome extension is missing. Extract the complete companion zip before running the app.");
        Directory.CreateDirectory(target);
        foreach (var file in Directory.EnumerateFiles(target))
            if (!File.Exists(Path.Combine(bundled, Path.GetFileName(file)))) File.Delete(file);
        foreach (var file in Directory.EnumerateFiles(bundled)) File.Copy(file, Path.Combine(target, Path.GetFileName(file)), true);
        return target;
    }

    private async Task PrepareHostAsync()
    {
        if (preparing) return;
        preparing = true;
        launchNote = null;
        startButton.Visible = false;
        SetStatus("Checking for the latest Node.js LTS…", "Connecting to the official Node.js release service.");
        try
        {
            InstallExtension();
            string node;
            try
            {
                var release = await LatestNodeRelease();
                node = CachedNode(release.Version)?.Path ?? await DownloadNode(release);
                nodeVersion = release.Version;
            }
            catch (Exception ex)
            {
                AppendLog($"Node.js LTS update check failed: {ex.Message}");
                var cached = CachedNode(null);
                if (cached is null) throw;
                node = cached.Value.Path; nodeVersion = cached.Value.Version;
                launchNote = $"Could not check for a Node.js update. Using cached {nodeVersion}.";
            }

            string ffmpeg;
            try
            {
                SetStatus("Checking for the latest FFmpeg release…", "Connecting to the Windows build provider.");
                var release = await LatestFFmpegRelease();
                ffmpeg = CachedFFmpeg(release.Version)?.Path ?? await DownloadFFmpeg(release);
                ffmpegVersion = release.Version;
            }
            catch (Exception ex)
            {
                AppendLog($"FFmpeg update check failed: {ex.Message}");
                var cached = CachedFFmpeg(null);
                if (cached is null) throw;
                ffmpeg = cached.Value.Path; ffmpegVersion = cached.Value.Version;
                launchNote = string.Join(" ", new[] { launchNote, $"Could not check for an FFmpeg update. Using cached {ffmpegVersion}." }.Where(x => !string.IsNullOrWhiteSpace(x)));
            }
            RegisterNativeHost(node, ffmpeg);
            SetStatus("Ready to capture", $"{launchNote} Load or reload the extension, then reload the player page. You can close this app; Chrome starts the capture host when needed.");
        }
        catch (Exception ex)
        {
            AppendLog($"Native host setup failed: {ex}");
            SetStatus("Could not prepare the capture host", $"{ex.Message}\n\nCheck your internet connection, then choose Retry setup to retry. Open the logs for details.");
            startButton.Visible = true;
        }
        finally { preparing = false; }
    }

    private async Task<(string Version, string Archive)> LatestNodeRelease()
    {
        var json = await http.GetStringAsync("https://nodejs.org/dist/index.json");
        var release = CompanionCore.ParseNodeLtsReleaseIndex(json);
        return (release.Version, release.ArchiveName);
    }

    private (string Path, string Version)? CachedNode(string? version)
    {
        version ??= ReadVersion(Path.Combine(nodeDirectory, "latest-lts"));
        if (!CompanionCore.IsValidNodeVersion(version)) return null;
        var path = Path.Combine(nodeDirectory, "versions", version, "node.exe");
        return File.Exists(path) ? (path, version) : null;
    }

    private async Task<string> DownloadNode((string Version, string Archive) release)
    {
        SetStatus($"Downloading Node.js {release.Version} LTS…", "Downloading the official Windows x64 runtime and checking its SHA-256 checksum.");
        Directory.CreateDirectory(nodeDirectory);
        var baseUrl = $"https://nodejs.org/dist/{release.Version}/";
        var archive = await Download(baseUrl + release.Archive, $"Node.js {release.Version} LTS");
        var checksumText = await http.GetStringAsync(baseUrl + "SHASUMS256.txt");
        var expected = CompanionCore.ReadNodeChecksum(checksumText, release.Archive);
        if (expected is null || !await CompanionCore.HashMatchesAsync(archive, expected)) throw new InvalidDataException("Node.js archive checksum verification failed.");
        SetStatus($"Installing Node.js {release.Version}…", "Extracting the verified runtime.");
        var stage = Path.Combine(nodeDirectory, ".install-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(stage);
        try
        {
            using var zip = ZipFile.OpenRead(archive);
            foreach (var entry in zip.Entries.Where(e => e.FullName.EndsWith("/node.exe", StringComparison.OrdinalIgnoreCase) || e.FullName.EndsWith("/LICENSE", StringComparison.OrdinalIgnoreCase)))
            {
                var name = Path.GetFileName(entry.FullName);
                if (name is not ("node.exe" or "LICENSE")) continue;
                entry.ExtractToFile(Path.Combine(stage, name), true);
            }
            if (!File.Exists(Path.Combine(stage, "node.exe"))) throw new InvalidDataException("The Node.js archive did not contain node.exe.");
            var versions = Path.Combine(nodeDirectory, "versions"); Directory.CreateDirectory(versions);
            var installed = Path.Combine(versions, release.Version);
            if (Directory.Exists(installed)) Directory.Delete(installed, true);
            Directory.Move(stage, installed);
            await File.WriteAllTextAsync(Path.Combine(nodeDirectory, "latest-lts"), release.Version);
            return Path.Combine(installed, "node.exe");
        }
        finally { if (Directory.Exists(stage)) Directory.Delete(stage, true); File.Delete(archive); }
    }

    private sealed record FFmpegRelease(string Version, string ArchiveUrl, string HashUrl, string ArchiveName);
    private async Task<FFmpegRelease> LatestFFmpegRelease()
    {
        const string page = "https://www.gyan.dev/ffmpeg/builds/";
        using var response = await http.GetAsync(page);
        response.EnsureSuccessStatusCode();
        var html = await response.Content.ReadAsStringAsync();
        var match = Regex.Match(html, "href=[\\\"'](?<url>[^\\\"']*ffmpeg-release-essentials\\.zip)[\\\"']", RegexOptions.IgnoreCase);
        if (!match.Success) throw new InvalidOperationException("Could not find the latest FFmpeg Windows essentials build.");
        var archiveUrl = new Uri(new Uri(page), WebUtility.HtmlDecode(match.Groups["url"].Value)).ToString();
        var archiveName = Path.GetFileName(new Uri(archiveUrl).AbsolutePath);
        var verText = await http.GetStringAsync(archiveUrl + ".ver");
        var version = Regex.Replace(verText.Trim(), "[^A-Za-z0-9._-]", "");
        if (version.Length == 0) version = "latest-" + DateTime.UtcNow.ToString("yyyyMMdd");
        if (!CompanionCore.IsValidFFmpegVersion(version))
            throw new InvalidDataException("The FFmpeg version file contained an invalid version.");
        return new FFmpegRelease(version, archiveUrl, archiveUrl + ".sha256", archiveName);
    }

    private (string Path, string Version)? CachedFFmpeg(string? version)
    {
        version ??= ReadVersion(Path.Combine(ffmpegDirectory, "latest-release"));
        if (!CompanionCore.IsValidFFmpegVersion(version)) return null;
        var path = Path.Combine(ffmpegDirectory, "versions", version, "ffmpeg.exe");
        return File.Exists(path) ? (path, version) : null;
    }

    private async Task<string> DownloadFFmpeg(FFmpegRelease release)
    {
        SetStatus($"Downloading FFmpeg {release.Version}…", "Downloading the latest Windows essentials build and checking its SHA-256 checksum.");
        Directory.CreateDirectory(ffmpegDirectory);
        var archive = await Download(release.ArchiveUrl, $"FFmpeg {release.Version}");
        try
        {
            var hashText = await http.GetStringAsync(release.HashUrl);
            var hash = CompanionCore.ReadSha256(hashText);
            if (hash is null || !await CompanionCore.HashMatchesAsync(archive, hash)) throw new InvalidDataException("FFmpeg archive checksum verification failed.");
            SetStatus($"Installing FFmpeg {release.Version}…", "Extracting the verified ffmpeg.exe binary.");
            var stage = Path.Combine(ffmpegDirectory, ".install-" + Guid.NewGuid().ToString("N")); Directory.CreateDirectory(stage);
            try
            {
                using var zip = ZipFile.OpenRead(archive);
                var entry = zip.Entries.FirstOrDefault(e => CompanionCore.IsSafeArchiveEntry(e.FullName) && e.FullName.EndsWith("/bin/ffmpeg.exe", StringComparison.OrdinalIgnoreCase));
                if (entry is null) throw new InvalidDataException("The FFmpeg archive did not contain ffmpeg.exe.");
                entry.ExtractToFile(Path.Combine(stage, "ffmpeg.exe"), true);
                var versions = Path.Combine(ffmpegDirectory, "versions"); Directory.CreateDirectory(versions);
                var installed = Path.Combine(versions, release.Version);
                if (Directory.Exists(installed)) Directory.Delete(installed, true);
                Directory.Move(stage, installed);
                await File.WriteAllTextAsync(Path.Combine(ffmpegDirectory, "latest-release"), release.Version);
                return Path.Combine(installed, "ffmpeg.exe");
            }
            finally { if (Directory.Exists(stage)) Directory.Delete(stage, true); }
        }
        finally { File.Delete(archive); }
    }

    private async Task<string> Download(string url, string label)
    {
        downloadLabel.Text = $"Downloading {label}…"; progress.Visible = true; progress.Style = ProgressBarStyle.Marquee;
        var path = Path.Combine(Path.GetTempPath(), "VideoDownloadest-" + Guid.NewGuid().ToString("N") + ".download");
        try
        {
            using var response = await http.GetAsync(url, HttpCompletionOption.ResponseHeadersRead);
            response.EnsureSuccessStatusCode();
            var total = response.Content.Headers.ContentLength;
            await using var input = await response.Content.ReadAsStreamAsync();
            await using var output = File.Create(path);
            var buffer = new byte[128 * 1024]; long readTotal = 0; int read;
            progress.Style = total.HasValue ? ProgressBarStyle.Continuous : ProgressBarStyle.Marquee;
            while ((read = await input.ReadAsync(buffer)) > 0)
            {
                await output.WriteAsync(buffer.AsMemory(0, read)); readTotal += read;
                if (total is > 0) progress.Value = (int)Math.Clamp(readTotal * 100 / total.Value, 0, 100);
            }
            downloadLabel.Text = ""; progress.Visible = false;
            return path;
        }
        catch { downloadLabel.Text = ""; progress.Visible = false; if (File.Exists(path)) File.Delete(path); throw; }
    }

    private static string? ReadVersion(string path) => File.Exists(path) ? File.ReadAllText(path).Trim() : null;

    private void RegisterNativeHost(string node, string ffmpeg)
    {
        const string hostName = "com.videodownloadest.host";
        var bundled = Path.Combine(AppContext.BaseDirectory, "NativeHost");
        var target = Path.Combine(supportDirectory, "NativeHost");
        var launcher = Path.Combine(target, "VideoDownloadestNativeHost.exe");
        foreach (var name in new[] { "VideoDownloadestNativeHost.exe", "native-host.js", "capture-store.js", "package.json" })
            if (!File.Exists(Path.Combine(bundled, name))) throw new FileNotFoundException($"The bundled capture host is missing {name}. Extract the complete companion zip.");
        Directory.CreateDirectory(target);
        foreach (var file in Directory.EnumerateFiles(bundled))
            File.Copy(file, Path.Combine(target, Path.GetFileName(file)), true);

        File.WriteAllText(Path.Combine(target, "runtime.json"), JsonSerializer.Serialize(new
        {
            node,
            ffmpeg,
            dataDirectory,
            logPath
        }));
        var manifest = Path.Combine(target, hostName + ".json");
        File.WriteAllText(manifest, JsonSerializer.Serialize(new
        {
            name = hostName,
            description = "Video Downloadest capture host",
            path = launcher,
            type = "stdio",
            allowed_origins = new[] { "chrome-extension://nifpakplfpdbabogkojdegnnkkpkckpd/" }
        }));
        using var key = Registry.CurrentUser.CreateSubKey(@"Software\Google\Chrome\NativeMessagingHosts\" + hostName);
        key.SetValue("", manifest, RegistryValueKind.String);
        AppendLog($"Registered Chrome Native Messaging host at {manifest}. Node.js {nodeVersion}; FFmpeg {ffmpegVersion}.");
    }

    private void ShowCaptureLogs()
    {
        if (captureLogForm is { IsDisposed: false })
        {
            captureLogForm.Activate();
            return;
        }
        captureLogForm = new CaptureLogForm(logPath);
        captureLogForm.FormClosed += (_, _) => captureLogForm = null;
        captureLogForm.Show(this);
    }

    private void CopyExtensionPath()
    {
        Exception? clipboardError = null;
        for (var attempt = 0; attempt < 3; attempt++)
        {
            try
            {
                Clipboard.SetDataObject(extensionDirectory, true, 5, 100);
                SetStatus("Extension path copied", "Paste the path into Chrome’s Load unpacked folder picker.");
                return;
            }
            catch (ExternalException ex)
            {
                clipboardError = ex;
                Thread.Sleep(150);
            }
        }

        // WinForms uses OLE clipboard APIs; clip.exe can succeed in sessions where those calls fail.
        try
        {
            using var process = new Process
            {
                StartInfo = new ProcessStartInfo("clip.exe")
                {
                    UseShellExecute = false,
                    RedirectStandardInput = true,
                    CreateNoWindow = true
                }
            };
            process.Start();
            process.StandardInput.WriteLine(extensionDirectory);
            process.StandardInput.Close();
            if (process.WaitForExit(3000) && process.ExitCode == 0)
            {
                SetStatus("Extension path copied", "Paste the path into Chrome’s Load unpacked folder picker.");
                return;
            }
            if (!process.HasExited) process.Kill(true);
        }
        catch (Exception ex)
        {
            AppendLog($"clip.exe could not copy the extension path: {ex}");
        }

        AppendLog($"Could not copy extension path to the clipboard: {clipboardError}");
        using var dialog = new Form
        {
            Text = "Extension folder path",
            StartPosition = FormStartPosition.CenterParent,
            FormBorderStyle = FormBorderStyle.FixedDialog,
            MinimizeBox = false,
            MaximizeBox = false,
            ClientSize = new Size(520, 105)
        };
        dialog.Controls.Add(new Label { Text = "Windows is blocking clipboard access. Select this path to view it:", AutoSize = true, Location = new Point(12, 12) });
        var pathBox = new TextBox { Text = extensionDirectory, ReadOnly = true, Location = new Point(12, 42), Width = 496 };
        dialog.Controls.Add(pathBox);
        dialog.Shown += (_, _) => { pathBox.SelectAll(); pathBox.Focus(); };
        dialog.ShowDialog(this);
    }

    private async Task OpenExtensionsPageAsync()
    {
        if (openingExtensionsPage) return;
        const string extensionsUrl = "chrome://extensions/";
        var chrome = FindChromeExecutable();
        if (chrome is null)
        {
            MessageBox.Show(this, "Chrome could not be found. Open Chrome and enter chrome://extensions/ in the address bar.",
                "Open Chrome extensions", MessageBoxButtons.OK, MessageBoxIcon.Information);
            return;
        }
        openingExtensionsPage = true;
        try
        {
            var window = await TryOpenExtensionsPageFromCommandLineAsync(chrome, extensionsUrl);

            // Chrome can open a new window while ignoring a chrome:// URL passed on the command line.
            // Use that window as the target, then submit and verify the URL through the address bar.
            if (window == IntPtr.Zero)
            {
                using var launch = Process.Start(new ProcessStartInfo(chrome) { UseShellExecute = false });
                for (var attempt = 0; attempt < 40 && window == IntPtr.Zero; attempt++)
                {
                    window = GetChromeWindowHandles(chrome).FirstOrDefault();
                    if (window == IntPtr.Zero) await Task.Delay(100);
                }
            }
            if (window == IntPtr.Zero) throw new InvalidOperationException("Chrome started, but its browser window could not be found.");

            if (!await Task.Run(() => CopyTextUsingClip(extensionsUrl)))
                throw new InvalidOperationException("Windows could not copy the extensions URL to the clipboard.");

            // Chrome can replace its first window during startup. Resolve the foreground
            // Chrome window again on each attempt, and restart Ctrl+L if the window changes.
            for (var attempt = 0; attempt < 3; attempt++)
            {
                var target = await WaitForChromeWindowAsync(window, chrome);
                if (target.Handle == IntPtr.Zero)
                    throw new InvalidOperationException("Chrome did not stay in the foreground. No further shortcuts were sent.");
                if (GetForegroundWindow() != target.Handle) continue;

                SendKeys.SendWait("^l");
                var addressBarReady = await WaitForAddressBarAsync(target);
                if (GetForegroundWindow() != target.Handle) continue;
                if (!addressBarReady)
                    AppendLog("Chrome did not report address bar focus through UI Automation. Using timed paste.");

                SendKeys.SendWait("^v");
                if (addressBarReady)
                {
                    if (!await WaitForAddressBarAsync(target, extensionsUrl))
                    {
                        if (GetForegroundWindow() != target.Handle) continue;
                        throw new InvalidOperationException("Chrome did not confirm the extensions URL in its address bar.");
                    }
                }
                else
                {
                    await Task.Delay(300);
                }
                if (GetForegroundWindow() != target.Handle) continue;

                SendKeys.SendWait("{ENTER}");
                if (!await WaitForNavigationAsync(target, extensionsUrl))
                    throw new InvalidOperationException("Chrome did not confirm that the extensions page opened after the URL was submitted.");
                AppendLog($"Confirmed that Chrome opened {extensionsUrl} in {chrome}.");
                return;
            }
            throw new InvalidOperationException("Chrome kept switching windows before the extensions URL could be submitted.");
        }
        catch (Exception ex)
        {
            AppendLog($"Could not navigate Chrome to the extensions page: {ex}");
            if (!IsDisposed)
                MessageBox.Show(this, "Chrome opened, but the extensions page could not be selected. In Chrome, press Ctrl+L and enter chrome://extensions/.",
                    "Open Chrome extensions", MessageBoxButtons.OK, MessageBoxIcon.Warning);
        }
        finally
        {
            openingExtensionsPage = false;
        }
    }

    private static string? FindChromeExecutable()
    {
        const string appPathsKey = @"Software\Microsoft\Windows\CurrentVersion\App Paths\chrome.exe";
        foreach (var hive in new[] { RegistryHive.CurrentUser, RegistryHive.LocalMachine })
        {
            foreach (var view in new[] { RegistryView.Registry64, RegistryView.Registry32 })
            {
                try
                {
                    using var baseKey = RegistryKey.OpenBaseKey(hive, view);
                    using var appPaths = baseKey.OpenSubKey(appPathsKey);
                    var registeredPath = appPaths?.GetValue(null) as string;
                    if (!string.IsNullOrWhiteSpace(registeredPath))
                    {
                        registeredPath = registeredPath.Trim().Trim('"');
                        if (File.Exists(registeredPath)) return registeredPath;
                    }
                }
                catch (Exception ex) when (ex is ArgumentException or IOException or UnauthorizedAccessException)
                {
                    // Keep checking other registry views and standard installation paths.
                }
            }
        }

        return new[] {
            Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), "Google", "Chrome", "Application", "chrome.exe"),
            Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86), "Google", "Chrome", "Application", "chrome.exe"),
            Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Google", "Chrome", "Application", "chrome.exe")
        }.FirstOrDefault(File.Exists);
    }

    private async Task<IntPtr> TryOpenExtensionsPageFromCommandLineAsync(string chrome, string extensionsUrl)
    {
        var existingWindows = GetChromeWindowHandles(chrome);
        Process? launch;
        try
        {
            launch = Process.Start(new ProcessStartInfo(chrome)
            {
                UseShellExecute = false,
                ArgumentList = { "--new-window", extensionsUrl }
            });
        }
        catch (Exception ex) when (ex is InvalidOperationException or System.ComponentModel.Win32Exception)
        {
            AppendLog($"Chrome command-line navigation failed: {ex.Message}. Using keyboard navigation fallback.");
            return IntPtr.Zero;
        }

        using (launch)
        {
            if (launch is null) return IntPtr.Zero;

            // Chrome may forward the request to its existing browser process and exit quickly.
            // A new window does not prove that Chrome accepted the chrome:// URL. Pass the window
            // to the address-bar fallback so it can confirm and submit the requested URL.
            for (var attempt = 0; attempt < 40; attempt++)
            {
                var newWindow = GetChromeWindowHandles(chrome).FirstOrDefault(handle => !existingWindows.Contains(handle));
                if (newWindow != IntPtr.Zero)
                {
                    ShowWindow(newWindow, 9); // SW_RESTORE
                    SetForegroundWindow(newWindow);
                    AppendLog($"Chrome opened a new window after the --new-window request for {extensionsUrl}; confirming navigation through the address bar.");
                    return newWindow;
                }
                await Task.Delay(100);
            }

            AppendLog("Chrome did not create a new window from the extensions URL command-line request. Using keyboard navigation fallback.");
            return IntPtr.Zero;
        }
    }

    private static HashSet<IntPtr> GetChromeWindowHandles(string chrome)
    {
        var handles = new HashSet<IntPtr>();
        var browsers = Process.GetProcessesByName("chrome");
        try
        {
            foreach (var browser in browsers)
            {
                try
                {
                    var handle = browser.MainWindowHandle;
                    if (handle != IntPtr.Zero &&
                        string.Equals(browser.MainModule?.FileName, chrome, StringComparison.OrdinalIgnoreCase))
                        handles.Add(handle);
                }
                catch (Exception ex) when (ex is InvalidOperationException or System.ComponentModel.Win32Exception)
                {
                    // Chrome may replace a process while its browser window is starting.
                }
            }
        }
        finally
        {
            foreach (var browser in browsers) browser.Dispose();
        }
        return handles;
    }

    private static async Task<(IntPtr Handle, int ProcessId)> WaitForChromeWindowAsync(IntPtr initialWindow, string chrome)
    {
        for (var attempt = 0; attempt < 20; attempt++)
        {
            var foreground = GetForegroundWindow();
            GetWindowThreadProcessId(foreground, out var processId);
            if (processId == 0 || processId == Environment.ProcessId)
            {
                // Re-activate Chrome if its startup briefly returned focus to the companion.
                ShowWindow(initialWindow, 9); // SW_RESTORE
                SetForegroundWindow(initialWindow);
            }
            else
            {
                try
                {
                    using var process = Process.GetProcessById(processId);
                    if (string.Equals(process.MainModule?.FileName, chrome, StringComparison.OrdinalIgnoreCase))
                        return (foreground, processId);
                }
                catch (Exception ex) when (ex is ArgumentException or InvalidOperationException or System.ComponentModel.Win32Exception)
                {
                    // The previous foreground process may have already exited.
                }
            }
            await Task.Delay(50);
        }
        return default;
    }

    private static async Task<bool> WaitForAddressBarAsync((IntPtr Handle, int ProcessId) target, string? expectedValue = null)
    {
        var wait = Stopwatch.StartNew();
        var timeout = TimeSpan.FromMilliseconds(expectedValue is null ? 400 : 1000);
        while (wait.Elapsed < timeout && GetForegroundWindow() == target.Handle)
        {
            try
            {
                var probe = Task.Run(() => IsAddressBarFocused(target.ProcessId, expectedValue));
                var remaining = timeout - wait.Elapsed;
                if (remaining > TimeSpan.Zero && await probe.WaitAsync(remaining)) return true;
            }
            catch (Exception ex) when (ex is TimeoutException or COMException)
            {
                break;
            }
            await Task.Delay(50);
        }
        return false;
    }

    private static bool IsAddressBarFocused(int browserId, string? expectedValue = null)
    {
        try
        {
            var element = AutomationElement.FocusedElement;
            if (element is null) return false;
            var state = element.Current;
            if (state.ProcessId != browserId || state.ControlType != ControlType.Edit ||
                !state.HasKeyboardFocus || !state.IsEnabled ||
                (state.AcceleratorKey != "Ctrl+L" && state.Name != "Address and search bar"))
                return false;
            return element.TryGetCurrentPattern(ValuePattern.Pattern, out var pattern) &&
                pattern is ValuePattern value && !value.Current.IsReadOnly &&
                (expectedValue is null || value.Current.Value == expectedValue);
        }
        catch (ElementNotAvailableException)
        {
            return false;
        }
    }

    private static async Task<bool> WaitForNavigationAsync((IntPtr Handle, int ProcessId) target, string expectedUrl)
    {
        for (var attempt = 0; attempt < 40; attempt++)
        {
            if (GetForegroundWindow() != target.Handle) return false;
            try
            {
                var probe = Task.Run(() => IsAddressBarAtUrlAndUnfocused(target, expectedUrl));
                if (await probe.WaitAsync(TimeSpan.FromMilliseconds(100))) return true;
            }
            catch (Exception ex) when (ex is TimeoutException or COMException)
            {
                // Try again while Chrome finishes processing the navigation.
            }
            await Task.Delay(100);
        }
        return false;
    }

    private static bool IsAddressBarAtUrlAndUnfocused((IntPtr Handle, int ProcessId) target, string expectedUrl)
    {
        try
        {
            var window = AutomationElement.FromHandle(target.Handle);
            var edits = window.FindAll(TreeScope.Descendants,
                new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Edit));
            foreach (AutomationElement edit in edits)
            {
                var state = edit.Current;
                if (state.ProcessId != target.ProcessId ||
                    (state.AcceleratorKey != "Ctrl+L" && state.Name != "Address and search bar") ||
                    state.HasKeyboardFocus ||
                    !edit.TryGetCurrentPattern(ValuePattern.Pattern, out var pattern) ||
                    pattern is not ValuePattern value)
                    continue;

                var currentValue = value.Current.Value.TrimEnd('/');
                var expectedValue = expectedUrl.TrimEnd('/');
                return string.Equals(currentValue, expectedValue, StringComparison.OrdinalIgnoreCase);
            }
        }
        catch (ElementNotAvailableException)
        {
            return false;
        }
        return false;
    }

    private static bool CopyTextUsingClip(string value)
    {
        try
        {
            using var process = new Process
            {
                StartInfo = new ProcessStartInfo("clip.exe")
                {
                    UseShellExecute = false,
                    RedirectStandardInput = true,
                    CreateNoWindow = true
                }
            };
            process.Start();
            process.StandardInput.Write(value);
            process.StandardInput.Close();
            return process.WaitForExit(3000) && process.ExitCode == 0;
        }
        catch { return false; }
    }

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    [return: System.Runtime.InteropServices.MarshalAs(System.Runtime.InteropServices.UnmanagedType.Bool)]
    private static extern bool SetForegroundWindow(IntPtr handle);

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    [return: System.Runtime.InteropServices.MarshalAs(System.Runtime.InteropServices.UnmanagedType.Bool)]
    private static extern bool ShowWindow(IntPtr handle, int command);

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr handle, out int processId);

    private static void ShellOpen(string path)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path) ?? path);
        Process.Start(new ProcessStartInfo(path) { UseShellExecute = true });
    }

    private void SetStatus(string state, string detail)
    {
        if (InvokeRequired) { BeginInvoke(() => SetStatus(state, detail)); return; }
        stateLabel.Text = state; detailLabel.Text = detail;
    }

    private void AppendLog(string message)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(logPath)!);
        File.AppendAllText(logPath, $"[{DateTimeOffset.Now:O}] {message}{Environment.NewLine}");
    }
}


internal sealed class CaptureLogForm : Form
{
    private const long MaxTailBytes = 1024 * 1024;
    private readonly string logPath;
    private readonly RichTextBox output = new()
    {
        Dock = DockStyle.Fill,
        ReadOnly = true,
        WordWrap = false,
        DetectUrls = false,
        Font = new Font("Consolas", 9),
        BackColor = SystemColors.Window
    };
    private readonly System.Windows.Forms.Timer refreshTimer = new() { Interval = 500 };
    private string displayedContent = "";

    public CaptureLogForm(string path)
    {
        logPath = path;
        Text = "Video Downloadest — Capture logs";
        StartPosition = FormStartPosition.CenterParent;
        Width = 900;
        Height = 600;
        MinimumSize = new Size(500, 300);
        Controls.Add(output);
        refreshTimer.Tick += (_, _) => RefreshLog();
        Shown += (_, _) => { RefreshLog(); refreshTimer.Start(); };
        FormClosed += (_, _) => refreshTimer.Stop();
    }

    private bool IsAtBottom()
    {
        var info = new ScrollInfo { Size = (uint)Marshal.SizeOf<ScrollInfo>(), Mask = 0x17 };
        return GetScrollInfo(output.Handle, 1, ref info) && info.Position + info.Page >= info.Maximum - 1;
    }

    [System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential)]
    private struct ScrollInfo
    {
        public uint Size;
        public uint Mask;
        public int Minimum;
        public int Maximum;
        public uint Page;
        public int Position;
        public int TrackPosition;
    }

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    [return: System.Runtime.InteropServices.MarshalAs(System.Runtime.InteropServices.UnmanagedType.Bool)]
    private static extern bool GetScrollInfo(IntPtr handle, int bar, ref ScrollInfo info);

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern IntPtr SendMessage(IntPtr handle, int message, IntPtr wParam, IntPtr lParam);

    private void RefreshLog()
    {
        try
        {
            if (!File.Exists(logPath))
            {
                if (output.Text.Length == 0) output.Text = "Waiting for capture log messages…";
                return;
            }

            using var stream = new FileStream(logPath, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
            var truncated = stream.Length > MaxTailBytes;
            if (truncated) stream.Seek(-MaxTailBytes, SeekOrigin.End);
            using var reader = new StreamReader(stream, System.Text.Encoding.UTF8, detectEncodingFromByteOrderMarks: true, leaveOpen: true);
            var content = reader.ReadToEnd();
            if (truncated) content = "… earlier log entries omitted …" + Environment.NewLine + content;
            if (content == displayedContent) return;

            if (displayedContent.Length > 0 && content.StartsWith(displayedContent, StringComparison.Ordinal))
            {
                var follow = IsAtBottom();
                var firstVisibleLine = SendMessage(output.Handle, 0x00CE, IntPtr.Zero, IntPtr.Zero).ToInt32(); // EM_GETFIRSTVISIBLELINE
                var appended = content[displayedContent.Length..];
                output.SelectionStart = output.TextLength;
                output.SelectedText = appended;
                if (follow)
                {
                    output.SelectionStart = output.TextLength;
                    output.ScrollToCaret();
                }
                else
                {
                    var currentFirstLine = SendMessage(output.Handle, 0x00CE, IntPtr.Zero, IntPtr.Zero).ToInt32();
                    SendMessage(output.Handle, 0x00B6, IntPtr.Zero, new IntPtr(firstVisibleLine - currentFirstLine)); // EM_LINESCROLL
                }
            }
            else
            {
                // Initial load or log rotation/truncation: replace the bounded view once.
                output.Text = content;
                output.SelectionStart = output.TextLength;
                output.ScrollToCaret();
            }
            displayedContent = content;
        }
        catch (IOException)
        {
            // The native host may briefly hold the log while it appends a line.
        }
        catch (UnauthorizedAccessException)
        {
            output.Text = "The capture log is not accessible. Check its file permissions.";
        }
    }
}
