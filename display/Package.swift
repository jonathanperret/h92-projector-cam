// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "display",
    platforms: [.macOS(.v14)],
    targets: [
        .target(name: "VirtualDisplay", linkerSettings: [.linkedFramework("CoreGraphics")]),
        // Its header alone is for the program; sound/build.sh makes the plug-in
        .target(
            name: "SoundDevice",
            linkerSettings: [.linkedFramework("CoreAudio"), .linkedFramework("CoreFoundation")]),
        .executableTarget(name: "display", dependencies: ["VirtualDisplay", "SoundDevice"]),
        .testTarget(name: "displayTests", dependencies: ["display"]),
    ]
)
