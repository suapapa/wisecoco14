import CoreGraphics
import Foundation
import TouchCore

public struct MatchedDisplay: Sendable, Equatable {
    public let id: CGDirectDisplayID
    public let bounds: CGRect
    public let vendor: UInt32
    public let model: UInt32
    public let serial: UInt32

    public var isAsleep: Bool {
        CGDisplayIsAsleep(id) != 0
    }

    public var boundsDescription: String {
        String(format: "(%.0f,%.0f %.0fx%.0f)", bounds.origin.x, bounds.origin.y, bounds.size.width, bounds.size.height)
    }
}

public enum DisplayMatcher {
    /// Finds the target external display matching the profile, falling back to a lone external display.
    public static func match(profile: DeviceProfile) -> MatchedDisplay? {
        let displays = listDisplays()
        guard !displays.isEmpty else { return nil }

        // 1. Exact vendor + model + serial match
        if let pv = profile.displayVendor, let pm = profile.displayModel {
            if let ps = profile.displaySerial,
               let exact = displays.first(where: { $0.vendor == pv && $0.model == pm && $0.serial == ps }) {
                return exact
            }
            if let vm = displays.first(where: { $0.vendor == pv && $0.model == pm }) {
                return vm
            }
        }

        // 2. Match Wisecoco ultrawide bar aspect ratio (> 2.8:1)
        if let bar = displays.first(where: {
            CGDisplayIsBuiltin($0.id) == 0 && $0.bounds.height > 0 && ($0.bounds.width / $0.bounds.height) > 2.8
        }) {
            return bar
        }

        // 3. Fallback: lone external display
        let externals = displays.filter { CGDisplayIsBuiltin($0.id) == 0 }
        return externals.count == 1 ? externals.first : nil
    }

    public static func listDisplays() -> [MatchedDisplay] {
        var count: UInt32 = 0
        guard CGGetActiveDisplayList(0, nil, &count) == .success else { return [] }
        var ids: [CGDirectDisplayID] = []
        if count > 0 {
            ids = [CGDirectDisplayID](repeating: 0, count: Int(count))
            guard CGGetActiveDisplayList(count, &ids, &count) == .success else { return [] }
        } else {
            guard CGGetOnlineDisplayList(0, nil, &count) == .success else { return [] }
            ids = [CGDirectDisplayID](repeating: 0, count: Int(count))
            guard CGGetOnlineDisplayList(count, &ids, &count) == .success else { return [] }
        }
        return ids.map { id in
            MatchedDisplay(
                id: id,
                bounds: CGDisplayBounds(id),
                vendor: CGDisplayVendorNumber(id),
                model: CGDisplayModelNumber(id),
                serial: CGDisplaySerialNumber(id)
            )
        }
    }
}
