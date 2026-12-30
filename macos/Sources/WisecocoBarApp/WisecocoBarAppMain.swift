import AppKit
import ApplicationServices
import Darwin
import Foundation
import TouchCore

@main
struct WisecocoBarEntry {
    @MainActor
    static func main() {
        if let exitCode = LoginItemManager.handleCLI(arguments: Array(CommandLine.arguments.dropFirst())) {
            exit(exitCode)
        }
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        let delegate = AppDelegate()
        app.delegate = delegate
        app.run()
    }
}

enum OperatingMode: Sendable {
    case dashboard
    case osExtended
}

final class SingleInstanceLock {
    private var fd: Int32 = -1

    init?(path: String) {
        let url = URL(fileURLWithPath: path)
        try? FileManager.default.createDirectory(
            at: url.deletingLastPathComponent(),
            withIntermediateDirectories: true
        )
        let descriptor = open(path, O_CREAT | O_RDWR, 0o600)
        guard descriptor >= 0 else { return nil }
        if flock(descriptor, LOCK_EX | LOCK_NB) != 0 {
            close(descriptor)
            return nil
        }
        self.fd = descriptor
    }

    deinit {
        if fd >= 0 {
            flock(fd, LOCK_UN)
            close(fd)
        }
    }
}

final class ManagedChild: @unchecked Sendable {
    let name: String
    let executableURL: URL
    let arguments: [String]
    let environment: [String: String]
    let logURL: URL
    let onStateChange: @Sendable () -> Void

    private let lock = NSLock()
    private var process: Process?
    private var logHandle: FileHandle?
    private var startedAt: Date?
    private var crashCount = 0
    private var wanted = false
    private var shuttingDown = false
    private var generation = 0
    private var restartWorkItem: DispatchWorkItem?

    init(
        name: String,
        executableURL: URL,
        arguments: [String],
        environment: [String: String] = [:],
        logURL: URL,
        onStateChange: @escaping @Sendable () -> Void
    ) {
        self.name = name
        self.executableURL = executableURL
        self.arguments = arguments
        self.environment = environment
        self.logURL = logURL
        self.onStateChange = onStateChange
    }

    var isRunning: Bool {
        lock.lock()
        defer { lock.unlock() }
        return process?.isRunning == true
    }

    func start() {
        lock.lock()
        wanted = true
        shuttingDown = false
        restartWorkItem?.cancel()
        restartWorkItem = nil
        if process?.isRunning == true {
            lock.unlock()
            return
        }
        generation &+= 1
        let gen = generation
        lock.unlock()
        launchProcess(generation: gen)
    }

    func stop(timeout: TimeInterval = 2.0) {
        lock.lock()
        wanted = false
        shuttingDown = true
        generation &+= 1
        restartWorkItem?.cancel()
        restartWorkItem = nil
        let proc = process
        let handle = logHandle
        process = nil
        logHandle = nil
        lock.unlock()

        if let proc, proc.isRunning {
            proc.terminate()
            let deadline = Date().addingTimeInterval(timeout)
            while proc.isRunning && Date() < deadline {
                usleep(50_000)
            }
            if proc.isRunning {
                kill(proc.processIdentifier, SIGKILL)
                proc.waitUntilExit()
            }
        }
        try? handle?.close()
        onStateChange()
    }

    func restart() {
        stop()
        start()
    }

    private func launchProcess(generation expectedGen: Int) {
        guard FileManager.default.isExecutableFile(atPath: executableURL.path) else {
            NSLog("[WisecocoBar] Missing executable: %@", executableURL.path)
            onStateChange()
            return
        }

        let fm = FileManager.default
        try? fm.createDirectory(
            at: logURL.deletingLastPathComponent(),
            withIntermediateDirectories: true
        )
        if !fm.fileExists(atPath: logURL.path) {
            fm.createFile(atPath: logURL.path, contents: nil)
        }
        let handle = try? FileHandle(forWritingTo: logURL)
        _ = try? handle?.seekToEnd()
        if let banner = "\n--- [WisecocoBar] launching \(name) at \(ISO8601DateFormatter().string(from: Date())) ---\n"
            .data(using: .utf8)
        {
            try? handle?.write(contentsOf: banner)
        }

        let proc = Process()
        proc.executableURL = executableURL
        proc.arguments = arguments
        var env = ProcessInfo.processInfo.environment
        for (k, v) in environment {
            env[k] = v
        }
        proc.environment = env
        if let handle {
            proc.standardOutput = handle
            proc.standardError = handle
        }

        proc.terminationHandler = { [weak self] finished in
            guard let self else { return }
            self.handleTermination(status: finished.terminationStatus, generation: expectedGen)
        }

        do {
            try proc.run()
        } catch {
            NSLog("[WisecocoBar] Failed to launch %@: %@", name, error.localizedDescription)
            try? handle?.close()
            onStateChange()
            return
        }

        lock.lock()
        guard expectedGen == generation && wanted && !shuttingDown else {
            lock.unlock()
            if proc.isRunning { proc.terminate() }
            try? handle?.close()
            return
        }
        self.process = proc
        self.logHandle = handle
        self.startedAt = Date()
        lock.unlock()
        onStateChange()
    }

    private func handleTermination(status: Int32, generation endedGen: Int) {
        lock.lock()
        guard endedGen == generation else {
            lock.unlock()
            return
        }
        let uptime = startedAt.map { Date().timeIntervalSince($0) } ?? 0
        try? logHandle?.close()
        logHandle = nil
        process = nil
        startedAt = nil

        guard wanted && !shuttingDown else {
            lock.unlock()
            onStateChange()
            return
        }

        if uptime >= 30.0 {
            crashCount = 0
        } else {
            crashCount += 1
        }
        let backoff: TimeInterval
        switch crashCount {
        case ...1: backoff = 1.0
        case 2: backoff = 2.0
        default: backoff = 5.0
        }
        NSLog(
            "[WisecocoBar] %@ exited (status=%d, uptime=%.1fs); restarting in %.0fs",
            name, status, uptime, backoff
        )
        let work = DispatchWorkItem { [weak self] in
            guard let self else { return }
            self.lock.lock()
            let shouldLaunch = self.wanted && !self.shuttingDown && self.generation == endedGen
            self.restartWorkItem = nil
            self.lock.unlock()
            if shouldLaunch {
                self.launchProcess(generation: endedGen)
            }
        }
        restartWorkItem = work
        lock.unlock()
        onStateChange()
        DispatchQueue.global(qos: .utility).asyncAfter(deadline: .now() + backoff, execute: work)
    }
}

final class ProcessSupervisor: @unchecked Sendable {
    let daemon: ManagedChild
    let dashboard: ManagedChild
    let ctlURL: URL
    let settingsURL: URL
    let dashboardEnv: [String: String]
    let logDir: URL
    let defaultConfigURL: URL?

    private let stateLock = NSLock()
    private var currentMode: OperatingMode = .dashboard
    private var cachedDaemonStatus: DaemonStatus?
    private var settingsProcess: Process?
    private var settingsLogHandle: FileHandle?
    private let workQueue = DispatchQueue(label: "dev.homin.wisecoco-bar.supervisor")
    private let onStateChange: @Sendable () -> Void

    init(onStateChange: @escaping @Sendable () -> Void) {
        self.onStateChange = onStateChange
        let home = FileManager.default.homeDirectoryForCurrentUser
        self.logDir = home.appendingPathComponent("Library/Logs/WisecocoBar", isDirectory: true)

        let exeDir = Bundle.main.executableURL?.deletingLastPathComponent()
            ?? URL(fileURLWithPath: CommandLine.arguments[0]).deletingLastPathComponent()
        let bardURL = exeDir.appendingPathComponent("wisecoco-bard")
        let dashboardURL = exeDir.appendingPathComponent("wisecoco-dashboard")
        self.settingsURL = exeDir.appendingPathComponent("wisecoco-settings")
        self.ctlURL = exeDir.appendingPathComponent("wisecoco-ctl")

        let resourcesURL = Bundle.main.resourceURL
        let assetsURL = resourcesURL?.appendingPathComponent("assets", isDirectory: true)
        let bundledDefault = resourcesURL?.appendingPathComponent("dashboard.default.yaml")
        self.defaultConfigURL = bundledDefault.flatMap {
            FileManager.default.fileExists(atPath: $0.path) ? $0 : nil
        }

        var dashEnv: [String: String] = ["PATH": Self.resolveUserPATH()]
        if let assetsURL, FileManager.default.fileExists(atPath: assetsURL.path) {
            dashEnv["WISECOCO_ASSETS_DIR"] = assetsURL.path
        }
        self.dashboardEnv = dashEnv

        self.daemon = ManagedChild(
            name: "wisecoco-bard",
            executableURL: bardURL,
            arguments: ["--seize"],
            logURL: logDir.appendingPathComponent("bard.log"),
            onStateChange: onStateChange
        )
        self.dashboard = ManagedChild(
            name: "wisecoco-dashboard",
            executableURL: dashboardURL,
            arguments: [],
            environment: dashEnv,
            logURL: logDir.appendingPathComponent("dashboard.log"),
            onStateChange: onStateChange
        )
    }

    private static func resolveUserPATH() -> String {
        let basePath = ProcessInfo.processInfo.environment["PATH"] ?? ""
        var entries: [String] = basePath.split(separator: ":").map(String.init)

        let shell = ProcessInfo.processInfo.environment["SHELL"]
            .flatMap { path in
                FileManager.default.isExecutableFile(atPath: path) ? path : nil
            } ?? "/bin/zsh"
        let proc = Process()
        let outPipe = Pipe()
        proc.executableURL = URL(fileURLWithPath: shell)
        proc.arguments = ["-lc", "printf %s \"$PATH\""]
        proc.standardOutput = outPipe
        proc.standardError = FileHandle.nullDevice
        let done = DispatchSemaphore(value: 0)
        proc.terminationHandler = { _ in done.signal() }
        if (try? proc.run()) != nil {
            if done.wait(timeout: .now() + 2.0) == .timedOut {
                proc.terminate()
            } else if proc.terminationStatus == 0 {
                let data = outPipe.fileHandleForReading.readDataToEndOfFile()
                if let shellPath = String(data: data, encoding: .utf8), !shellPath.isEmpty {
                    entries = shellPath.split(separator: ":").map(String.init) + entries
                }
            }
        }

        let home = FileManager.default.homeDirectoryForCurrentUser.path
        entries.append(contentsOf: [
            "\(home)/.local/bin",
            "\(home)/.grok/bin",
            "/opt/homebrew/bin",
            "/opt/homebrew/sbin",
            "/usr/local/bin",
            "/Applications/cmux.app/Contents/Resources/bin",
            "/usr/bin",
            "/bin",
            "/usr/sbin",
            "/sbin",
        ])

        var seen = Set<String>()
        var result: [String] = []
        for entry in entries where !entry.isEmpty {
            if seen.insert(entry).inserted {
                result.append(entry)
            }
        }
        return result.joined(separator: ":")
    }

    var mode: OperatingMode {
        stateLock.lock()
        defer { stateLock.unlock() }
        return currentMode
    }

    var daemonStatus: DaemonStatus? {
        stateLock.lock()
        defer { stateLock.unlock() }
        return cachedDaemonStatus
    }

    func refreshDaemonStatusAsync() {
        workQueue.async { [weak self] in
            guard let self else { return }
            self.refreshDaemonStatusSync()
        }
    }

    private func refreshDaemonStatusSync() {
        let next: DaemonStatus? = daemon.isRunning ? Self.queryDaemonStatus() : nil
        stateLock.lock()
        cachedDaemonStatus = next
        stateLock.unlock()
        onStateChange()
    }

    private static func queryDaemonStatus(
        socketPath: String = IPCFraming.defaultSocketPath,
        timeoutMs: Int32 = 200
    ) -> DaemonStatus? {
        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { return nil }
        defer { close(fd) }

        var tv = timeval(
            tv_sec: Int(timeoutMs / 1000),
            tv_usec: Int32((timeoutMs % 1000) * 1000)
        )
        _ = withUnsafePointer(to: &tv) { ptr in
            setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, ptr, socklen_t(MemoryLayout<timeval>.size))
        }
        _ = withUnsafePointer(to: &tv) { ptr in
            setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, ptr, socklen_t(MemoryLayout<timeval>.size))
        }

        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        let bytes = Array(socketPath.utf8CString)
        guard bytes.count <= MemoryLayout.size(ofValue: addr.sun_path) else { return nil }
        withUnsafeMutableBytes(of: &addr.sun_path) { raw in
            for (i, b) in bytes.enumerated() { raw[i] = UInt8(bitPattern: b) }
        }
        let rc = withUnsafePointer(to: &addr) { ptr in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.connect(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
        guard rc == 0 else { return nil }

        guard let encoded = try? IPCFraming.encode(.getStatus) else { return nil }
        let wroteAll = encoded.withUnsafeBytes { raw -> Bool in
            guard let base = raw.baseAddress else { return false }
            var sent = 0
            while sent < raw.count {
                let n = write(fd, base.advanced(by: sent), raw.count - sent)
                if n <= 0 { return false }
                sent += n
            }
            return true
        }
        guard wroteAll else { return nil }

        var buf: [UInt8] = []
        var tmp = [UInt8](repeating: 0, count: 4096)
        while true {
            let n = read(fd, &tmp, tmp.count)
            if n <= 0 { return nil }
            buf.append(contentsOf: tmp.prefix(n))
            guard let msg = try? IPCFraming.decode(from: &buf) else { continue }
            if case .status(let s) = msg {
                return s
            }
            return nil
        }
    }

    func startAll() {
        workQueue.async { [weak self] in
            guard let self else { return }
            self.daemon.start()
            self.waitForSocket(timeout: 8.0)
            if self.mode == .dashboard {
                self.dashboard.start()
            }
            self.refreshDaemonStatusSync()
        }
    }

    func setMode(_ newMode: OperatingMode) {
        stateLock.lock()
        currentMode = newMode
        stateLock.unlock()
        workQueue.async { [weak self] in
            guard let self else { return }
            switch newMode {
            case .dashboard:
                self.daemon.start()
                self.waitForSocket(timeout: 8.0)
                self.dashboard.start()
            case .osExtended:
                self.dashboard.stop()
                self.daemon.start()
                self.waitForSocket(timeout: 5.0)
                self.runCtl(arguments: ["mode", "os"])
            }
            self.refreshDaemonStatusSync()
        }
    }

    func restartDashboard() {
        stateLock.lock()
        currentMode = .dashboard
        stateLock.unlock()
        workQueue.async { [weak self] in
            guard let self else { return }
            self.daemon.start()
            self.waitForSocket(timeout: 5.0)
            self.dashboard.restart()
            self.refreshDaemonStatusSync()
        }
    }

    func restartAll() {
        workQueue.async { [weak self] in
            guard let self else { return }
            self.dashboard.stop()
            self.daemon.restart()
            self.waitForSocket(timeout: 8.0)
            if self.mode == .dashboard {
                self.dashboard.start()
            }
            self.refreshDaemonStatusSync()
        }
    }

    func ensureConfigFileExists() -> URL {
        let fm = FileManager.default
        let cfgURL = fm.homeDirectoryForCurrentUser
            .appendingPathComponent(".config/wisecoco14/dashboard.yaml")
        if !fm.fileExists(atPath: cfgURL.path) {
            try? fm.createDirectory(
                at: cfgURL.deletingLastPathComponent(),
                withIntermediateDirectories: true
            )
            if let defURL = defaultConfigURL {
                try? fm.copyItem(at: defURL, to: cfgURL)
            }
        }
        return cfgURL
    }

    @MainActor
    func openSettingsUI() {
        let cfgURL = ensureConfigFileExists()
        stateLock.lock()
        if let proc = settingsProcess, proc.isRunning {
            let pid = proc.processIdentifier
            stateLock.unlock()
            NSRunningApplication(processIdentifier: pid)?.activate()
            return
        }
        stateLock.unlock()

        let fm = FileManager.default
        guard fm.isExecutableFile(atPath: settingsURL.path) else {
            NSLog("[WisecocoBar] Missing wisecoco-settings at %@; opening YAML", settingsURL.path)
            NSWorkspace.shared.open(cfgURL)
            return
        }

        let logURL = logDir.appendingPathComponent("settings.log")
        try? fm.createDirectory(
            at: logURL.deletingLastPathComponent(),
            withIntermediateDirectories: true
        )
        if !fm.fileExists(atPath: logURL.path) {
            fm.createFile(atPath: logURL.path, contents: nil)
        }
        let handle = try? FileHandle(forWritingTo: logURL)
        _ = try? handle?.seekToEnd()
        if let banner = "\n--- [WisecocoBar] launching wisecoco-settings at \(ISO8601DateFormatter().string(from: Date())) ---\n"
            .data(using: .utf8)
        {
            try? handle?.write(contentsOf: banner)
        }

        let proc = Process()
        proc.executableURL = settingsURL
        proc.arguments = ["--config", cfgURL.path]
        var env = ProcessInfo.processInfo.environment
        for (k, v) in dashboardEnv {
            env[k] = v
        }
        if LoginItemManager.isSupported, let exePath = Bundle.main.executableURL?.path {
            env["WISECOCO_APP_EXECUTABLE"] = exePath
        }
        proc.environment = env
        if let handle {
            proc.standardOutput = handle
            proc.standardError = handle
        }
        proc.terminationHandler = { [weak self] finished in
            guard let self else { return }
            self.stateLock.lock()
            let matches = self.settingsProcess === finished
            let logToClose = matches ? self.settingsLogHandle : nil
            if matches {
                self.settingsProcess = nil
                self.settingsLogHandle = nil
            }
            self.stateLock.unlock()
            try? logToClose?.close()
        }

        do {
            try proc.run()
            stateLock.lock()
            self.settingsProcess = proc
            self.settingsLogHandle = handle
            stateLock.unlock()
        } catch {
            NSLog("[WisecocoBar] Failed to launch wisecoco-settings: %@", error.localizedDescription)
            try? handle?.close()
            NSWorkspace.shared.open(cfgURL)
        }
    }

    func stopAllSync() {
        stateLock.lock()
        let sProc = settingsProcess
        let sLog = settingsLogHandle
        settingsProcess = nil
        settingsLogHandle = nil
        stateLock.unlock()
        if let sProc, sProc.isRunning {
            sProc.terminate()
        }
        try? sLog?.close()

        dashboard.stop(timeout: 2.0)
        daemon.stop(timeout: 2.0)
    }

    private func waitForSocket(timeout: TimeInterval) {
        let sockPath = IPCFraming.defaultSocketPath
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            if FileManager.default.fileExists(atPath: sockPath) {
                return
            }
            usleep(100_000)
        }
    }

    private func runCtl(arguments: [String]) {
        guard FileManager.default.isExecutableFile(atPath: ctlURL.path) else { return }
        let proc = Process()
        proc.executableURL = ctlURL
        proc.arguments = arguments
        proc.standardOutput = FileHandle.nullDevice
        proc.standardError = FileHandle.nullDevice
        try? proc.run()
        proc.waitUntilExit()
    }
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private var lock: SingleInstanceLock?
    private var statusItem: NSStatusItem?
    private var statusHeaderItem: NSMenuItem?
    private var dashboardModeItem: NSMenuItem?
    private var osModeItem: NSMenuItem?
    private var launchAtLoginItem: NSMenuItem?
    private var supervisor: ProcessSupervisor?
    private var sigIntSource: DispatchSourceSignal?
    private var sigTermSource: DispatchSourceSignal?
    private var screenObserver: NSObjectProtocol?

    func applicationDidFinishLaunching(_ notification: Notification) {
        let lockPath = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/WisecocoBar/run/app.lock")
            .path
        guard let instanceLock = SingleInstanceLock(path: lockPath) else {
            NSLog("[WisecocoBar] Another instance is already running; exiting.")
            NSApp.terminate(nil)
            return
        }
        self.lock = instanceLock

        let sup = ProcessSupervisor { [weak self] in
            Task { @MainActor [weak self] in
                self?.refreshMenuState()
            }
        }
        self.supervisor = sup

        buildStatusBar()
        installSignalHandlers()
        screenObserver = NotificationCenter.default.addObserver(
            forName: NSApplication.didChangeScreenParametersNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor [weak self] in
                self?.supervisor?.refreshDaemonStatusAsync()
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) { [weak self] in
                    self?.supervisor?.refreshDaemonStatusAsync()
                }
            }
        }

        _ = AXIsProcessTrustedWithOptions(nil)
        sup.startAll()
        refreshMenuState()
    }

    func applicationWillTerminate(_ notification: Notification) {
        if let screenObserver {
            NotificationCenter.default.removeObserver(screenObserver)
            self.screenObserver = nil
        }
        supervisor?.stopAllSync()
    }

    private func buildStatusBar() {
        let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        if let button = item.button {
            if let img = NSImage(
                systemSymbolName: "rectangle.inset.bottomleft.filled",
                accessibilityDescription: "WisecocoBar"
            ) {
                img.isTemplate = true
                button.image = img
            } else {
                button.title = "WC"
            }
            button.toolTip = "WisecocoBar"
        }

        let menu = NSMenu()
        menu.delegate = self
        let header = NSMenuItem(title: "WisecocoBar · 시작 중...", action: nil, keyEquivalent: "")
        header.isEnabled = false
        menu.addItem(header)
        self.statusHeaderItem = header

        menu.addItem(.separator())

        let dashItem = NSMenuItem(
            title: "대시보드 모드 (Tier 2)",
            action: #selector(selectDashboardMode),
            keyEquivalent: ""
        )
        dashItem.target = self
        menu.addItem(dashItem)
        self.dashboardModeItem = dashItem

        let osItem = NSMenuItem(
            title: "OS 확장 모니터 모드 (Tier 1)",
            action: #selector(selectOSMode),
            keyEquivalent: ""
        )
        osItem.target = self
        menu.addItem(osItem)
        self.osModeItem = osItem

        menu.addItem(.separator())

        let restartDash = NSMenuItem(
            title: "대시보드 재시작",
            action: #selector(restartDashboard),
            keyEquivalent: "r"
        )
        restartDash.target = self
        menu.addItem(restartDash)

        let restartAllItem = NSMenuItem(
            title: "전체 재시작 (데몬 + 대시보드)",
            action: #selector(restartAll),
            keyEquivalent: ""
        )
        restartAllItem.target = self
        menu.addItem(restartAllItem)

        menu.addItem(.separator())

        let openCfg = NSMenuItem(
            title: "설정 열기...",
            action: #selector(openSettingsUI),
            keyEquivalent: ","
        )
        openCfg.target = self
        menu.addItem(openCfg)

        let openYaml = NSMenuItem(
            title: "설정 파일 직접 열기 (YAML)",
            action: #selector(openConfigYaml),
            keyEquivalent: ""
        )
        openYaml.target = self
        menu.addItem(openYaml)

        let openLogs = NSMenuItem(
            title: "로그 폴더 열기",
            action: #selector(openLogFolder),
            keyEquivalent: ""
        )
        openLogs.target = self
        menu.addItem(openLogs)

        let permsItem = NSMenuItem(title: "macOS 권한 설정 열기", action: nil, keyEquivalent: "")
        let permsMenu = NSMenu()
        let axItem = NSMenuItem(
            title: "손쉬운 사용 (Accessibility)",
            action: #selector(openAccessibilitySettings),
            keyEquivalent: ""
        )
        axItem.target = self
        permsMenu.addItem(axItem)
        let imItem = NSMenuItem(
            title: "입력 모니터링 (Input Monitoring)",
            action: #selector(openInputMonitoringSettings),
            keyEquivalent: ""
        )
        imItem.target = self
        permsMenu.addItem(imItem)
        permsItem.submenu = permsMenu
        menu.addItem(permsItem)

        menu.addItem(.separator())

        let loginItem = NSMenuItem(
            title: "로그인 시 자동 실행",
            action: #selector(toggleLaunchAtLogin),
            keyEquivalent: ""
        )
        loginItem.target = self
        menu.addItem(loginItem)
        self.launchAtLoginItem = loginItem

        menu.addItem(.separator())

        let quitItem = NSMenuItem(
            title: "종료",
            action: #selector(quitApp),
            keyEquivalent: "q"
        )
        quitItem.target = self
        menu.addItem(quitItem)

        item.menu = menu
        self.statusItem = item
    }

    private func refreshMenuState() {
        guard let sup = supervisor else { return }
        let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "dev"
        let mode = sup.mode
        let status = sup.daemonStatus
        let displayMissing = sup.daemon.isRunning && (status != nil && status?.displayID == nil)
        let stateText: String
        switch mode {
        case .dashboard:
            if sup.daemon.isRunning && sup.dashboard.isRunning {
                stateText = displayMissing ? "모니터 대기 중" : "대시보드 실행 중"
            } else if sup.daemon.isRunning {
                stateText = displayMissing ? "모니터 대기 중" : "대시보드 시작 중..."
            } else {
                stateText = "데몬 대기 중..."
            }
        case .osExtended:
            if sup.daemon.isRunning {
                stateText = displayMissing ? "OS 확장 모드 · 모니터 대기 중" : "OS 확장 모드"
            } else {
                stateText = "데몬 대기 중..."
            }
        }
        statusItem?.button?.appearsDisabled = displayMissing
        statusHeaderItem?.title = "WisecocoBar v\(version) · \(stateText)"
        dashboardModeItem?.state = (mode == .dashboard) ? .on : .off
        osModeItem?.state = (mode == .osExtended) ? .on : .off

        if let loginItem = launchAtLoginItem {
            switch LoginItemManager.currentState() {
            case .enabled:
                loginItem.title = "로그인 시 자동 실행"
                loginItem.state = .on
                loginItem.isEnabled = true
                loginItem.toolTip = nil
            case .notRegistered:
                loginItem.title = "로그인 시 자동 실행"
                loginItem.state = .off
                loginItem.isEnabled = true
                loginItem.toolTip = nil
            case .requiresApproval:
                loginItem.title = "로그인 시 자동 실행 (승인 필요)"
                loginItem.state = .mixed
                loginItem.isEnabled = true
                loginItem.toolTip = "시스템 설정 > 일반 > 로그인 항목에서 WisecocoBar를 허용해 주세요."
            case .unavailable:
                loginItem.title = "로그인 시 자동 실행"
                loginItem.state = .off
                loginItem.isEnabled = false
                loginItem.toolTip = "WisecocoBar.app 번들로 실행할 때만 사용할 수 있습니다."
            }
        }
    }

    func menuWillOpen(_ menu: NSMenu) {
        supervisor?.refreshDaemonStatusAsync()
        refreshMenuState()
    }

    private func installSignalHandlers() {
        signal(SIGINT, SIG_IGN)
        signal(SIGTERM, SIG_IGN)
        let onTerm: @Sendable () -> Void = {
            Task { @MainActor in
                NSApp.terminate(nil)
            }
        }
        let sInt = DispatchSource.makeSignalSource(signal: SIGINT, queue: .main)
        sInt.setEventHandler(handler: onTerm)
        sInt.resume()
        let sTerm = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
        sTerm.setEventHandler(handler: onTerm)
        sTerm.resume()
        self.sigIntSource = sInt
        self.sigTermSource = sTerm
    }

    @objc private func selectDashboardMode() {
        supervisor?.setMode(.dashboard)
        refreshMenuState()
    }

    @objc private func selectOSMode() {
        supervisor?.setMode(.osExtended)
        refreshMenuState()
    }

    @objc private func restartDashboard() {
        supervisor?.restartDashboard()
        refreshMenuState()
    }

    @objc private func restartAll() {
        supervisor?.restartAll()
        refreshMenuState()
    }

    @objc private func openSettingsUI() {
        supervisor?.openSettingsUI()
    }

    @objc private func openConfigYaml() {
        guard let cfgURL = supervisor?.ensureConfigFileExists() else { return }
        NSWorkspace.shared.open(cfgURL)
    }

    @objc private func openLogFolder() {
        guard let dir = supervisor?.logDir else { return }
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        NSWorkspace.shared.open(dir)
    }

    @objc private func openAccessibilitySettings() {
        if let url = URL(
            string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
        ) {
            NSWorkspace.shared.open(url)
        }
    }

    @objc private func openInputMonitoringSettings() {
        if let url = URL(
            string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent"
        ) {
            NSWorkspace.shared.open(url)
        }
    }

    @objc private func toggleLaunchAtLogin() {
        let current = LoginItemManager.currentState()
        switch current {
        case .unavailable:
            return
        case .requiresApproval:
            NSApp.activate()
            let alert = NSAlert()
            alert.alertStyle = .informational
            alert.messageText = "로그인 항목 승인 필요"
            alert.informativeText = "macOS 시스템 설정 > 일반 > 로그인 항목에서 WisecocoBar를 허용해야 부팅 시 자동 실행됩니다."
            alert.addButton(withTitle: "로그인 항목 열기")
            alert.addButton(withTitle: "자동 실행 해제")
            alert.addButton(withTitle: "취소")
            let response = alert.runModal()
            if response == .alertFirstButtonReturn {
                LoginItemManager.openSystemSettings()
            } else if response == .alertSecondButtonReturn {
                _ = try? LoginItemManager.setEnabled(false)
            }
        case .enabled:
            do {
                _ = try LoginItemManager.setEnabled(false)
            } catch {
                NSLog("[WisecocoBar] Failed to disable launch at login: %@", error.localizedDescription)
                showLoginItemErrorAlert(error)
            }
        case .notRegistered:
            do {
                let next = try LoginItemManager.setEnabled(true)
                if next == .requiresApproval {
                    NSApp.activate()
                    let alert = NSAlert()
                    alert.alertStyle = .informational
                    alert.messageText = "로그인 항목 승인 필요"
                    alert.informativeText = "macOS 시스템 설정 > 일반 > 로그인 항목에서 WisecocoBar를 허용해야 부팅 시 자동 실행됩니다."
                    alert.addButton(withTitle: "로그인 항목 열기")
                    alert.addButton(withTitle: "닫기")
                    if alert.runModal() == .alertFirstButtonReturn {
                        LoginItemManager.openSystemSettings()
                    }
                }
            } catch {
                NSLog("[WisecocoBar] Failed to enable launch at login: %@", error.localizedDescription)
                showLoginItemErrorAlert(error)
            }
        }
        refreshMenuState()
    }

    private func showLoginItemErrorAlert(_ error: Error) {
        NSApp.activate()
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = "로그인 시 자동 실행 설정 실패"
        alert.informativeText = error.localizedDescription
        alert.addButton(withTitle: "로그인 항목 열기")
        alert.addButton(withTitle: "확인")
        if alert.runModal() == .alertFirstButtonReturn {
            LoginItemManager.openSystemSettings()
        }
    }

    @objc private func quitApp() {
        NSApp.terminate(nil)
    }
}
