import CryptoKit
import Foundation

public struct NodeRelease: Equatable {
  public let version: String
  public let archiveName: String

  public init(version: String, archiveName: String) {
    self.version = version
    self.archiveName = archiveName
  }
}

public struct FFmpegReleaseMetadata: Equatable {
  public let version: String
  public let archiveURL: URL

  public init(version: String, archiveURL: URL) {
    self.version = version
    self.archiveURL = archiveURL
  }
}

public enum CompanionCore {
  public static func parseNodeLTSReleaseIndex(_ data: Data) throws -> NodeRelease {
    guard let releases = try JSONSerialization.jsonObject(with: data) as? [[String: Any]],
      let release = releases.first(where: {
        ($0["lts"] as? String) != nil
          && (($0["files"] as? [String])?.contains("osx-arm64-tar") == true)
      }),
      let version = release["version"] as? String,
      isValidNodeVersion(version)
    else {
      throw CompanionCoreError.invalidNodeReleaseIndex
    }
    return NodeRelease(version: version, archiveName: "node-\(version)-darwin-arm64.tar.xz")
  }

  public static func parseFFmpegReleaseURL(_ url: URL) -> FFmpegReleaseMetadata? {
    guard url.host == "ffmpeg.martin-riedl.de" else { return nil }
    let components = url.pathComponents
    guard components.count >= 6,
      components[1] == "download", components[2] == "macos", components[3] == "arm64",
      components.last == "ffmpeg.zip",
      let buildID = components.dropLast().last,
      let version = buildID.split(separator: "_").last.map(String.init),
      version.range(of: #"^\d+\.\d+(?:\.\d+)?$"#, options: .regularExpression) != nil
    else {
      return nil
    }
    return FFmpegReleaseMetadata(version: version, archiveURL: url)
  }

  public static func isValidNodeVersion(_ version: String) -> Bool {
    version.range(of: #"^v\d+\.\d+\.\d+$"#, options: .regularExpression) != nil
  }

  public static func isValidFFmpegVersion(_ version: String) -> Bool {
    version.range(of: #"^[A-Za-z0-9._-]{1,80}$"#, options: .regularExpression) != nil
  }

  public static func nodeChecksum(in text: String, archiveName: String) -> String? {
    guard
      let line = text.split(whereSeparator: \.isNewline).first(where: {
        $0.hasSuffix("  \(archiveName)")
      }),
      let hash = line.split(whereSeparator: { $0 == " " || $0 == "\t" }).first,
      hash.range(of: #"^[0-9a-fA-F]{64}$"#, options: .regularExpression) != nil
    else {
      return nil
    }
    return String(hash)
  }

  public static func sha256Checksum(in text: String) -> String? {
    let expression = try! NSRegularExpression(pattern: #"[0-9a-fA-F]{64}"#)
    let range = NSRange(text.startIndex..<text.endIndex, in: text)
    guard let match = expression.firstMatch(in: text, range: range),
      let matchRange = Range(match.range, in: text)
    else { return nil }
    return String(text[matchRange])
  }

  public static func sha256Hex(_ data: Data) -> String {
    SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
  }

  public static func isSafeArchiveEntry(_ entry: String) -> Bool {
    guard !entry.isEmpty, !entry.hasPrefix("/") else { return false }
    return !entry.split(separator: "/").contains("..")
  }
}

public enum CompanionCoreError: Error, Equatable {
  case invalidNodeReleaseIndex
}
