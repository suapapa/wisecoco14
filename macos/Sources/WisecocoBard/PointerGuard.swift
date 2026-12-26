import CoreGraphics
import Foundation

/// Blocks the physical mouse pointer from entering the Wisecoco display bounds during
/// Tier 2 (`exclusive_fb`) mode. Hold `Option` to temporarily cross into the panel.
///
/// Runs its `CGEventTap` on a dedicated high-priority `RunLoop` thread so main-thread
/// Metal rendering or compositor stalls can never block system mouse movement.
final class PointerGuard: @unchecked Sendable {
    private let stateLock = NSLock()
    private let warpQueue = DispatchQueue(label: "dev.wisecoco.bar.pointer-guard.warp", qos: .userInteractive)
    private var _isActive = false
    private var _isSuspended = false
    private var _blockedBounds: CGRect = .zero
    private var _allowedBounds: [CGRect] = []
    private var _lastAllowedPoint: CGPoint = .zero
    private var _hasAlternateDisplay = true
    private var _warpPending = false
    private var _pendingWarpPoint: CGPoint = .zero

    private var tapThread: Thread?
    private var tapRunLoop: CFRunLoop?
    private var tap: CFMachPort?
    private var runLoopSource: CFRunLoopSource?
    private var stopSemaphore: DispatchSemaphore?
    private var stopRequested = false

    var isActive: Bool {
        stateLock.lock()
        defer { stateLock.unlock() }
        return _isActive && !_isSuspended
    }

    var isRunning: Bool {
        stateLock.lock()
        defer { stateLock.unlock() }
        return tapThread != nil
    }

    deinit {
        stop()
    }

    func start(blocking bounds: CGRect) {
        let allowed = Self.allowedDisplayBounds(excluding: bounds)
        let altDisplayExists = !allowed.isEmpty
        let fallback = Self.pickSafePoint(avoiding: bounds, allowed: allowed, current: CGEvent(source: nil)?.location)

        stateLock.lock()
        _blockedBounds = bounds
        _allowedBounds = allowed
        _hasAlternateDisplay = altDisplayExists
        _lastAllowedPoint = fallback
        _isActive = true
        let suspended = _isSuspended
        let alreadyRunning = (tapThread != nil)
        stateLock.unlock()

        if alreadyRunning {
            applyTapEnabled(!suspended && altDisplayExists)
            return
        }

        stopRequested = false
        let ready = DispatchSemaphore(value: 0)
        let stopped = DispatchSemaphore(value: 0)
        stateLock.lock()
        stopSemaphore = stopped
        stateLock.unlock()

        let thread = Thread { [weak self] in
            guard let self else {
                ready.signal()
                stopped.signal()
                return
            }
            self.runEventTapLoop(ready: ready, stopped: stopped)
        }
        thread.name = "dev.wisecoco.bar.pointer-guard"
        thread.qualityOfService = .userInteractive
        stateLock.lock()
        tapThread = thread
        stateLock.unlock()
        thread.start()
        _ = ready.wait(timeout: .now() + 2.0)
    }

    func updateBounds(_ bounds: CGRect) {
        let allowed = Self.allowedDisplayBounds(excluding: bounds)
        let altDisplayExists = !allowed.isEmpty
        let cursor = CGEvent(source: nil)?.location

        stateLock.lock()
        _blockedBounds = bounds
        _allowedBounds = allowed
        _hasAlternateDisplay = altDisplayExists
        if bounds.contains(_lastAllowedPoint) || !Self.point(_lastAllowedPoint, isInsideAny: allowed) {
            _lastAllowedPoint = Self.pickSafePoint(avoiding: bounds, allowed: allowed, current: cursor)
        }
        let shouldEnable = _isActive && !_isSuspended && altDisplayExists
        let hasTap = (tap != nil)
        stateLock.unlock()

        if hasTap {
            applyTapEnabled(shouldEnable)
        }
    }

    /// Temporarily pauses event interception (e.g., while screen is locked or asleep).
    func setSuspended(_ suspended: Bool) {
        stateLock.lock()
        guard _isSuspended != suspended else {
            stateLock.unlock()
            return
        }
        _isSuspended = suspended
        if !suspended {
            let bounds = _blockedBounds
            let allowed = Self.allowedDisplayBounds(excluding: bounds)
            _allowedBounds = allowed
            _hasAlternateDisplay = !allowed.isEmpty
            if bounds.contains(_lastAllowedPoint) || !Self.point(_lastAllowedPoint, isInsideAny: allowed) {
                _lastAllowedPoint = Self.pickSafePoint(avoiding: bounds, allowed: allowed, current: CGEvent(source: nil)?.location)
            }
        }
        let shouldEnable = _isActive && !_isSuspended && _hasAlternateDisplay
        let hasTap = (tap != nil)
        stateLock.unlock()

        if hasTap {
            applyTapEnabled(shouldEnable)
        }
        print("[wisecoco-bard] PointerGuard \(suspended ? "suspended" : "resumed")")
        fflush(stdout)
    }

    func stop() {
        stateLock.lock()
        _isActive = false
        stopRequested = true
        let rl = tapRunLoop
        let sem = stopSemaphore
        let port = tap
        stateLock.unlock()

        if let port {
            CGEvent.tapEnable(tap: port, enable: false)
        }
        if let rl {
            CFRunLoopStop(rl)
            CFRunLoopWakeUp(rl)
        }
        if let sem {
            _ = sem.wait(timeout: .now() + 1.0)
        }

        stateLock.lock()
        tapThread = nil
        tapRunLoop = nil
        stopSemaphore = nil
        stateLock.unlock()
    }

    private func runEventTapLoop(ready: DispatchSemaphore, stopped: DispatchSemaphore) {
        let mask: CGEventMask = (1 << CGEventType.mouseMoved.rawValue)
            | (1 << CGEventType.leftMouseDragged.rawValue)
            | (1 << CGEventType.rightMouseDragged.rawValue)
            | (1 << CGEventType.otherMouseDragged.rawValue)

        let ctx = Unmanaged.passUnretained(self).toOpaque()
        guard let port = CGEvent.tapCreate(
            tap: .cgSessionEventTap,
            place: .headInsertEventTap,
            options: .defaultTap,
            eventsOfInterest: mask,
            callback: { _, type, event, refcon -> Unmanaged<CGEvent>? in
                guard let refcon else { return Unmanaged.passUnretained(event) }
                let guardObj = Unmanaged<PointerGuard>.fromOpaque(refcon).takeUnretainedValue()
                return guardObj.handleEvent(type: type, event: event)
            },
            userInfo: ctx
        ) else {
            print("[wisecoco-bard] WARNING: PointerGuard could not create CGEventTap (Accessibility required)")
            fflush(stdout)
            stateLock.lock()
            tapThread = nil
            stopSemaphore = nil
            stateLock.unlock()
            ready.signal()
            stopped.signal()
            return
        }

        let src = CFMachPortCreateRunLoopSource(kCFAllocatorDefault, port, 0)
        let rl = CFRunLoopGetCurrent()
        CFRunLoopAddSource(rl, src, .commonModes)

        stateLock.lock()
        self.tap = port
        self.runLoopSource = src
        self.tapRunLoop = rl
        let bounds = _blockedBounds
        let shouldEnable = _isActive && !_isSuspended && _hasAlternateDisplay && !stopRequested
        stateLock.unlock()

        CGEvent.tapEnable(tap: port, enable: shouldEnable)
        print("[wisecoco-bard] PointerGuard active on dedicated thread (blocking \(bounds); hold Option to bypass)")
        fflush(stdout)
        ready.signal()

        while true {
            stateLock.lock()
            let done = stopRequested
            stateLock.unlock()
            if done { break }
            CFRunLoopRunInMode(.defaultMode, 1.0, false)
        }

        CGEvent.tapEnable(tap: port, enable: false)
        CFRunLoopRemoveSource(rl, src, .commonModes)
        CFMachPortInvalidate(port)

        stateLock.lock()
        self.tap = nil
        self.runLoopSource = nil
        self.tapRunLoop = nil
        stateLock.unlock()

        stopped.signal()
    }

    private func handleEvent(type: CGEventType, event: CGEvent) -> Unmanaged<CGEvent>? {
        if type == .tapDisabledByTimeout || type == .tapDisabledByUserInput {
            let reason = (type == .tapDisabledByTimeout) ? "timeout" : "userInput"
            print("[wisecoco-bard] WARNING: PointerGuard tap disabled (\(reason)); re-enabling")
            fflush(stdout)
            stateLock.lock()
            let port = tap
            let shouldEnable = _isActive && !_isSuspended && _hasAlternateDisplay && !stopRequested
            stateLock.unlock()
            if let port, shouldEnable {
                CGEvent.tapEnable(tap: port, enable: true)
            }
            return Unmanaged.passUnretained(event)
        }

        // Option key temporarily lets the user cross into the exclusive bar
        if event.flags.contains(.maskAlternate) {
            return Unmanaged.passUnretained(event)
        }

        stateLock.lock()
        let active = _isActive && !_isSuspended && _hasAlternateDisplay && !stopRequested
        let bounds = _blockedBounds
        let allowed = _allowedBounds
        let fallback = _lastAllowedPoint
        stateLock.unlock()

        guard active, !bounds.isEmpty else {
            return Unmanaged.passUnretained(event)
        }

        let loc = event.location
        if bounds.contains(loc) {
            let safe = Self.clampToAllowed(fallback, allowed: allowed)
            // Never call CGWarpMouseCursorPosition synchronously inside the event tap callback:
            // WindowServer IPC stalls here can block pointer input and trip tap timeouts.
            scheduleWarp(to: safe)
            return nil
        } else {
            stateLock.lock()
            _lastAllowedPoint = loc
            stateLock.unlock()
        }
        return Unmanaged.passUnretained(event)
    }

    private func scheduleWarp(to point: CGPoint) {
        stateLock.lock()
        _pendingWarpPoint = point
        let shouldDispatch = !_warpPending
        _warpPending = true
        stateLock.unlock()

        guard shouldDispatch else { return }
        warpQueue.async { [weak self] in
            guard let self else { return }
            self.stateLock.lock()
            let target = self._pendingWarpPoint
            self._warpPending = false
            let shouldWarp = self._isActive && !self._isSuspended && self._hasAlternateDisplay && !self.stopRequested
            self.stateLock.unlock()
            guard shouldWarp else { return }
            CGWarpMouseCursorPosition(target)
        }
    }

    private func applyTapEnabled(_ enable: Bool) {
        stateLock.lock()
        let port = tap
        let rl = tapRunLoop
        stateLock.unlock()
        guard let port else { return }
        if let rl {
            CFRunLoopPerformBlock(rl, CFRunLoopMode.commonModes.rawValue) {
                CGEvent.tapEnable(tap: port, enable: enable)
            }
            CFRunLoopWakeUp(rl)
        } else {
            CGEvent.tapEnable(tap: port, enable: enable)
        }
    }

    private static func activeDisplayBounds() -> [CGRect] {
        var count: UInt32 = 0
        guard CGGetActiveDisplayList(0, nil, &count) == .success, count > 0 else { return [] }
        var ids = [CGDirectDisplayID](repeating: 0, count: Int(count))
        guard CGGetActiveDisplayList(count, &ids, &count) == .success else { return [] }
        return ids.map { CGDisplayBounds($0) }
    }

    private static func allowedDisplayBounds(excluding blocked: CGRect) -> [CGRect] {
        let displays = activeDisplayBounds()
        return displays.filter { rect in
            // Treat a display as alternate if its center lies outside the blocked panel bounds.
            let center = CGPoint(x: rect.midX, y: rect.midY)
            return !blocked.contains(center)
        }
    }

    private static func point(_ pt: CGPoint, isInsideAny rects: [CGRect]) -> Bool {
        rects.contains { $0.contains(pt) }
    }

    private static func clampToAllowed(_ pt: CGPoint, allowed: [CGRect]) -> CGPoint {
        guard let target = allowed.first(where: { $0.contains(pt) }) ?? allowed.first else {
            return pt
        }
        let inset = min(2.0, min(target.width, target.height) / 4.0)
        let x = min(max(pt.x, target.minX + inset), target.maxX - inset)
        let y = min(max(pt.y, target.minY + inset), target.maxY - inset)
        return CGPoint(x: x, y: y)
    }

    private static func pickSafePoint(avoiding blocked: CGRect, allowed: [CGRect], current: CGPoint?) -> CGPoint {
        if let current, !blocked.contains(current), point(current, isInsideAny: allowed) {
            return clampToAllowed(current, allowed: allowed)
        }
        if let other = allowed.first {
            return CGPoint(x: other.midX, y: other.midY)
        }
        return CGPoint(x: max(0, blocked.origin.x - 2), y: max(0, blocked.origin.y + blocked.height / 2))
    }
}
