using System.Diagnostics;
using System.Text.Json;

// Keep the Chrome protocol binary throughout: no text readers or stdout logging.
try
{
    var root = AppContext.BaseDirectory;
    using var config = JsonDocument.Parse(File.ReadAllText(Path.Combine(root, "runtime.json")));
    string Value(string name) => config.RootElement.GetProperty(name).GetString()
        ?? throw new InvalidDataException($"Missing runtime setting: {name}");
    var start = new ProcessStartInfo(Value("node"))
    {
        WorkingDirectory = root,
        UseShellExecute = false,
        CreateNoWindow = true,
        RedirectStandardInput = true,
        RedirectStandardOutput = true,
        RedirectStandardError = true
    };
    start.ArgumentList.Add(Path.Combine(root, "native-host.js"));
    start.Environment["VIDEO_DOWNLOADEST_DATA_DIR"] = Value("dataDirectory");
    start.Environment["VIDEO_DOWNLOADEST_LOG_PATH"] = Value("logPath");
    start.Environment["FFMPEG_PATH"] = Value("ffmpeg");
    using var child = Process.Start(start) ?? throw new IOException("Could not start the capture host.");
    async Task ForwardInput()
    {
        try { await Console.OpenStandardInput().CopyToAsync(child.StandardInput.BaseStream); }
        catch (IOException) { } // Node may close its pipe before Chrome disconnects.
        finally { child.StandardInput.Close(); }
    }
    var input = ForwardInput();
    var output = child.StandardOutput.BaseStream.CopyToAsync(Console.OpenStandardOutput());
    var errors = child.StandardError.BaseStream.CopyToAsync(Console.OpenStandardError());
    await child.WaitForExitAsync();
    await Task.WhenAll(output, errors);
    // A disconnected host must exit even if Chrome still holds stdin open.
    if (input.IsCompleted) await input;
    return child.ExitCode;
}
catch (Exception error)
{
    Console.Error.WriteLine(error);
    return 1;
}
