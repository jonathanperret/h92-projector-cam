// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "display",
    platforms: [.macOS(.v14)],
    targets: [
        .target(name: "VirtualDisplay", linkerSettings: [.linkedFramework("CoreGraphics")]),
        .executableTarget(name: "display", dependencies: ["VirtualDisplay"]),
        .testTarget(name: "displayTests", dependencies: ["display"]),
    ]
)
