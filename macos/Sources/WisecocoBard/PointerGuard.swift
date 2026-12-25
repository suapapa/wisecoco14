import CoreGraphics
import Foundation

/// Blocks the physical mouse pointer from entering the Wisecoco display bounds during
/// Tier 2 (`exclusive_fb`) mode. Hold `Option` to temporarily cross into the panel.
final class PointerGuard {
    private var tap: CFMachPort?
    private var runLoopSource: CFRunLoopSource?
    private(set) var isActive = false
    fileprivate var blockedBounds: CGRect = .zero
    fileprivate var lastAllowedPoint: CGPoint = .zero

    deinit {
        stop()
    }

    func start(blocking bounds: CGRect) {
        blockedBounds = bounds
        if let loc = CGEvent(source: nil)?.location, !bounds.contains(loc) {
            lastAllowedPoint = loc
        } else {
            lastAllowedPoint = CGPoint(x: max(0, bounds.origin.x - 2), y: max(0, bounds.origin.y + bounds.height / 2))
        }

        if tap != nil {
            isActive = true
            return
        }

        let mask: CGEventMask = (1 << CGEventType.mouseMoved.rawValue)
            | (1 << CGEventType.leftMouseDragged.rawValue)
            | (1 << CGEventType.rightMouseDragged.rawValue)

        let ctx = Unmanaged.passUnretained(self).toOpaque()
        guard let port = CGEvent.tapCreate(
            tap: .cgSessionEventTap,
            place: .headInsertEventTap,
            options: .defaultTap,
            eventsOfInterest: mask,
            callback: { _, type, event, refcon -> Unmanaged<CGEvent>? in
                guard let refcon else { return Unmanaged.passUnretained(event) }
                let guardObj = Unmanaged<PointerGuard>.fromOpaque(refcon).takeUnretainedValue()
                if type == .tapDisabledByTimeout || type == .tapDisabledByUserInput {
                    if let tap = guardObj.tap { CGEvent.tapEnable(tap: tap, enable: true) }
                    return Unmanaged.passUnretained(event)
                }
                guard guardObj.isActive else {
                    return Unmanaged.passUnretained(event)
                }
                // Option key temporarily lets the user cross into the exclusive bar
                if event.flags.contains(.maskAlternate) {
                    return Unmanaged.passUnretained(event)
                }
                let loc = event.location
                if guardObj.blockedBounds.contains(loc) {
                    CGWarpMouseCursorPosition(guardObj.lastAllowedPoint)
                    return nil
                } else {
                    guardObj.lastAllowedPoint = loc
                }
                return Unmanaged.passUnretained(event)
            },
            userInfo: ctx
        ) else {
            print("[wisecoco-bard] WARNING: PointerGuard could not create CGEventTap (Accessibility required)")
            fflush(stdout)
            return
        }

        let src = CFMachPortCreateRunLoopSource(kCFAllocatorDefault, port, 0)
        CFRunLoopAddSource(CFRunLoopGetMain(), src, .commonModes)
        CGEvent.tapEnable(tap: port, enable: true)
        self.tap = port
        self.runLoopSource = src
        self.isActive = true
        print("[wisecoco-bard] PointerGuard active (blocking \(bounds); hold Option to bypass)")
        fflush(stdout)
    }

    func updateBounds(_ bounds: CGRect) {
        blockedBounds = bounds
    }

    func stop() {
        isActive = false
        if let port = tap {
            CGEvent.tapEnable(tap: port, enable: false)
            CFMachPortInvalidate(port)
            tap = nil
        }
        if let src = runLoopSource {
            CFRunLoopRemoveSource(CFRunLoopGetMain(), src, .commonModes)
            runLoopSource = nil
        }
    }
}
