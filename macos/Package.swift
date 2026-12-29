// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "WisecocoBar",
    platforms: [
        .macOS(.v14)
    ],
    products: [
        .library(name: "TouchCore", targets: ["TouchCore"]),
        .executable(name: "WisecocoBar", targets: ["WisecocoBarApp"]),
        .executable(name: "wisecoco-bard", targets: ["WisecocoBard"]),
        .executable(name: "wisecoco-ctl", targets: ["WisecocoCtl"]),
    ],
    targets: [
        .target(
            name: "TouchCore"
        ),
        .target(
            name: "ShmShim"
        ),
        .executableTarget(
            name: "WisecocoBarApp",
            dependencies: ["TouchCore"],
            linkerSettings: [
                .linkedFramework("AppKit"),
                .linkedFramework("ApplicationServices"),
                .linkedFramework("Foundation"),
                .linkedFramework("ServiceManagement"),
            ]
        ),
        .executableTarget(
            name: "WisecocoBard",
            dependencies: ["TouchCore", "ShmShim"],
            linkerSettings: [
                .linkedFramework("IOKit"),
                .linkedFramework("CoreGraphics"),
                .linkedFramework("CoreFoundation"),
                .linkedFramework("ApplicationServices"),
                .linkedFramework("AppKit"),
                .linkedFramework("Metal"),
                .linkedFramework("QuartzCore"),
            ]
        ),
        .executableTarget(
            name: "WisecocoCtl",
            dependencies: ["TouchCore"],
            linkerSettings: [
                .linkedFramework("IOKit"),
                .linkedFramework("CoreGraphics"),
                .linkedFramework("CoreFoundation"),
            ]
        ),
        .testTarget(
            name: "TouchCoreTests",
            dependencies: ["TouchCore"]
        ),
    ]
)
