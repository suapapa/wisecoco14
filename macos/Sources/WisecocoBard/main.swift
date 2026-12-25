import ApplicationServices
import CoreGraphics
import Foundation
import TouchCore

@main
struct WisecocoBardMain {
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
        controller.start()

        // Clean shutdown on SIGINT / SIGTERM
        signal(SIGINT, SIG_IGN)
        signal(SIGTERM, SIG_IGN)
        let sigInt = DispatchSource.makeSignalSource(signal: SIGINT, queue: .main)
        let sigTerm = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
        let shutdown: () -> Void = {
            print("[wisecoco-bard] Shutting down cleanly...")
            controller.stop()
            exit(0)
        }
        sigInt.setEventHandler(handler: shutdown)
        sigTerm.setEventHandler(handler: shutdown)
        sigInt.resume()
        sigTerm.resume()

        CFRunLoopRun()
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
    private var exclusiveSurface: ExclusiveMetalSurface?
    private let verbose: Bool
    private var currentDisplay: MatchedDisplay?
    private var loggedFirstFrame = false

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
                self.status.deviceVIDPID = String(format: "%04x:%04x", info.vendorID, info.productID)
                self.status.deviceProduct = info.product
                self.profile = self.profileStore.findProfile(
                    vendorID: info.vendorID,
                    productID: info.productID,
                    serial: info.serial
                )
                self.refreshDisplay()
            } else {
                self.status.deviceVIDPID = nil
                self.status.deviceProduct = nil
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
        pointerGuard.stop()
        MainActor.assumeIsolated {
            exclusiveSurface?.hide()
        }
        framebufferHub.releaseAll()
        hidManager.stop()
        ipcServer.stop()
    }

    private func refreshDisplay() {
        currentDisplay = DisplayMatcher.match(profile: profile)
        status.displayID = currentDisplay?.id
        status.displayBounds = currentDisplay?.boundsDescription
        if let display = currentDisplay, status.mode == .exclusiveFB {
            pointerGuard.updateBounds(display.bounds)
            MainActor.assumeIsolated {
                exclusiveSurface?.repositionIfNeeded(on: display)
            }
        }
    }

    private func applyModeSideEffects() {
        refreshDisplay()
        if status.mode == .exclusiveFB, let display = currentDisplay {
            MainActor.assumeIsolated {
                exclusiveSurface?.show(on: display)
            }
            pointerGuard.start(blocking: display.bounds)
        } else {
            pointerGuard.stop()
            MainActor.assumeIsolated {
                exclusiveSurface?.hide()
            }
        }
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
            if status.mode == .exclusiveFB {
                MainActor.assumeIsolated {
                    exclusiveSurface?.present(from: ptr, spec: spec, dirtyRects: rects)
                }
            }
            let seq = framebufferHub.nextFrameSequence()
            return .fbReleased(bufferIdx: bufferIdx, frameSeq: seq)
        default:
            return .error("unsupported command")
        }
    }
}
