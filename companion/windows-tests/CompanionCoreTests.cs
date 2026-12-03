using VideoDownloadestCompanion.Core;
using Xunit;

namespace VideoDownloadestCompanion.Tests;

public sealed class CompanionCoreTests
{
    [Fact]
    public void SelectsFirstWindowsX64LtsRelease()
    {
        const string json = """
            [
              {"version":"v26.1.0","lts":false,"files":["win-x64-zip"]},
              {"version":"v24.11.1","lts":"Krypton","files":["win-x64-zip"]},
              {"version":"v22.21.1","lts":"Jod","files":["win-x64-zip"]}
            ]
            """;

        var release = CompanionCore.ParseNodeLtsReleaseIndex(json);

        Assert.Equal("v24.11.1", release.Version);
        Assert.Equal("node-v24.11.1-win-x64.zip", release.ArchiveName);
    }

    [Fact]
    public void RejectsInvalidOrUnavailableNodeReleases()
    {
        Assert.Throws<InvalidDataException>(() => CompanionCore.ParseNodeLtsReleaseIndex(
            """[{"version":"../v24.11.1","lts":"Krypton","files":["win-x64-zip"]}]"""));
        Assert.Throws<InvalidDataException>(() => CompanionCore.ParseNodeLtsReleaseIndex(
            """[{"version":"v24.11.1","lts":"Krypton","files":["linux-x64"]}]"""));
        Assert.False(CompanionCore.IsValidNodeVersion("v24.11"));
    }

    [Fact]
    public void ReadsNodeChecksumOnlyForRequestedArchive()
    {
        var expected = new string('a', 64);
        var checksumText = $"{new string('0', 64)}  another.zip\n{expected}  node-v24.11.1-win-x64.zip\n";

        Assert.Equal(expected, CompanionCore.ReadNodeChecksum(checksumText, "node-v24.11.1-win-x64.zip"));
        Assert.Null(CompanionCore.ReadNodeChecksum(checksumText, "missing.zip"));
    }

    [Fact]
    public void ReadsSha256SidecarsAndRejectsMalformedHashes()
    {
        var hash = new string('a', 64);

        Assert.Equal(hash, CompanionCore.ReadSha256($"SHA256 (ffmpeg.zip) = {hash}\n"));
        Assert.Null(CompanionCore.ReadSha256("not a checksum"));
    }

    [Fact]
    public void ValidatesFfmpegVersionsAndArchivePaths()
    {
        Assert.True(CompanionCore.IsValidFFmpegVersion("2026.10.1-essentials"));
        Assert.False(CompanionCore.IsValidFFmpegVersion("../../bin"));
        Assert.True(CompanionCore.IsSafeArchiveEntry("release/bin/ffmpeg.exe"));
        Assert.False(CompanionCore.IsSafeArchiveEntry("../outside/ffmpeg.exe"));
        Assert.False(CompanionCore.IsSafeArchiveEntry("/absolute/ffmpeg.exe"));
    }

    [Fact]
    public async Task ChecksFileHashAgainstExpectedSha256()
    {
        var file = Path.GetTempFileName();
        try
        {
            await File.WriteAllTextAsync(file, "abc");
            const string hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

            Assert.True(await CompanionCore.HashMatchesAsync(file, hash));
            Assert.False(await CompanionCore.HashMatchesAsync(file, new string('0', 64)));
            Assert.False(await CompanionCore.HashMatchesAsync(file, "invalid"));
        }
        finally
        {
            File.Delete(file);
        }
    }
}
