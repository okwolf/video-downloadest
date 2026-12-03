using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace VideoDownloadestCompanion.Core;

public sealed record NodeRelease(string Version, string ArchiveName);

public static partial class CompanionCore
{
    [GeneratedRegex("^v\\d+\\.\\d+\\.\\d+$", RegexOptions.CultureInvariant)]
    private static partial Regex NodeVersionPattern();

    [GeneratedRegex("^[A-Za-z0-9._-]{1,80}$", RegexOptions.CultureInvariant)]
    private static partial Regex FFmpegVersionPattern();

    [GeneratedRegex("[0-9a-fA-F]{64}", RegexOptions.CultureInvariant)]
    private static partial Regex Sha256Pattern();

    public static NodeRelease ParseNodeLtsReleaseIndex(string json)
    {
        using var document = JsonDocument.Parse(json);
        foreach (var release in document.RootElement.EnumerateArray())
        {
            if (!release.TryGetProperty("lts", out var lts) || lts.ValueKind != JsonValueKind.String ||
             !release.TryGetProperty("files", out var files) || files.ValueKind != JsonValueKind.Array ||
             !files.EnumerateArray().Any(file => file.GetString() == "win-x64-zip"))
            {
                continue;
            }

            var version = release.TryGetProperty("version", out var versionElement)
                ? versionElement.GetString()
                : null;
            if (IsValidNodeVersion(version))
            {
                return new NodeRelease(version!, $"node-{version}-win-x64.zip");
            }
        }

        throw new InvalidDataException("Could not find a Windows x64 Node.js LTS release.");
    }

    public static bool IsValidNodeVersion(string? version) =>
        version is not null && NodeVersionPattern().IsMatch(version);

    public static string? ReadNodeChecksum(string checksumText, string archiveName)
    {
        foreach (var line in checksumText.Split('\n'))
        {
            var columns = line.TrimEnd('\r').Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
            if (columns.Length >= 2 && columns[1] == archiveName && columns[0].Length == 64 &&
                Sha256Pattern().IsMatch(columns[0]))
            {
                return columns[0];
            }
        }

        return null;
    }

    public static string? ReadSha256(string text) => Sha256Pattern().Match(text).Value is { Length: 64 } hash
        ? hash
        : null;

    public static bool IsValidFFmpegVersion(string? version) =>
        version is not null && FFmpegVersionPattern().IsMatch(version);

    public static bool IsSafeArchiveEntry(string entryName) =>
        !string.IsNullOrWhiteSpace(entryName) &&
        !entryName.StartsWith('/') &&
        !entryName.StartsWith('\\') &&
        !Path.IsPathRooted(entryName) &&
        !entryName.Split('/', '\\').Any(part => part == "..");

    public static async Task<bool> HashMatchesAsync(string path, string expected)
    {
        if (ReadSha256(expected) is not { } expectedHash)
        {
            return false;
        }

        await using var stream = File.OpenRead(path);
        var actualHash = await SHA256.HashDataAsync(stream);
        return CryptographicOperations.FixedTimeEquals(actualHash, Convert.FromHexString(expectedHash));
    }
}
