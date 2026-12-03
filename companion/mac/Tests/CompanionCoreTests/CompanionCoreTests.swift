import Foundation
import Testing

@testable import CompanionCore

struct CompanionCoreTests {
  @Test func selectsFirstAppleSiliconLTSRelease() throws {
    let json = """
      [
        {"version":"v26.1.0","lts":false,"files":["osx-arm64-tar"]},
        {"version":"v24.11.1","lts":"Krypton","files":["osx-arm64-tar"]},
        {"version":"v22.21.1","lts":"Jod","files":["osx-arm64-tar"]}
      ]
      """.data(using: .utf8)!

    let release = try CompanionCore.parseNodeLTSReleaseIndex(json)

    #expect(
      release == NodeRelease(version: "v24.11.1", archiveName: "node-v24.11.1-darwin-arm64.tar.xz"))
  }

  @Test func rejectsNodeReleaseWithoutAppleSiliconArchiveOrValidVersion() {
    let noArmArchive = #"[{"version":"v24.11.1","lts":"Krypton","files":["linux-arm64"]}]"#.data(
      using: .utf8)!
    let invalidVersion = #"[{"version":"../v24.11.1","lts":"Krypton","files":["osx-arm64-tar"]}]"#
      .data(using: .utf8)!

    #expect(throws: CompanionCoreError.invalidNodeReleaseIndex) {
      try CompanionCore.parseNodeLTSReleaseIndex(noArmArchive)
    }
    #expect(throws: CompanionCoreError.invalidNodeReleaseIndex) {
      try CompanionCore.parseNodeLTSReleaseIndex(invalidVersion)
    }
  }

  @Test func parsesOnlyExpectedFFmpegReleaseURLs() throws {
    let valid = URL(
      string: "https://ffmpeg.martin-riedl.de/download/macos/arm64/build_2026.10.1/ffmpeg.zip")!
    let release = try #require(CompanionCore.parseFFmpegReleaseURL(valid))
    let majorMinor = URL(
      string: "https://ffmpeg.martin-riedl.de/download/macos/arm64/build_2026.10/ffmpeg.zip")!

    #expect(release.version == "2026.10.1")
    #expect(release.archiveURL == valid)
    #expect(CompanionCore.parseFFmpegReleaseURL(majorMinor)?.version == "2026.10")
    #expect(
      CompanionCore.parseFFmpegReleaseURL(
        URL(string: "https://example.com/download/macos/arm64/build_2026.10.1/ffmpeg.zip")!) == nil)
    #expect(
      CompanionCore.parseFFmpegReleaseURL(
        URL(
          string: "https://ffmpeg.martin-riedl.de/download/windows/arm64/build_2026.10.1/ffmpeg.zip"
        )!) == nil)
    #expect(
      CompanionCore.parseFFmpegReleaseURL(
        URL(string: "https://ffmpeg.martin-riedl.de/download/macos/arm64/build_latest/ffmpeg.zip")!)
        == nil)
  }

  @Test func readsNodeAndFFmpegChecksums() throws {
    let hash = String(repeating: "a", count: 64)
    let nodeText =
      "\(String(repeating: "0", count: 64))  another-file.tar.xz\n\(hash)  node-v24.11.1-darwin-arm64.tar.xz\n"

    #expect(
      CompanionCore.nodeChecksum(in: nodeText, archiveName: "node-v24.11.1-darwin-arm64.tar.xz")
        == hash)
    #expect(CompanionCore.nodeChecksum(in: nodeText, archiveName: "missing.tar.xz") == nil)
    #expect(CompanionCore.sha256Checksum(in: "SHA256 (ffmpeg.zip) = \(hash)\n") == hash)
    #expect(CompanionCore.sha256Checksum(in: "not a checksum") == nil)
  }

  @Test func hashesDataAndRejectsUnsafeVersionsAndArchiveEntries() {
    #expect(
      CompanionCore.sha256Hex(Data("abc".utf8))
        == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
    #expect(CompanionCore.isValidNodeVersion("v24.11.1"))
    #expect(!CompanionCore.isValidNodeVersion("v24.11"))
    #expect(CompanionCore.isValidFFmpegVersion("2026.10.1-abc"))
    #expect(!CompanionCore.isValidFFmpegVersion("../../bin"))
    #expect(CompanionCore.isSafeArchiveEntry("release/bin/ffmpeg"))
    #expect(!CompanionCore.isSafeArchiveEntry("../outside/ffmpeg"))
    #expect(!CompanionCore.isSafeArchiveEntry("/absolute/ffmpeg"))
  }
}
