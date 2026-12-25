import Foundation

public enum DaemonMode: String, Sendable, Codable, Equatable, CaseIterable {
    case osMonitor = "os_monitor"
    case exclusiveFB = "exclusive_fb"
    case remoteFB = "remote_fb"
}

public enum DaemonState: String, Sendable, Codable, Equatable {
    case waitingForHardware = "waiting_for_hardware"
    case needsPermission = "needs_permission"
    case needsPairing = "needs_pairing"
    case active = "active"
    case paused = "paused"
    case suspended = "suspended"
}

public struct DeviceProfile: Sendable, Codable, Equatable {
    public var usbVendorID: UInt16
    public var usbProductID: UInt16
    public var usbSerial: String?
    public var displayVendor: UInt32?
    public var displayModel: UInt32?
    public var displaySerial: UInt32?
    public var calibration: CalibrationModel
    public var returnPointerAfterTouch: Bool
    public var seizeDevice: Bool
    public var initMultitouchMode: Bool
    public var wakeGuardEnabled: Bool
    public var enableGestures: Bool
    public var preferredMode: DaemonMode

    public init(
        usbVendorID: UInt16,
        usbProductID: UInt16,
        usbSerial: String? = nil,
        displayVendor: UInt32? = nil,
        displayModel: UInt32? = nil,
        displaySerial: UInt32? = nil,
        calibration: CalibrationModel = .identity,
        returnPointerAfterTouch: Bool = true,
        seizeDevice: Bool = false,
        initMultitouchMode: Bool = false,
        wakeGuardEnabled: Bool = true,
        enableGestures: Bool = true,
        preferredMode: DaemonMode = .osMonitor
    ) {
        self.usbVendorID = usbVendorID
        self.usbProductID = usbProductID
        self.usbSerial = usbSerial
        self.displayVendor = displayVendor
        self.displayModel = displayModel
        self.displaySerial = displaySerial
        self.calibration = calibration
        self.returnPointerAfterTouch = returnPointerAfterTouch
        self.seizeDevice = seizeDevice
        self.initMultitouchMode = initMultitouchMode
        self.wakeGuardEnabled = wakeGuardEnabled
        self.enableGestures = enableGestures
        self.preferredMode = preferredMode
    }

    public static let wisecocoIstaricDefault = DeviceProfile(
        usbVendorID: 0x3632,
        usbProductID: 0x0503,
        usbSerial: "20240527",
        displayVendor: 0x2613,
        displayModel: 0x2023,
        displaySerial: 0x00000001
    )
}

public struct ProfileStore: Sendable {
    public let url: URL

    public static var defaultURL: URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("Library/Application Support")
        return base.appendingPathComponent("WisecocoBar/profiles.json")
    }

    public init(url: URL = ProfileStore.defaultURL) {
        self.url = url
    }

    public func load() -> [DeviceProfile] {
        guard let data = try? Data(contentsOf: url) else {
            return [.wisecocoIstaricDefault]
        }
        let decoder = JSONDecoder()
        return (try? decoder.decode([DeviceProfile].self, from: data)) ?? [.wisecocoIstaricDefault]
    }

    public func save(_ profiles: [DeviceProfile]) throws {
        let dir = url.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        let data = try encoder.encode(profiles)
        try data.write(to: url, options: .atomic)
    }

    public func findProfile(vendorID: UInt16, productID: UInt16, serial: String?) -> DeviceProfile {
        let all = load()
        if let serial, let exact = all.first(where: {
            $0.usbVendorID == vendorID && $0.usbProductID == productID && $0.usbSerial == serial
        }) {
            return exact
        }
        if let vidPid = all.first(where: {
            $0.usbVendorID == vendorID && $0.usbProductID == productID
        }) {
            return vidPid
        }
        return DeviceProfile(usbVendorID: vendorID, usbProductID: productID, usbSerial: serial)
    }
}
