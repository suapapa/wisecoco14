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
    /// Finds the target external display matching the profile's EDID or Wisecoco bar aspect ratio.
    public static func match(profile: DeviceProfile) -> MatchedDisplay? {
        let displays = listDisplays().filter {
            CGDisplayIsBuiltin($0.id) == 0
                && CGDisplayIsMain($0.id) == 0
                && CGDisplayIsActive($0.id) != 0
                && CGDisplayIsOnline($0.id) != 0
        }
        guard !displays.isEmpty else { return nil }

        // 1. Exact vendor + model + serial match (external, non-main, active only)
        if let pv = profile.displayVendor, let pm = profile.displayModel {
            if let ps = profile.displaySerial,
               let exact = displays.first(where: {
                   $0.vendor == pv && $0.model == pm && $0.serial == ps
               }) {
                return exact
            }
            if let vm = displays.first(where: {
                $0.vendor == pv && $0.model == pm
            }) {
                return vm
            }
        }

        // 2. Match Wisecoco ultrawide bar aspect ratio (> 2.8:1)
        if let bar = displays.first(where: {
            $0.bounds.height > 0 && ($0.bounds.width / $0.bounds.height) > 2.8
        }) {
            return bar
        }

        // Do not fall back to an arbitrary lone external monitor; unplugging one monitor
        // on a dual-monitor dock or attaching a regular external display would otherwise hijack it.
        return nil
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

/// Moves the Wisecoco display to a corner-only diagonal origin during Tier 2 (`exclusive_fb`)
/// so the main monitor keeps a fully open bottom edge (allowing the auto-hiding Dock and
/// preventing OS-level pointer crossover). Uses `.forSession` so changes never corrupt
/// persistent macOS display settings if the daemon crashes or the Mac reboots.
final class DisplayLayoutIsolator: @unchecked Sendable {
    private struct SavedOrigin: Codable, Equatable {
        let vendor: UInt32
        let model: UInt32
        let serial: UInt32
        let x: Int32
        let y: Int32
        let isolatedX: Int32
        let isolatedY: Int32

        func matches(_ display: MatchedDisplay) -> Bool {
            vendor == display.vendor && model == display.model && serial == display.serial
        }
    }

    private let stateURL: URL
    private let lock = NSLock()
    private var savedOrigin: SavedOrigin?

    init() {
        let home = FileManager.default.homeDirectoryForCurrentUser
        self.stateURL = home
            .appendingPathComponent("Library/Application Support/WisecocoBar/run/display_origin.json")
        self.savedOrigin = Self.load(from: stateURL)
    }

    /// Computes a diagonal corner origin outside the bounding union of all other active displays.
    static func cornerOrigin(others: [CGRect]) -> CGPoint? {
        guard let first = others.first else { return nil }
        let union = others.dropFirst().reduce(first) { $0.union($1) }
        return CGPoint(x: union.maxX.rounded(), y: union.maxY.rounded())
    }

    /// Moves `display` to the diagonal corner origin if it is not already there.
    /// Returns the refreshed `MatchedDisplay` when the origin changed, or `nil` on no-op/failure.
    func isolate(display: MatchedDisplay) -> MatchedDisplay? {
        guard CGDisplayIsMain(display.id) == 0 else { return nil }
        let others = DisplayMatcher.listDisplays()
            .filter { $0.id != display.id }
            .map(\.bounds)
        guard let target = Self.cornerOrigin(others: others) else { return nil }

        let targetX = Int32(target.x)
        let targetY = Int32(target.y)
        let curX = Int32(display.bounds.origin.x.rounded())
        let curY = Int32(display.bounds.origin.y.rounded())

        if curX == targetX && curY == targetY {
            return nil
        }

        lock.lock()
        let existing = savedOrigin
        lock.unlock()

        // Preserve the pre-isolation origin across daemon restarts if the display is still
        // sitting at the last isolated corner; otherwise capture the current user layout.
        let origX: Int32
        let origY: Int32
        if let existing, existing.matches(display), curX == existing.isolatedX && curY == existing.isolatedY {
            origX = existing.x
            origY = existing.y
        } else {
            origX = curX
            origY = curY
        }

        guard Self.setOrigin(displayID: display.id, x: targetX, y: targetY) else {
            return nil
        }

        let updated = SavedOrigin(
            vendor: display.vendor,
            model: display.model,
            serial: display.serial,
            x: origX,
            y: origY,
            isolatedX: targetX,
            isolatedY: targetY
        )
        lock.lock()
        savedOrigin = updated
        lock.unlock()
        Self.save(updated, to: stateURL)

        print("[wisecoco-bard] display isolated to corner (\(targetX),\(targetY)) from (\(origX),\(origY))")
        fflush(stdout)
        return DisplayMatcher.listDisplays().first { $0.id == display.id }
    }

    /// Restores the saved pre-isolation origin for `display` (or matching active display).
    /// Returns the refreshed `MatchedDisplay` when the origin changed, or `nil` on no-op/failure.
    func restore(display: MatchedDisplay?) -> MatchedDisplay? {
        lock.lock()
        let saved = savedOrigin
        lock.unlock()
        guard let saved else { return nil }

        let all = DisplayMatcher.listDisplays()
        let target: MatchedDisplay?
        if let display, saved.matches(display) {
            target = display
        } else {
            target = all.first { saved.matches($0) }
        }
        guard let target, CGDisplayIsMain(target.id) == 0 else { return nil }

        let curX = Int32(target.bounds.origin.x.rounded())
        let curY = Int32(target.bounds.origin.y.rounded())
        if curX == saved.x && curY == saved.y {
            clearSaved()
            return nil
        }

        guard Self.setOrigin(displayID: target.id, x: saved.x, y: saved.y) else {
            return nil
        }

        clearSaved()
        print("[wisecoco-bard] display restored to (\(saved.x),\(saved.y))")
        fflush(stdout)
        return DisplayMatcher.listDisplays().first { $0.id == target.id }
    }

    private func clearSaved() {
        lock.lock()
        savedOrigin = nil
        lock.unlock()
        try? FileManager.default.removeItem(at: stateURL)
    }

    private static func setOrigin(displayID: CGDirectDisplayID, x: Int32, y: Int32) -> Bool {
        var config: CGDisplayConfigRef?
        let beginErr = CGBeginDisplayConfiguration(&config)
        guard beginErr == .success, let config else {
            print("[wisecoco-bard] WARNING: CGBeginDisplayConfiguration failed (err=\(beginErr.rawValue))")
            fflush(stdout)
            return false
        }
        let cfgErr = CGConfigureDisplayOrigin(config, displayID, x, y)
        guard cfgErr == .success else {
            CGCancelDisplayConfiguration(config)
            print("[wisecoco-bard] WARNING: CGConfigureDisplayOrigin(\(x),\(y)) failed (err=\(cfgErr.rawValue))")
            fflush(stdout)
            return false
        }
        let commitErr = CGCompleteDisplayConfiguration(config, .forSession)
        guard commitErr == .success else {
            print("[wisecoco-bard] WARNING: CGCompleteDisplayConfiguration failed (err=\(commitErr.rawValue))")
            fflush(stdout)
            return false
        }
        return true
    }

    private static func load(from url: URL) -> SavedOrigin? {
        guard let data = try? Data(contentsOf: url) else { return nil }
        return try? JSONDecoder().decode(SavedOrigin.self, from: data)
    }

    private static func save(_ origin: SavedOrigin, to url: URL) {
        do {
            try FileManager.default.createDirectory(
                at: url.deletingLastPathComponent(),
                withIntermediateDirectories: true
            )
            let data = try JSONEncoder().encode(origin)
            try data.write(to: url, options: .atomic)
        } catch {
            print("[wisecoco-bard] WARNING: failed to save display origin: \(error.localizedDescription)")
            fflush(stdout)
        }
    }
}
