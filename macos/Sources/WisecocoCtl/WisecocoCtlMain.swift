import CoreGraphics
import Darwin
import Foundation
import IOKit
import IOKit.hid
import TouchCore

@main
struct WisecocoCtl {
    static func main() {
        let args = Array(CommandLine.arguments.dropFirst())
        let command = args.first ?? "probe"
        let socketPath = parseStringArg(args, flag: "--socket") ?? IPCFraming.defaultSocketPath

        switch command {
        case "probe":
            let rawMode = args.contains("--raw")
            let seize = args.contains("--seize")
            let setMultitouch = args.contains("--init-mt")
            let duration = parseDoubleArg(args, flag: "--duration") ?? 10.0
            runProbe(raw: rawMode, seize: seize, initMultitouch: setMultitouch, durationSec: duration)
        case "displays":
            printDisplays()
        case "status":
            sendOneShot(.getStatus, socketPath: socketPath)
        case "pause":
            sendOneShot(.setPaused(true), socketPath: socketPath)
        case "resume":
            sendOneShot(.setPaused(false), socketPath: socketPath)
        case "mode":
            guard args.count >= 2 else {
                fputs("Usage: wisecoco-ctl mode <os|fb|remote>\n", stderr)
                exit(2)
            }
            let mode: DaemonMode
            switch args[1] {
            case "os", "os_monitor": mode = .osMonitor
            case "fb", "exclusive_fb": mode = .exclusiveFB
            case "remote", "remote_fb": mode = .remoteFB
            default:
                fputs("Unknown mode '\(args[1])'. Expected os|fb|remote.\n", stderr)
                exit(2)
            }
            sendOneShot(.setMode(mode), socketPath: socketPath)
        case "watch-touch":
            watchTouch(socketPath: socketPath)
        case "help", "-h", "--help":
            printUsage()
        default:
            fputs("Unknown command: \(command)\n", stderr)
            printUsage()
            exit(2)
        }
    }

    static func printUsage() {
        print("""
        wisecoco-ctl — Wisecoco 14" diagnostic & daemon control CLI

        Usage:
          wisecoco-ctl probe [--raw] [--duration <sec>] [--seize] [--init-mt]
          wisecoco-ctl displays
          wisecoco-ctl status [--socket <path>]
          wisecoco-ctl pause [--socket <path>]
          wisecoco-ctl resume [--socket <path>]
          wisecoco-ctl mode <os|fb|remote> [--socket <path>]
          wisecoco-ctl watch-touch [--socket <path>]
          wisecoco-ctl help
        """)
    }

    static func parseDoubleArg(_ args: [String], flag: String) -> Double? {
        guard let idx = args.firstIndex(of: flag), idx + 1 < args.count else { return nil }
        return Double(args[idx + 1])
    }

    static func parseStringArg(_ args: [String], flag: String) -> String? {
        guard let idx = args.firstIndex(of: flag), idx + 1 < args.count else { return nil }
        return args[idx + 1]
    }

    static func connectSocket(_ path: String) -> Int32? {
        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { return nil }
        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        let bytes = Array(path.utf8CString)
        guard bytes.count <= MemoryLayout.size(ofValue: addr.sun_path) else {
            close(fd)
            return nil
        }
        withUnsafeMutableBytes(of: &addr.sun_path) { raw in
            for (i, b) in bytes.enumerated() { raw[i] = UInt8(bitPattern: b) }
        }
        let rc = withUnsafePointer(to: &addr) { ptr in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.connect(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
        if rc != 0 {
            close(fd)
            return nil
        }
        return fd
    }

    static func sendOneShot(_ msg: IPCMessage, socketPath: String) {
        guard let fd = connectSocket(socketPath) else {
            fputs("ERROR: Could not connect to wisecoco-bard at \(socketPath)\n", stderr)
            fputs("Start the daemon with: ./macos/.build/debug/wisecoco-bard\n", stderr)
            exit(1)
        }
        defer { close(fd) }
        guard let data = try? IPCFraming.encode(msg) else { exit(1) }
        writeAll(fd, data)
        var buf: [UInt8] = []
        var tmp = [UInt8](repeating: 0, count: 4096)
        while true {
            let n = read(fd, &tmp, tmp.count)
            if n <= 0 { break }
            buf.append(contentsOf: tmp.prefix(n))
            if let reply = try? IPCFraming.decode(from: &buf) {
                printReply(reply)
                return
            }
        }
    }

    static func watchTouch(socketPath: String) {
        guard let fd = connectSocket(socketPath) else {
            fputs("ERROR: Could not connect to wisecoco-bard at \(socketPath)\n", stderr)
            exit(1)
        }
        defer { close(fd) }
        guard let data = try? IPCFraming.encode(.subscribeTouch) else { exit(1) }
        writeAll(fd, data)
        print("Subscribed to calibrated touch stream at \(socketPath) (Ctrl+C to stop)...")
        fflush(stdout)

        var buf: [UInt8] = []
        var tmp = [UInt8](repeating: 0, count: 4096)
        while true {
            let n = read(fd, &tmp, tmp.count)
            if n <= 0 { break }
            buf.append(contentsOf: tmp.prefix(n))
            while let msg = try? IPCFraming.decode(from: &buf) {
                printReply(msg)
                fflush(stdout)
            }
        }
    }

    static func writeAll(_ fd: Int32, _ bytes: [UInt8]) {
        bytes.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return }
            var sent = 0
            while sent < raw.count {
                let n = write(fd, base.advanced(by: sent), raw.count - sent)
                if n <= 0 { break }
                sent += n
            }
        }
    }

    static func printReply(_ msg: IPCMessage) {
        switch msg {
        case .status(let s):
            print("state:        \(s.state.rawValue)")
            print("mode:         \(s.mode.rawValue)")
            print("device:       \(s.deviceVIDPID ?? "none") \(s.deviceProduct.map { "(\($0))" } ?? "")")
            print("display:      \(s.displayID.map(String.init) ?? "none") \(s.displayBounds ?? "")")
            print("surface:      \(s.surfaceActive ? "active" : "hidden")")
            print("reports:      \(s.reportCount) (frames: \(s.frameCount))")
            print("storm:        \(s.stormMode ? "QUARANTINED" : "normal") (dropped: \(s.stormDropped))")
            if let err = s.lastError { print("lastError:    \(err)") }
        case .touchFrame(let frame):
            let desc = frame.contacts.map {
                String(format: "#%d:%@(%.3f,%.3f)", $0.id, "\($0.phase)", $0.normX, $0.normY)
            }.joined(separator: " ")
            print("[TOUCH n=\(frame.contacts.count)] \(desc)")
        case .ack(let m):
            print("OK: \(m)")
        case .error(let e):
            fputs("ERROR: \(e)\n", stderr)
            exit(1)
        default:
            print("\(msg)")
        }
    }

    static func printDisplays() {
        var count: UInt32 = 0
        var usingOnlineFallback = false
        guard CGGetActiveDisplayList(0, nil, &count) == .success else {
            print("Failed to query active displays.")
            return
        }
        var displayIDs: [CGDirectDisplayID] = []
        if count > 0 {
            displayIDs = [CGDirectDisplayID](repeating: 0, count: Int(count))
            guard CGGetActiveDisplayList(count, &displayIDs, &count) == .success else { return }
        } else {
            guard CGGetOnlineDisplayList(0, nil, &count) == .success else { return }
            usingOnlineFallback = true
            displayIDs = [CGDirectDisplayID](repeating: 0, count: Int(count))
            guard CGGetOnlineDisplayList(count, &displayIDs, &count) == .success else { return }
        }

        let label = usingOnlineFallback ? "Online Displays (fallback)" : "Active Displays"
        print("=== \(label) (\(count)) ===")
        for id in displayIDs {
            let vendor = CGDisplayVendorNumber(id)
            let model = CGDisplayModelNumber(id)
            let serial = CGDisplaySerialNumber(id)
            let bounds = CGDisplayBounds(id)
            let isMain = CGDisplayIsMain(id) != 0
            let isBuiltin = CGDisplayIsBuiltin(id) != 0
            let mode = CGDisplayCopyDisplayMode(id)
            let pixW = mode?.pixelWidth ?? Int(bounds.width)
            let pixH = mode?.pixelHeight ?? Int(bounds.height)
            let refresh = mode?.refreshRate ?? 0
            let scale = bounds.width > 0 ? Double(pixW) / Double(bounds.width) : 1.0
            let tags = [
                isMain ? "MAIN" : nil,
                isBuiltin ? "BUILTIN" : "EXTERNAL",
                CGDisplayIsAsleep(id) != 0 ? "ASLEEP" : nil,
                scale > 1.1 ? "HiDPI(\(String(format: "%.1fx", scale)))" : "LoDPI",
            ].compactMap { $0 }.joined(separator: ", ")

            print(String(
                format: "  [%u] vendor=0x%04x model=0x%04x serial=0x%08x  bounds=(%.0f,%.0f %.0fx%.0f)  pixels=%dx%d @ %.2fHz  [%@]",
                id, vendor, model, serial,
                bounds.origin.x, bounds.origin.y, bounds.size.width, bounds.size.height,
                pixW, pixH, refresh, tags
            ))
        }
    }

    static func runProbe(raw: Bool, seize: Bool, initMultitouch: Bool, durationSec: Double) {
        printDisplays()
        print("")
        print("=== USB HID Digitizers (UsagePage 0x0D / Usage 0x04) ===")

        let manager = IOHIDManagerCreate(kCFAllocatorDefault, IOOptionBits(kIOHIDOptionsTypeNone))
        let matching: [[String: Any]] = [
            [
                kIOHIDDeviceUsagePageKey as String: 0x0D,
                kIOHIDDeviceUsageKey as String: 0x04,
            ]
        ]
        IOHIDManagerSetDeviceMatchingMultiple(manager, matching as CFArray)
        let openOpts = IOOptionBits(kIOHIDOptionsTypeNone)
        let managerStatus = IOHIDManagerOpen(manager, openOpts)
        if managerStatus != kIOReturnSuccess {
            print(String(format: "  IOHIDManagerOpen returned 0x%08x", managerStatus))
        }

        let devices = (IOHIDManagerCopyDevices(manager) as? Set<IOHIDDevice>) ?? []
        if devices.isEmpty {
            print("  No HID touch screen devices found.")
            return
        }

        var targetDevice: IOHIDDevice?
        var targetInfo: HIDDescriptorInfo?
        for dev in devices.sorted(by: { intProp($0, kIOHIDLocationIDKey) < intProp($1, kIOHIDLocationIDKey) }) {
            let vid = intProp(dev, kIOHIDVendorIDKey)
            let pid = intProp(dev, kIOHIDProductIDKey)
            let loc = intProp(dev, kIOHIDLocationIDKey)
            let product = strProp(dev, kIOHIDProductKey) ?? "(unknown)"
            let mfg = strProp(dev, kIOHIDManufacturerKey) ?? "(unknown)"
            let serial = strProp(dev, kIOHIDSerialNumberKey) ?? "(none)"
            let known = KnownTouchDevice.match(vendorID: vid, productID: pid)
            let maxIn = intProp(dev, kIOHIDMaxInputReportSizeKey)

            print(String(
                format: "  VID:PID=%04x:%04x  loc=0x%x  mfg=\"%@\"  product=\"%@\"  serial=\"%@\"  maxIn=%d%@",
                vid, pid, loc, mfg, product, serial, maxIn,
                known.map { "  [KNOWN: \($0.name)]" } ?? ""
            ))

            if let desc = dataProp(dev, kIOHIDReportDescriptorKey) {
                let info = HIDDescriptorParser.parse(Array(desc))
                print("    Descriptor (\(desc.count)B): touchScreen=\(info.hasTouchScreenCollection) mouse=\(info.hasMouseCollection) slots/report=\(info.fingerSlotsPerReport) logicalMax=(\(info.logicalMaxX),\(info.logicalMaxY))")
                print(String(
                    format: "    ReportIDs: digitizer=%@ mouse=%@ featureContactMax=%@ featureInputMode=%@",
                    info.digitizerReportID.map { String(format: "0x%02x", $0) } ?? "none",
                    info.mouseReportID.map { String(format: "0x%02x", $0) } ?? "none",
                    info.contactCountMaxFeatureID.map { String(format: "0x%02x", $0) } ?? "none",
                    info.inputModeFeatureID.map { String(format: "0x%02x", $0) } ?? "none"
                ))
                if targetDevice == nil {
                    targetDevice = dev
                    targetInfo = info
                }
            }
        }

        guard raw, let dev = targetDevice else { return }

        let vid = intProp(dev, kIOHIDVendorIDKey)
        let pid = intProp(dev, kIOHIDProductIDKey)
        print("")
        print(String(format: "=== Raw Touch Stream (%04x:%04x, %.1fs, seize=%@) ===", vid, pid, durationSec, seize ? "yes" : "no"))

        let devOpenOpts = seize ? IOOptionBits(kIOHIDOptionsTypeSeizeDevice) : IOOptionBits(kIOHIDOptionsTypeNone)
        let devStatus = IOHIDDeviceOpen(dev, devOpenOpts)
        if devStatus != kIOReturnSuccess {
            print(String(format: "  ERROR: IOHIDDeviceOpen returned 0x%08x", devStatus))
            if devStatus == Int32(bitPattern: 0xE00002E2) {
                print("  -> kIOReturnNotPermitted: grant Input Monitoring permission to your terminal/wisecoco-ctl.")
            }
            return
        }
        defer { IOHIDDeviceClose(dev, devOpenOpts) }

        if let maxID = targetInfo?.contactCountMaxFeatureID {
            var buf = [UInt8](repeating: 0, count: 16)
            var len = buf.count
            let r = IOHIDDeviceGetReport(dev, kIOHIDReportTypeFeature, CFIndex(maxID), &buf, &len)
            if r == kIOReturnSuccess {
                let hex = buf.prefix(len).map { String(format: "%02x", $0) }.joined(separator: " ")
                print(String(format: "  Feature 0x%02x (ContactCountMax) read %dB: [%@]", maxID, len, hex))
            } else {
                print(String(format: "  Feature 0x%02x read failed: 0x%08x", maxID, r))
            }
        }

        if let modeID = targetInfo?.inputModeFeatureID {
            var buf = [UInt8](repeating: 0, count: 16)
            var len = buf.count
            let r = IOHIDDeviceGetReport(dev, kIOHIDReportTypeFeature, CFIndex(modeID), &buf, &len)
            if r == kIOReturnSuccess {
                let hex = buf.prefix(len).map { String(format: "%02x", $0) }.joined(separator: " ")
                print(String(format: "  Feature 0x%02x (InputMode) read %dB: [%@]", modeID, len, hex))
                if initMultitouch && len >= 2 {
                    var writeBuf = Array(buf.prefix(len))
                    writeBuf[1] = 0x03
                    let wr = IOHIDDeviceSetReport(dev, kIOHIDReportTypeFeature, CFIndex(modeID), writeBuf, writeBuf.count)
                    print(String(format: "  Feature 0x%02x (InputMode=3) write status: 0x%08x", modeID, wr))
                }
            } else {
                print(String(format: "  Feature 0x%02x read failed: 0x%08x", modeID, r))
            }
        }

        print("  Touch the Wisecoco screen now...")
        fflush(stdout)

        let ctx = RawStreamContext(
            sourceId: String(format: "%04x:%04x", vid, pid),
            logicalMax: targetInfo?.logicalMaxX ?? 32767
        )
        let unmanaged = Unmanaged.passRetained(ctx)
        defer { unmanaged.release() }

        let reportBufSize = max(64, intProp(dev, kIOHIDMaxInputReportSizeKey))
        let reportBuf = UnsafeMutablePointer<UInt8>.allocate(capacity: reportBufSize)
        defer { reportBuf.deallocate() }

        IOHIDDeviceRegisterInputReportCallback(
            dev,
            reportBuf,
            reportBufSize,
            { context, _, _, _, reportID, report, reportLength in
                guard let context else { return }
                let ctx = Unmanaged<RawStreamContext>.fromOpaque(context).takeUnretainedValue()
                let bytes = Array(UnsafeBufferPointer(start: report, count: reportLength))
                ctx.handle(reportID: reportID, bytes: bytes)
            },
            unmanaged.toOpaque()
        )

        IOHIDDeviceScheduleWithRunLoop(dev, CFRunLoopGetCurrent(), CFRunLoopMode.defaultMode.rawValue)
        CFRunLoopRunInMode(.defaultMode, durationSec, false)
        IOHIDDeviceUnscheduleFromRunLoop(dev, CFRunLoopGetCurrent(), CFRunLoopMode.defaultMode.rawValue)

        print("  Done. Received \(ctx.reportCount) raw reports (\(ctx.frameCount) parsed frames, \(ctx.mouseCount) mouse fallbacks).")
    }

    static func intProp(_ dev: IOHIDDevice, _ key: String) -> Int {
        (IOHIDDeviceGetProperty(dev, key as CFString) as? NSNumber)?.intValue ?? 0
    }

    static func strProp(_ dev: IOHIDDevice, _ key: String) -> String? {
        IOHIDDeviceGetProperty(dev, key as CFString) as? String
    }

    static func dataProp(_ dev: IOHIDDevice, _ key: String) -> Data? {
        IOHIDDeviceGetProperty(dev, key as CFString) as? Data
    }
}

final class RawStreamContext {
    private var parser: IstaricReportParser
    private var stormFilter = StormFilter()
    var reportCount = 0
    var frameCount = 0
    var mouseCount = 0

    init(sourceId: String, logicalMax: Int32) {
        self.parser = IstaricReportParser(sourceId: sourceId, logicalMax: logicalMax)
    }

    func handle(reportID: UInt32, bytes: [UInt8]) {
        reportCount += 1
        let nowNs = DispatchTime.now().uptimeNanoseconds

        let payload: [UInt8]
        if let first = bytes.first, UInt32(first) == reportID {
            payload = bytes
        } else {
            payload = [UInt8(reportID & 0xFF)] + bytes
        }

        switch parser.parse(report: payload, timestampNs: nowNs) {
        case .touchFrame(let frame):
            frameCount += 1
            let filtered = stormFilter.filter(frame)
            let desc = frame.contacts.map {
                let conf = $0.confidence ? "" : "!"
                return String(format: "#%d:%@(%.3f,%.3f%@)", $0.id, "\($0.phase)", $0.normX, $0.normY, conf)
            }.joined(separator: " ")
            let status = filtered == nil ? " [STORM-DROP]" : ""
            print(String(format: "  [TOUCH n=%d] %@%@", frame.contacts.count, desc, status))
            fflush(stdout)
        case .mouseFallback(let m):
            mouseCount += 1
            print(String(format: "  [MOUSE] btn=0x%02x wheel=%d (%.3f,%.3f)", m.buttons, m.wheel, m.normX, m.normY))
            fflush(stdout)
        case .awaitingContinuation(let expected, let soFar):
            print("  [SPLIT] awaiting continuation (\(soFar)/\(expected))")
        case .ignored:
            let hex = payload.prefix(16).map { String(format: "%02x", $0) }.joined(separator: " ")
            print(String(format: "  [RAW id=0x%02x len=%d] %@", reportID, payload.count, hex))
            fflush(stdout)
        }
    }
}
