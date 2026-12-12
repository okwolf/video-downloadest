// swift-tools-version: 5.9
import PackageDescription

let package = Package(
  name: "VideoDownloadestCompanion",
  platforms: [.macOS(.v13)],
  products: [
    .library(name: "CompanionCore", targets: ["CompanionCore"]),
    .executable(name: "VideoDownloadestCompanion", targets: ["VideoDownloadestCompanion"]),
  ],
  targets: [
    .target(name: "CompanionCore"),
    .executableTarget(
      name: "VideoDownloadestCompanion",
      dependencies: ["CompanionCore"]
    ),
    .testTarget(
      name: "CompanionCoreTests",
      dependencies: ["CompanionCore"]
    ),
  ]
)
