// swift-tools-version:5.9
import PackageDescription
import Foundation
// Each helper embeds an Info.plist that marks it background-only, so macOS never shows it in the Dock.
let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().path
func plist(_ name: String) -> [LinkerSetting] {
    [.unsafeFlags(["-Xlinker", "-sectcreate", "-Xlinker", "__TEXT", "-Xlinker", "__info_plist", "-Xlinker", "\(root)/Sources/\(name)/Info.plist"])]
}
let package = Package(
    name: "MinutesHelpers",
    platforms: [.macOS(.v13)],
    targets: [
        .executableTarget(name: "minutes-capture", path: "Sources/minutes-capture", exclude: ["Info.plist"], linkerSettings: plist("minutes-capture")),
        .executableTarget(name: "minutes-detect", path: "Sources/minutes-detect", exclude: ["Info.plist"], linkerSettings: plist("minutes-detect")),
    ],
    swiftLanguageVersions: [.v5]
)
