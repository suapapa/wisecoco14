import Foundation
import IOKit
import IOKit.hid
import TouchCore

/// Single-owner USB HID Digitizer manager with:
/// - hotplug attach/removal callbacks
/// - kIOReturnNotPermitted (0xe00002e2) 3-second automatic retry loop
/// - Windows-order Feature Report init (Contact Count Max read + optional Input Mode=3 write)
/// - clean release on shutdown
final class HIDTouchManager {
    struct AttachedInfo {
        let vendorID: UInt16
        let productID: UInt16
        let serial: String?
        let product: String
        let descriptorInfo: HIDDescriptorInfo?
    }

    var onFrame: ((TouchFrame) -> Void)?
    var onStateChange: ((DaemonState, AttachedInfo?, String?) -> Void)?
    var onReportCount: ((UInt64) -> Void)?

    private let seize: Bool
    private let initMultitouchMode: Bool
    private let skipFeatureInit: Bool
    private let logRaw: Bool
    private let manager: IOHIDManager
    private var openDevice: IOHIDDevice?
    private var openDeviceOpts: IOOptionBits = 0
    private var attachedInfo: AttachedInfo?
    private var parser: IstaricReportParser?
    private var reportBuf: UnsafeMutablePointer<UInt8>?
    private var reportCount: UInt64 = 0
    private var retryTimer: DispatchSourceTimer?

    init(seize: Bool = false, initMultitouchMode: Bool = false, skipFeatureInit: Bool = false, logRaw: Bool = false) {
        self.seize = seize
        self.initMultitouchMode = initMultitouchMode
        self.skipFeatureInit = skipFeatureInit
        self.logRaw = logRaw
        self.manager = IOHIDManagerCreate(kCFAllocatorDefault, IOOptionBits(kIOHIDOptionsTypeNone))
    }

    deinit {
        stop()
    }

    func start() {
        let matching: [[String: Any]] = [
            [
                kIOHIDDeviceUsagePageKey as String: 0x0D,
                kIOHIDDeviceUsageKey as String: 0x04,
            ]
        ]
        IOHIDManagerSetDeviceMatchingMultiple(manager, matching as CFArray)

        let ctx = Unmanaged.passUnretained(self).toOpaque()
        IOHIDManagerRegisterDeviceMatchingCallback(manager, { context, _, _, device in
            guard let context else { return }
            let mgr = Unmanaged<HIDTouchManager>.fromOpaque(context).takeUnretainedValue()
            mgr.handleMatched(device)
        }, ctx)

        IOHIDManagerRegisterDeviceRemovalCallback(manager, { context, _, _, device in
            guard let context else { return }
            let mgr = Unmanaged<HIDTouchManager>.fromOpaque(context).takeUnretainedValue()
            mgr.handleRemoved(device)
        }, ctx)

        IOHIDManagerScheduleWithRunLoop(manager, CFRunLoopGetMain(), CFRunLoopMode.defaultMode.rawValue)
        let status = IOHIDManagerOpen(manager, IOOptionBits(kIOHIDOptionsTypeNone))
        if status != kIOReturnSuccess {
            onStateChange?(.needsPermission, nil, String(format: "IOHIDManagerOpen failed: 0x%08x", status))
            scheduleRetry()
        } else {
            onStateChange?(.waitingForHardware, nil, nil)
        }
    }

    func stop() {
        retryTimer?.cancel()
        retryTimer = nil
        closeCurrentDevice()
        IOHIDManagerUnscheduleFromRunLoop(manager, CFRunLoopGetMain(), CFRunLoopMode.defaultMode.rawValue)
        IOHIDManagerClose(manager, IOOptionBits(kIOHIDOptionsTypeNone))
    }

    /// Re-issues Feature Reports after macOS wake (+3s / +8s).
    func reinitFeatureReports() {
        guard let dev = openDevice, let info = attachedInfo?.descriptorInfo else { return }
        performFeatureInit(device: dev, info: info)
    }

    private func handleMatched(_ device: IOHIDDevice) {
        if openDevice != nil { return }
        let vid = UInt16(clamping: intProp(device, kIOHIDVendorIDKey))
        let pid = UInt16(clamping: intProp(device, kIOHIDProductIDKey))
        let serial = strProp(device, kIOHIDSerialNumberKey)
        let product = strProp(device, kIOHIDProductKey) ?? "HID Touch"
        let descInfo = dataProp(device, kIOHIDReportDescriptorKey).map { HIDDescriptorParser.parse(Array($0)) }

        attachedInfo = AttachedInfo(
            vendorID: vid,
            productID: pid,
            serial: serial,
            product: product,
            descriptorInfo: descInfo
        )
        attemptOpen(device)
    }

    private func attemptOpen(_ device: IOHIDDevice) {
        let opts = seize ? IOOptionBits(kIOHIDOptionsTypeSeizeDevice) : IOOptionBits(kIOHIDOptionsTypeNone)
        let status = IOHIDDeviceOpen(device, opts)
        if status == Int32(bitPattern: 0xE00002E2) {
            onStateChange?(.needsPermission, attachedInfo, "Input Monitoring permission required (0xe00002e2); retrying in 3s")
            scheduleRetry(for: device)
            return
        }
        guard status == kIOReturnSuccess else {
            onStateChange?(.waitingForHardware, attachedInfo, String(format: "IOHIDDeviceOpen failed: 0x%08x", status))
            scheduleRetry(for: device)
            return
        }

        retryTimer?.cancel()
        retryTimer = nil
        openDevice = device
        openDeviceOpts = opts

        if let info = attachedInfo?.descriptorInfo {
            performFeatureInit(device: device, info: info)
        }

        let vid = attachedInfo?.vendorID ?? 0
        let pid = attachedInfo?.productID ?? 0
        let maxX = attachedInfo?.descriptorInfo?.logicalMaxX ?? 32767
        parser = IstaricReportParser(
            sourceId: String(format: "%04x:%04x", vid, pid),
            logicalMax: maxX
        )

        let bufSize = max(64, intProp(device, kIOHIDMaxInputReportSizeKey))
        let buf = UnsafeMutablePointer<UInt8>.allocate(capacity: bufSize)
        reportBuf = buf

        let ctx = Unmanaged.passUnretained(self).toOpaque()
        IOHIDDeviceRegisterInputReportCallback(
            device,
            buf,
            bufSize,
            { context, _, _, _, reportID, report, reportLength in
                guard let context else { return }
                let mgr = Unmanaged<HIDTouchManager>.fromOpaque(context).takeUnretainedValue()
                let bytes = Array(UnsafeBufferPointer(start: report, count: reportLength))
                mgr.handleInputReport(reportID: reportID, bytes: bytes)
            },
            ctx
        )
        IOHIDDeviceScheduleWithRunLoop(device, CFRunLoopGetMain(), CFRunLoopMode.defaultMode.rawValue)
        onStateChange?(.active, attachedInfo, nil)
    }

    private func handleRemoved(_ device: IOHIDDevice) {
        if let cur = openDevice, CFEqual(cur, device) {
            closeCurrentDevice()
            attachedInfo = nil
            onStateChange?(.waitingForHardware, nil, "Device disconnected")
        }
    }

    private func closeCurrentDevice() {
        if let dev = openDevice {
            IOHIDDeviceUnscheduleFromRunLoop(dev, CFRunLoopGetMain(), CFRunLoopMode.defaultMode.rawValue)
            IOHIDDeviceClose(dev, openDeviceOpts)
            openDevice = nil
        }
        if let buf = reportBuf {
            buf.deallocate()
            reportBuf = nil
        }
        parser?.reset()
    }

    private func performFeatureInit(device: IOHIDDevice, info: HIDDescriptorInfo) {
        if skipFeatureInit {
            print("[wisecoco-bard] Skipping Feature Report init (--no-feature-init)")
            fflush(stdout)
            return
        }
        // Istaric 3632:0503 responds with bogus USB LANGID [04 03 09 04] to GET_REPORT(Feature).
        // Skip GET_REPORT by default unless explicitly writing --init-mt.
        if attachedInfo?.vendorID == 0x3632 && attachedInfo?.productID == 0x0503 && !initMultitouchMode {
            print("[wisecoco-bard] Istaric 3632:0503 detected: skipping buggy Feature GET_REPORT (use --init-mt to force)")
            fflush(stdout)
            return
        }
        if let maxID = info.contactCountMaxFeatureID {
            var buf = [UInt8](repeating: 0, count: 16)
            var len = buf.count
            let r = IOHIDDeviceGetReport(device, kIOHIDReportTypeFeature, CFIndex(maxID), &buf, &len)
            if r == kIOReturnSuccess {
                let hex = buf.prefix(len).map { String(format: "%02x", $0) }.joined(separator: " ")
                print(String(format: "[wisecoco-bard] Feature 0x%02x (ContactCountMax) = [%@]", maxID, hex))
            } else {
                print(String(format: "[wisecoco-bard] Feature 0x%02x read failed: 0x%08x", maxID, r))
            }
        }
        if let modeID = info.inputModeFeatureID {
            var buf = [UInt8](repeating: 0, count: 16)
            var len = buf.count
            let r = IOHIDDeviceGetReport(device, kIOHIDReportTypeFeature, CFIndex(modeID), &buf, &len)
            if r == kIOReturnSuccess {
                let hex = buf.prefix(len).map { String(format: "%02x", $0) }.joined(separator: " ")
                print(String(format: "[wisecoco-bard] Feature 0x%02x (InputMode) = [%@]", modeID, hex))
            } else {
                print(String(format: "[wisecoco-bard] Feature 0x%02x read failed: 0x%08x", modeID, r))
            }
            if initMultitouchMode {
                // Descriptor specifies 3-byte Feature Report: [ReportID, InputMode(3=MT), DeviceID(0)]
                // Do NOT echo back bogus LANGID bytes like [04 03 09 04].
                let writeBuf: [UInt8] = [modeID, 0x03, 0x00]
                let wr = IOHIDDeviceSetReport(device, kIOHIDReportTypeFeature, CFIndex(modeID), writeBuf, writeBuf.count)
                print(String(format: "[wisecoco-bard] Feature 0x%02x (InputMode=3) write [%02x 03 00] = 0x%08x", modeID, modeID, wr))
            }
        }
        fflush(stdout)
    }

    private func handleInputReport(reportID: UInt32, bytes: [UInt8]) {
        reportCount += 1
        onReportCount?(reportCount)

        let payload: [UInt8]
        if let first = bytes.first, UInt32(first) == reportID {
            payload = bytes
        } else {
            payload = [UInt8(reportID & 0xFF)] + bytes
        }

        if logRaw {
            let hex = payload.prefix(16).map { String(format: "%02x", $0) }.joined(separator: " ")
            print(String(format: "[wisecoco-bard] RAW id=0x%02x len=%d [%@]", reportID, payload.count, hex))
            fflush(stdout)
        }

        let nowNs = DispatchTime.now().uptimeNanoseconds
        guard let result = parser?.parse(report: payload, timestampNs: nowNs) else { return }
        if case .touchFrame(let frame) = result {
            onFrame?(frame)
        }
    }

    private func scheduleRetry(for device: IOHIDDevice? = nil) {
        retryTimer?.cancel()
        let timer = DispatchSource.makeTimerSource(queue: .main)
        timer.schedule(deadline: .now() + 3.0)
        timer.setEventHandler { [weak self] in
            guard let self else { return }
            if let device {
                self.attemptOpen(device)
            } else {
                let status = IOHIDManagerOpen(self.manager, IOOptionBits(kIOHIDOptionsTypeNone))
                if status == kIOReturnSuccess {
                    self.onStateChange?(.waitingForHardware, nil, nil)
                } else {
                    self.scheduleRetry()
                }
            }
        }
        retryTimer = timer
        timer.resume()
    }

    private func intProp(_ dev: IOHIDDevice, _ key: String) -> Int {
        (IOHIDDeviceGetProperty(dev, key as CFString) as? NSNumber)?.intValue ?? 0
    }

    private func strProp(_ dev: IOHIDDevice, _ key: String) -> String? {
        IOHIDDeviceGetProperty(dev, key as CFString) as? String
    }

    private func dataProp(_ dev: IOHIDDevice, _ key: String) -> Data? {
        IOHIDDeviceGetProperty(dev, key as CFString) as? Data
    }
}
