import AppKit
import ApplicationServices
import CoreGraphics
import Foundation
import TouchCore

@MainActor
final class DaemonAppDelegate: NSObject, NSApplicationDelegate {
    let controller: DaemonController
    private var sigInt: DispatchSourceSignal?
    private var sigTerm: DispatchSourceSignal?

    init(controller: DaemonController) {
        self.controller = controller
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        controller.start()

        // Clean shutdown on SIGINT / SIGTERM
        signal(SIGINT, SIG_IGN)
        signal(SIGTERM, SIG_IGN)
        let sigIntSource = DispatchSource.makeSignalSource(signal: SIGINT, queue: .main)
        let sigTermSource = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
        let shutdown: () -> Void = { [weak self] in
            print("[wisecoco-bard] Shutting down cleanly...")
            self?.controller.stop()
            exit(0)
        }
        sigIntSource.setEventHandler(handler: shutdown)
        sigTermSource.setEventHandler(handler: shutdown)
        sigIntSource.resume()
        sigTermSource.resume()
        self.sigInt = sigIntSource
        self.sigTerm = sigTermSource
    }

    func applicationWillTerminate(_ notification: Notification) {
        controller.stop()
    }
}

@main
struct WisecocoBardMain {
    @MainActor
    static func main() {
        let args = Array(CommandLine.arguments.dropFirst())
        let seize = args.contains("--seize")
        let initMT = args.contains("--init-mt")
        let skipFeatureInit = args.contains("--no-feature-init")
        let noReturnPointer = args.contains("--no-return-pointer")
        let verbose = args.contains("--verbose")
        let logRaw = args.contains("--log-raw")
        let startInFB = args.contains("--fb-mode")
        let socketPath = parseValue(args, flag: "--socket") ?? IPCFraming.defaultSocketPath

        let controller = DaemonController(
            socketPath: socketPath,
            seize: seize,
            initMultitouchMode: initMT,
            skipFeatureInit: skipFeatureInit,
            returnPointerAfterTouch: !noReturnPointer,
            verbose: verbose,
            logRaw: logRaw,
            initialModeOverride: startInFB ? .exclusiveFB : nil
        )

        let app = NSApplication.shared
        app.setActivationPolicy(.prohibited)
        let delegate = DaemonAppDelegate(controller: controller)
        app.delegate = delegate
        withExtendedLifetime(delegate) {
            app.run()
        }
    }

    static func parseValue(_ args: [String], flag: String) -> String? {
        guard let idx = args.firstIndex(of: flag), idx + 1 < args.count else { return nil }
        return args[idx + 1]
    }
}

final class DaemonController: @unchecked Sendable {
    private let profileStore = ProfileStore()
    private var profile: DeviceProfile
    private var status: DaemonStatus
    private var stormFilter = StormFilter()
    private var gestureEngine = GestureEngine()
    private let injector: CGEventInjector
    private let hidManager: HIDTouchManager
    private let ipcServer: IPCServer
    private let framebufferHub = FramebufferHub()
    private let pointerGuard = PointerGuard()
    private let layoutIsolator = DisplayLayoutIsolator()
    private var exclusiveSurface: ExclusiveMetalSurface?
    private let verbose: Bool
    private var currentDisplay: MatchedDisplay?
    private var loggedFirstFrame = false
    private var isScreenLocked = false
    private var isSystemAsleep = false
    private var isRearrangingDisplay = false
    private var hadHIDDevice = false
    private var hidDisconnectGuardUntil: Date?
    private var reconfigRegistered = false

    private var isHIDDisconnectGuarded: Bool {
        hidDisconnectGuardUntil.map { Date() < $0 } ?? false
    }
    private var observers: [(NotificationCenter, NSObjectProtocol)] = []
    private var pendingWorkItems: [DispatchWorkItem] = []
    private var displaySettleWorkItem: DispatchWorkItem?
    private var displayFollowUpWorkItem: DispatchWorkItem?

    private static let displayReconfigCallback: CGDisplayReconfigurationCallBack = { display, flags, userInfo in
        guard let userInfo else { return }
        let controller = Unmanaged<DaemonController>.fromOpaque(userInfo).takeUnretainedValue()
        DispatchQueue.main.async {
            controller.handleDisplayReconfig(displayID: display, flags: flags)
        }
    }

    init(
        socketPath: String,
        seize: Bool,
        initMultitouchMode: Bool,
        skipFeatureInit: Bool,
        returnPointerAfterTouch: Bool,
        verbose: Bool,
        logRaw: Bool,
        initialModeOverride: DaemonMode?
    ) {
        let defaultProfile = profileStore.findProfile(vendorID: 0x3632, productID: 0x0503, serial: "20240527")
        self.profile = defaultProfile
        self.status = DaemonStatus(state: .waitingForHardware, mode: initialModeOverride ?? defaultProfile.preferredMode)
        self.injector = CGEventInjector(
            returnPointerAfterTouch: returnPointerAfterTouch && defaultProfile.returnPointerAfterTouch,
            enableGestures: defaultProfile.enableGestures
        )
        self.hidManager = HIDTouchManager(
            seize: seize || defaultProfile.seizeDevice,
            initMultitouchMode: initMultitouchMode || defaultProfile.initMultitouchMode,
            skipFeatureInit: skipFeatureInit,
            logRaw: logRaw
        )
        self.ipcServer = IPCServer(socketPath: socketPath)
        self.verbose = verbose
    }

    func start() {
        let axTrusted = AXIsProcessTrustedWithOptions(
            ["AXTrustedCheckOptionPrompt": true] as CFDictionary
        )
        print("[wisecoco-bard] permissions: accessibility=\(axTrusted)")
        fflush(stdout)
        refreshDisplay()

        // Create ExclusiveMetalSurface on main actor and apply initial mode
        MainActor.assumeIsolated {
            self.exclusiveSurface = ExclusiveMetalSurface()
        }
        registerLifecycleObservers()
        applyModeSideEffects()

        ipcServer.onRequest = { [weak self] msg, reply in
            guard let self else {
                reply(.error("daemon stopping"))
                return
            }
            DispatchQueue.main.async {
                reply(self.handleIPC(msg))
            }
        }
        do {
            try ipcServer.start()
            print("[wisecoco-bard] IPC listening at \(ipcServer.socketPath) (pid=\(getpid()))")
            fflush(stdout)
        } catch {
            fputs("[wisecoco-bard] ERROR: \(error.localizedDescription)\n", stderr)
            exit(1)
        }

        hidManager.onReportCount = { [weak self] count in
            self?.status.reportCount = count
        }
        hidManager.onStateChange = { [weak self] state, info, err in
            guard let self else { return }
            self.status.state = state
            self.status.lastError = err
            if let info {
                self.hadHIDDevice = true
                self.hidDisconnectGuardUntil = nil
                self.status.deviceVIDPID = String(format: "%04x:%04x", info.vendorID, info.productID)
                self.status.deviceProduct = info.product
                self.profile = self.profileStore.findProfile(
                    vendorID: info.vendorID,
                    productID: info.productID,
                    serial: info.serial
                )
                self.refreshDisplay(forceReposition: true, ensureIsolated: self.status.mode == .exclusiveFB)
            } else {
                let wasConnected = self.hadHIDDevice
                self.hadHIDDevice = false
                self.status.deviceVIDPID = nil
                self.status.deviceProduct = nil
                if wasConnected && self.status.mode == .exclusiveFB {
                    self.hidDisconnectGuardUntil = Date().addingTimeInterval(1.6)
                    print("[wisecoco-bard] HID disconnected in exclusive_fb; hiding ExclusiveMetalSurface proactively")
                    fflush(stdout)
                    MainActor.assumeIsolated {
                        self.exclusiveSurface?.hide()
                    }
                    self.pointerGuard.setSuspended(true)
                    self.status.surfaceActive = false
                    // Re-check after the guard expires in case only the USB touch cable was unplugged while HDMI stayed alive.
                    self.scheduleDelayed(1.7) { [weak self] in
                        self?.refreshDisplay(forceReposition: true, ensureIsolated: true)
                    }
                } else {
                    self.refreshDisplay()
                }
            }
            print("[wisecoco-bard] state=\(state.rawValue) dev=\(self.status.deviceVIDPID ?? "none") display=\(self.status.displayBounds ?? "none")\(err.map { " err=\($0)" } ?? "")")
            fflush(stdout)
        }
        hidManager.onFrame = { [weak self] rawFrame in
            self?.handleTouchFrame(rawFrame)
        }
        hidManager.start()
    }

    func stop() {
        unregisterLifecycleObservers()
        pointerGuard.stop()
        MainActor.assumeIsolated {
            exclusiveSurface?.hide()
        }
        restoreDisplayIfNeeded()
        framebufferHub.releaseAll()
        hidManager.stop()
        ipcServer.stop()
    }

    private func registerLifecycleObservers() {
        let userInfo = Unmanaged.passUnretained(self).toOpaque()
        if CGDisplayRegisterReconfigurationCallback(Self.displayReconfigCallback, userInfo) == .success {
            reconfigRegistered = true
        }

        let appCenter = NotificationCenter.default
        observers.append((
            appCenter,
            appCenter.addObserver(
                forName: NSApplication.didChangeScreenParametersNotification,
                object: nil,
                queue: .main
            ) { [weak self] _ in
                self?.handleDisplayChange(reason: "screen_params")
            }
        ))

        let wsCenter = NSWorkspace.shared.notificationCenter
        for name in [NSWorkspace.willSleepNotification, NSWorkspace.screensDidSleepNotification] {
            observers.append((
                wsCenter,
                wsCenter.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                    self?.handleSleep(reason: name.rawValue)
                }
            ))
        }
        for name in [NSWorkspace.didWakeNotification, NSWorkspace.screensDidWakeNotification] {
            observers.append((
                wsCenter,
                wsCenter.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                    self?.handleWake(reason: name.rawValue)
                }
            ))
        }

        let distCenter = DistributedNotificationCenter.default()
        observers.append((
            distCenter,
            distCenter.addObserver(
                forName: Notification.Name("com.apple.screenIsLocked"),
                object: nil,
                queue: .main
            ) { [weak self] _ in
                self?.handleScreenLock(locked: true)
            }
        ))
        observers.append((
            distCenter,
            distCenter.addObserver(
                forName: Notification.Name("com.apple.screenIsUnlocked"),
                object: nil,
                queue: .main
            ) { [weak self] _ in
                self?.handleScreenLock(locked: false)
            }
        ))
    }

    private func unregisterLifecycleObservers() {
        displaySettleWorkItem?.cancel()
        displaySettleWorkItem = nil
        displayFollowUpWorkItem?.cancel()
        displayFollowUpWorkItem = nil
        for item in pendingWorkItems {
            item.cancel()
        }
        pendingWorkItems.removeAll()

        if reconfigRegistered {
            let userInfo = Unmanaged.passUnretained(self).toOpaque()
            CGDisplayRemoveReconfigurationCallback(Self.displayReconfigCallback, userInfo)
            reconfigRegistered = false
        }

        for (center, token) in observers {
            center.removeObserver(token)
        }
        observers.removeAll()
    }

    private func scheduleDelayed(_ delay: TimeInterval, _ block: @escaping @Sendable () -> Void) {
        pendingWorkItems.removeAll { $0.isCancelled }
        var itemRef: DispatchWorkItem?
        let item = DispatchWorkItem { [weak self] in
            if let ref = itemRef {
                self?.pendingWorkItems.removeAll { $0 === ref }
            }
            block()
        }
        itemRef = item
        pendingWorkItems.append(item)
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: item)
    }

    private func handleSleep(reason: String) {
        isSystemAsleep = true
        gestureEngine.reset()
        pointerGuard.setSuspended(true)
        status.surfaceActive = computeSurfaceActive()
        print("[wisecoco-bard] system/screen sleep (\(reason)); suspending PointerGuard and frame presents")
        fflush(stdout)
    }

    private func handleWake(reason: String) {
        isSystemAsleep = false
        print("[wisecoco-bard] system/screen wake (\(reason)); scheduling display & HID recovery")
        fflush(stdout)
        refreshDisplay(forceReposition: true)
        scheduleDelayed(0.5) { [weak self] in
            self?.refreshDisplay(forceReposition: true, ensureIsolated: true)
        }
        scheduleDelayed(1.5) { [weak self] in
            self?.refreshDisplay(forceReposition: true, ensureIsolated: true)
        }
        scheduleDelayed(3.0) { [weak self] in
            self?.hidManager.reinitFeatureReports()
            self?.refreshDisplay(forceReposition: true)
        }
        scheduleDelayed(8.0) { [weak self] in
            self?.hidManager.reinitFeatureReports()
        }
    }

    private func handleScreenLock(locked: Bool) {
        isScreenLocked = locked
        if locked {
            gestureEngine.reset()
            pointerGuard.setSuspended(true)
            status.surfaceActive = computeSurfaceActive()
            print("[wisecoco-bard] screen locked; suspending PointerGuard and frame presents")
            fflush(stdout)
        } else {
            print("[wisecoco-bard] screen unlocked; restoring surface and PointerGuard")
            fflush(stdout)
            refreshDisplay(forceReposition: true)
            scheduleDelayed(0.5) { [weak self] in
                self?.refreshDisplay(forceReposition: true, ensureIsolated: true)
            }
            scheduleDelayed(1.5) { [weak self] in
                self?.refreshDisplay(forceReposition: true)
            }
        }
    }

    private func handleDisplayReconfig(displayID: CGDirectDisplayID, flags: CGDisplayChangeSummaryFlags) {
        if flags.contains(.beginConfigurationFlag) {
            if !isRearrangingDisplay,
               displayID == currentDisplay?.id,
               status.mode == .exclusiveFB,
               (MainActor.assumeIsolated { exclusiveSurface?.isVisible ?? false }) {
                print("[wisecoco-bard] target display \(displayID) beginConfiguration; hiding ExclusiveMetalSurface proactively")
                fflush(stdout)
                MainActor.assumeIsolated {
                    exclusiveSurface?.hide()
                }
                pointerGuard.setSuspended(true)
                status.surfaceActive = false
            }
            return
        }

        if (flags.contains(.removeFlag) || flags.contains(.disabledFlag)),
           displayID == currentDisplay?.id {
            print("[wisecoco-bard] target display \(displayID) removed/disabled (flags=0x\(String(flags.rawValue, radix: 16))); hiding ExclusiveMetalSurface immediately")
            fflush(stdout)
            MainActor.assumeIsolated {
                exclusiveSurface?.hide()
            }
            pointerGuard.setSuspended(true)
            currentDisplay = nil
            status.displayID = nil
            status.displayBounds = nil
            status.surfaceActive = false
        } else if displayID == currentDisplay?.id
            || flags.contains(.removeFlag)
            || flags.contains(.addFlag)
            || flags.contains(.disabledFlag)
            || flags.contains(.enabledFlag) {
            print("[wisecoco-bard] cg_reconfig display=\(displayID) flags=0x\(String(flags.rawValue, radix: 16)) current=\(currentDisplay?.id.description ?? "none")")
            fflush(stdout)
        }
        handleDisplayChange(reason: "cg_reconfig")
    }

    private func handleDisplayChange(reason: String) {
        if isRearrangingDisplay { return }
        let prev = currentDisplay
        refreshDisplay(forceReposition: true, ensureIsolated: false)
        if prev != currentDisplay {
            print("[wisecoco-bard] display changed (\(reason)): \(prev?.boundsDescription ?? "none") -> \(currentDisplay?.boundsDescription ?? "none")")
            fflush(stdout)
        }

        // Coalesce bursty multi-monitor dock attach/detach callbacks before isolating layout.
        displaySettleWorkItem?.cancel()
        displayFollowUpWorkItem?.cancel()

        let settle = DispatchWorkItem { [weak self] in
            self?.displaySettleWorkItem = nil
            self?.refreshDisplay(forceReposition: true, ensureIsolated: true)
        }
        displaySettleWorkItem = settle
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5, execute: settle)

        if currentDisplay != nil {
            let followUp = DispatchWorkItem { [weak self] in
                self?.displayFollowUpWorkItem = nil
                self?.refreshDisplay(forceReposition: false, ensureIsolated: false)
            }
            displayFollowUpWorkItem = followUp
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.5, execute: followUp)
        }
    }

    private func isolateDisplayIfNeeded(_ display: MatchedDisplay) -> MatchedDisplay {
        guard !isRearrangingDisplay else { return display }
        isRearrangingDisplay = true
        defer { isRearrangingDisplay = false }
        return layoutIsolator.isolate(display: display) ?? display
    }

    private func restoreDisplayIfNeeded() {
        guard !isRearrangingDisplay else { return }
        isRearrangingDisplay = true
        defer { isRearrangingDisplay = false }
        if let restored = layoutIsolator.restore(display: currentDisplay) {
            currentDisplay = restored
            status.displayID = restored.id
            status.displayBounds = restored.boundsDescription
        }
    }

    private func computeSurfaceActive() -> Bool {
        guard status.mode == .exclusiveFB,
              let display = currentDisplay,
              !isScreenLocked,
              !isSystemAsleep,
              !isHIDDisconnectGuarded,
              !display.isAsleep else {
            return false
        }
        return MainActor.assumeIsolated {
            exclusiveSurface?.isVisible ?? false
        }
    }

    private func refreshDisplay(forceReposition: Bool = false, ensureIsolated: Bool = false) {
        let prevBounds = currentDisplay?.bounds
        let hidGuarded = isHIDDisconnectGuarded
        var matched = DisplayMatcher.match(profile: profile)
        if status.mode == .exclusiveFB, ensureIsolated, !hidGuarded, let d = matched, !isScreenLocked && !isSystemAsleep && !d.isAsleep {
            matched = isolateDisplayIfNeeded(d)
        }
        currentDisplay = matched
        status.displayID = currentDisplay?.id
        status.displayBounds = currentDisplay?.boundsDescription
        if status.mode == .exclusiveFB {
            if hidGuarded {
                MainActor.assumeIsolated {
                    exclusiveSurface?.hide()
                }
                pointerGuard.setSuspended(true)
            } else if let display = currentDisplay {
                let canPresent = !isScreenLocked && !isSystemAsleep && !display.isAsleep
                MainActor.assumeIsolated {
                    if canPresent {
                        exclusiveSurface?.showOrReposition(on: display, force: forceReposition)
                    } else {
                        exclusiveSurface?.repositionIfNeeded(on: display, force: forceReposition)
                    }
                }
                if !pointerGuard.isRunning && canPresent {
                    pointerGuard.setSuspended(false)
                    pointerGuard.start(blocking: display.bounds)
                } else if prevBounds != display.bounds || forceReposition {
                    pointerGuard.updateBounds(display.bounds)
                    pointerGuard.setSuspended(!canPresent)
                } else {
                    pointerGuard.setSuspended(!canPresent)
                }
            } else {
                MainActor.assumeIsolated {
                    exclusiveSurface?.hide()
                }
                pointerGuard.setSuspended(true)
            }
        }
        status.surfaceActive = computeSurfaceActive()
    }

    private func applyModeSideEffects() {
        hidDisconnectGuardUntil = nil
        refreshDisplay(forceReposition: true, ensureIsolated: status.mode == .exclusiveFB)
        if status.mode == .exclusiveFB, let display = currentDisplay {
            let canGuard = !isScreenLocked && !isSystemAsleep && !display.isAsleep
            MainActor.assumeIsolated {
                exclusiveSurface?.show(on: display)
            }
            pointerGuard.setSuspended(!canGuard)
            pointerGuard.start(blocking: display.bounds)
        } else {
            pointerGuard.stop()
            MainActor.assumeIsolated {
                exclusiveSurface?.hide()
            }
            restoreDisplayIfNeeded()
        }
        status.surfaceActive = computeSurfaceActive()
    }

    private func handleTouchFrame(_ rawFrame: TouchFrame) {
        status.frameCount += 1

        // Apply panel-native calibration + rotation
        let calibratedContacts = rawFrame.contacts.map { c -> TouchContact in
            let p = profile.calibration.transform(c.point)
            return TouchContact(
                id: c.id,
                phase: c.phase,
                normX: p.x,
                normY: p.y,
                confidence: c.confidence,
                width: c.width,
                height: c.height
            )
        }
        let calibrated = TouchFrame(
            timestampNs: rawFrame.timestampNs,
            sourceId: rawFrame.sourceId,
            contacts: calibratedContacts
        )

        guard let safeFrame = stormFilter.filter(calibrated) else {
            status.stormMode = (stormFilter.mode == .quarantined)
            status.stormDropped = stormFilter.droppedCount
            return
        }
        status.stormMode = (stormFilter.mode == .quarantined)
        status.stormDropped = stormFilter.droppedCount

        // Always publish calibrated touch frames to subscribed IPC clients
        ipcServer.broadcastTouch(safeFrame)

        // Only inject CGEvents in Tier 1 (os_monitor) when active
        guard status.mode == .osMonitor, status.state == .active else { return }
        if currentDisplay == nil { refreshDisplay() }
        guard let display = currentDisplay else { return }

        let asleep = profile.wakeGuardEnabled ? display.isAsleep : false
        let actions = gestureEngine.process(frame: safeFrame, displayIsAsleep: asleep)
        if !loggedFirstFrame {
            loggedFirstFrame = true
            print("[wisecoco-bard] first touch frame received (contacts=\(safeFrame.contacts.count))")
            fflush(stdout)
        }
        if !actions.isEmpty {
            if verbose {
                print("[wisecoco-bard] actions=\(actions) display=\(display.boundsDescription)")
                fflush(stdout)
            }
            injector.execute(actions, on: display)
        }
    }

    private func handleIPC(_ msg: IPCMessage) -> IPCMessage {
        switch msg {
        case .getStatus:
            refreshDisplay()
            return .status(status)
        case .setMode(let mode):
            status.mode = mode
            gestureEngine.reset()
            applyModeSideEffects()
            print("[wisecoco-bard] mode switched to \(mode.rawValue)")
            fflush(stdout)
            return .ack("mode=\(mode.rawValue)")
        case .setPaused(let paused):
            if paused {
                status.state = .paused
                gestureEngine.reset()
                return .ack("paused")
            } else {
                status.state = status.deviceVIDPID != nil ? .active : .waitingForHardware
                return .ack("resumed")
            }
        case .fbAcquire(let width, let height, let format):
            do {
                let spec = try framebufferHub.acquire(width: width, height: height, format: format)
                print("[wisecoco-bard] fb_acquire \(width)x\(height) \(format) -> \(spec.shmNames)")
                fflush(stdout)
                return .fbAcquired(spec)
            } catch {
                return .error("fb_acquire failed: \(error.localizedDescription)")
            }
        case .fbCommit(let bufferIdx, let rects):
            guard let spec = framebufferHub.spec,
                  let ptr = framebufferHub.bufferPointer(index: bufferIdx) else {
                return .error("invalid framebuffer slot or not acquired")
            }
            var presented = false
            if status.mode == .exclusiveFB,
               let display = currentDisplay,
               !isScreenLocked,
               !isSystemAsleep,
               !isHIDDisconnectGuarded,
               !display.isAsleep {
                presented = MainActor.assumeIsolated {
                    guard let surface = exclusiveSurface, surface.isVisible else { return false }
                    surface.present(from: ptr, spec: spec, dirtyRects: rects)
                    return surface.isVisible
                }
            }
            status.surfaceActive = presented
            let seq = framebufferHub.nextFrameSequence()
            return .fbReleased(bufferIdx: bufferIdx, frameSeq: seq, surfaceActive: presented)
        default:
            return .error("unsupported command")
        }
    }
}
