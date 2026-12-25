import Foundation

/// Parsed summary of a USB HID Report Descriptor focusing on Digitizer (0x0D) layouts.
public struct HIDDescriptorInfo: Sendable, Equatable {
    public struct FingerLayout: Sendable, Equatable {
        public let reportID: UInt8?
        public let logicalMinX: Int32
        public let logicalMaxX: Int32
        public let logicalMinY: Int32
        public let logicalMaxY: Int32
        public let hasConfidence: Bool
        public let hasInRange: Bool
        public let hasWidthHeight: Bool
    }

    public let hasTouchScreenCollection: Bool
    public let hasMouseCollection: Bool
    public let fingerSlotsPerReport: Int
    public let digitizerReportID: UInt8?
    public let mouseReportID: UInt8?
    public let contactCountMaxFeatureID: UInt8?
    public let inputModeFeatureID: UInt8?
    public let logicalMaxX: Int32
    public let logicalMaxY: Int32
    public let fingerLayouts: [FingerLayout]

    public init(
        hasTouchScreenCollection: Bool,
        hasMouseCollection: Bool,
        fingerSlotsPerReport: Int,
        digitizerReportID: UInt8?,
        mouseReportID: UInt8?,
        contactCountMaxFeatureID: UInt8?,
        inputModeFeatureID: UInt8?,
        logicalMaxX: Int32,
        logicalMaxY: Int32,
        fingerLayouts: [FingerLayout]
    ) {
        self.hasTouchScreenCollection = hasTouchScreenCollection
        self.hasMouseCollection = hasMouseCollection
        self.fingerSlotsPerReport = fingerSlotsPerReport
        self.digitizerReportID = digitizerReportID
        self.mouseReportID = mouseReportID
        self.contactCountMaxFeatureID = contactCountMaxFeatureID
        self.inputModeFeatureID = inputModeFeatureID
        self.logicalMaxX = logicalMaxX
        self.logicalMaxY = logicalMaxY
        self.fingerLayouts = fingerLayouts
    }
}

public enum HIDDescriptorParser {
    /// Parses raw USB HID Report Descriptor bytes to discover Digitizer/Mouse/Feature report IDs.
    public static func parse(_ bytes: [UInt8]) -> HIDDescriptorInfo {
        var i = 0
        var usagePage: UInt32 = 0
        var pendingUsages: [(page: UInt32, usage: UInt32)] = []
        var reportID: UInt8? = nil
        var logicalMin: Int32 = 0
        var logicalMax: Int32 = 0

        var collectionStack: [(type: UInt8, page: UInt32, usage: UInt32)] = []
        var globalStateStack: [(usagePage: UInt32, logicalMin: Int32, logicalMax: Int32, reportID: UInt8?)] = []

        var hasTouchScreen = false
        var hasMouse = false
        var digitizerReportID: UInt8? = nil
        var mouseReportID: UInt8? = nil
        var contactCountMaxFeatureID: UInt8? = nil
        var inputModeFeatureID: UInt8? = nil
        var maxX: Int32 = 32767
        var maxY: Int32 = 32767
        var layouts: [HIDDescriptorInfo.FingerLayout] = []

        var currentFingerHasConfidence = false
        var currentFingerHasInRange = false
        var currentFingerHasWH = false
        var currentFingerMinX: Int32 = 0
        var currentFingerMaxX: Int32 = 32767
        var currentFingerMinY: Int32 = 0
        var currentFingerMaxY: Int32 = 32767

        func inTopCollection(page: UInt32, usage: UInt32) -> Bool {
            collectionStack.contains { $0.page == page && $0.usage == usage }
        }

        func inFingerCollection() -> Bool {
            collectionStack.last.map { $0.page == 0x0D && $0.usage == 0x22 } ?? false
        }

        while i < bytes.count {
            let prefix = bytes[i]
            if prefix == 0xFE { // Long item
                if i + 2 >= bytes.count { break }
                let len = Int(bytes[i + 1])
                i += 3 + len
                continue
            }
            let sizeCode = prefix & 0x03
            let size = (sizeCode == 3) ? 4 : Int(sizeCode)
            let type = (prefix >> 2) & 0x03
            let tag = (prefix >> 4) & 0x0F
            if i + 1 + size > bytes.count { break }

            var rawVal: UInt32 = 0
            for j in 0..<size {
                rawVal |= UInt32(bytes[i + 1 + j]) << (j * 8)
            }
            let signedVal: Int32 = {
                switch size {
                case 1: return Int32(Int8(bitPattern: UInt8(rawVal & 0xFF)))
                case 2: return Int32(Int16(bitPattern: UInt16(rawVal & 0xFFFF)))
                case 4: return Int32(bitPattern: rawVal)
                default: return 0
                }
            }()

            switch (type, tag) {
            case (1, 0): // Usage Page
                usagePage = rawVal
            case (1, 1): // Logical Minimum
                logicalMin = signedVal
            case (1, 2): // Logical Maximum
                logicalMax = signedVal
            case (1, 8): // Report ID
                reportID = UInt8(rawVal & 0xFF)
            case (1, 10): // Push
                globalStateStack.append((usagePage, logicalMin, logicalMax, reportID))
            case (1, 11): // Pop
                if let s = globalStateStack.popLast() {
                    usagePage = s.usagePage
                    logicalMin = s.logicalMin
                    logicalMax = s.logicalMax
                    reportID = s.reportID
                }
            case (2, 0): // Usage
                let uPage = (size == 4) ? (rawVal >> 16) : usagePage
                let uVal = (size == 4) ? (rawVal & 0xFFFF) : rawVal
                pendingUsages.append((uPage, uVal))
            case (0, 10): // Collection
                let u = pendingUsages.last ?? (usagePage, 0)
                collectionStack.append((UInt8(rawVal & 0xFF), u.page, u.usage))
                if u.page == 0x0D && u.usage == 0x04 {
                    hasTouchScreen = true
                } else if u.page == 0x01 && u.usage == 0x02 {
                    hasMouse = true
                } else if u.page == 0x0D && u.usage == 0x22 {
                    currentFingerHasConfidence = false
                    currentFingerHasInRange = false
                    currentFingerHasWH = false
                    currentFingerMinX = 0
                    currentFingerMaxX = 32767
                    currentFingerMinY = 0
                    currentFingerMaxY = 32767
                    if inTopCollection(page: 0x0D, usage: 0x04), digitizerReportID == nil {
                        digitizerReportID = reportID
                    }
                }
                pendingUsages.removeAll(keepingCapacity: true)
            case (0, 12): // End Collection
                if let closed = collectionStack.popLast() {
                    if closed.page == 0x0D && closed.usage == 0x22 {
                        layouts.append(HIDDescriptorInfo.FingerLayout(
                            reportID: reportID,
                            logicalMinX: currentFingerMinX,
                            logicalMaxX: currentFingerMaxX,
                            logicalMinY: currentFingerMinY,
                            logicalMaxY: currentFingerMaxY,
                            hasConfidence: currentFingerHasConfidence,
                            hasInRange: currentFingerHasInRange,
                            hasWidthHeight: currentFingerHasWH
                        ))
                        maxX = currentFingerMaxX
                        maxY = currentFingerMaxY
                    }
                }
                pendingUsages.removeAll(keepingCapacity: true)
            case (0, 8): // Input
                if inTopCollection(page: 0x01, usage: 0x02), mouseReportID == nil {
                    mouseReportID = reportID
                }
                if inFingerCollection() {
                    for u in pendingUsages {
                        if u.page == 0x0D && u.usage == 0x47 { currentFingerHasConfidence = true }
                        if u.page == 0x0D && u.usage == 0x32 { currentFingerHasInRange = true }
                        if u.page == 0x0D && (u.usage == 0x48 || u.usage == 0x49) { currentFingerHasWH = true }
                        if u.page == 0x01 && u.usage == 0x30 {
                            currentFingerMinX = logicalMin
                            currentFingerMaxX = logicalMax > 0 ? logicalMax : 32767
                        }
                        if u.page == 0x01 && u.usage == 0x31 {
                            currentFingerMinY = logicalMin
                            currentFingerMaxY = logicalMax > 0 ? logicalMax : 32767
                        }
                    }
                }
                pendingUsages.removeAll(keepingCapacity: true)
            case (0, 11): // Feature
                for u in pendingUsages {
                    if u.page == 0x0D && u.usage == 0x55 {
                        contactCountMaxFeatureID = reportID
                    }
                    if u.page == 0x0D && u.usage == 0x52 {
                        inputModeFeatureID = reportID
                    }
                }
                pendingUsages.removeAll(keepingCapacity: true)
            case (0, 9): // Output
                pendingUsages.removeAll(keepingCapacity: true)
            default:
                break
            }
            i += 1 + size
        }

        return HIDDescriptorInfo(
            hasTouchScreenCollection: hasTouchScreen,
            hasMouseCollection: hasMouse,
            fingerSlotsPerReport: layouts.count,
            digitizerReportID: digitizerReportID,
            mouseReportID: mouseReportID,
            contactCountMaxFeatureID: contactCountMaxFeatureID,
            inputModeFeatureID: inputModeFeatureID,
            logicalMaxX: maxX,
            logicalMaxY: maxY,
            fingerLayouts: layouts
        )
    }
}

/// Stateful parser for Istaric 3632:0503 (Report ID 0x22 hybrid multitouch + 0x23 mouse).
/// Reassembles multi-packet frames when >5 fingers are active (up to 10 contacts).
public struct IstaricReportParser: Sendable {
    public static let digitizerReportID: UInt8 = 0x22
    public static let mouseReportID: UInt8 = 0x23
    public static let slotsPerReport = 5
    public static let slotByteSize = 10
    public static let minimumDigitizerReportLength = 1 + slotsPerReport * slotByteSize + 1 // 52 bytes (full 56B)
    public static let minimumMouseReportLength = 7 // ID + btn + wheel + X(2) + Y(2)

    public struct MouseFallbackReport: Sendable, Equatable {
        public let buttons: UInt8
        public let wheel: Int8
        public let normX: Double
        public let normY: Double
    }

    public enum ParseResult: Sendable, Equatable {
        case touchFrame(TouchFrame)
        case mouseFallback(MouseFallbackReport)
        case awaitingContinuation(expectedTotal: Int, receivedSoFar: Int)
        case ignored
    }

    private let sourceId: String
    private let logicalMax: Double
    private var activeContactIDs: Set<UInt8> = []
    private var pendingContacts: [TouchContact] = []
    private var pendingExpectedCount: Int = 0
    private var lastPositions: [UInt8: Point2D] = [:]

    public init(sourceId: String = "istaric-3632:0503", logicalMax: Int32 = 32767) {
        self.sourceId = sourceId
        self.logicalMax = Double(max(1, logicalMax))
    }

    public mutating func reset() {
        activeContactIDs.removeAll()
        pendingContacts.removeAll()
        pendingExpectedCount = 0
        lastPositions.removeAll()
    }

    public mutating func parse(report: [UInt8], timestampNs: UInt64) -> ParseResult {
        guard let reportID = report.first else { return .ignored }

        if reportID == Self.mouseReportID {
            guard report.count >= Self.minimumMouseReportLength else { return .ignored }
            let buttons = report[1]
            let wheel = Int8(bitPattern: report[2])
            let rawX = readUInt16LE(report, offset: 3)
            let rawY = readUInt16LE(report, offset: 5)
            return .mouseFallback(MouseFallbackReport(
                buttons: buttons,
                wheel: wheel,
                normX: min(max(Double(rawX) / logicalMax, 0.0), 1.0),
                normY: min(max(Double(rawY) / logicalMax, 0.0), 1.0)
            ))
        }

        guard reportID == Self.digitizerReportID,
              report.count >= Self.minimumDigitizerReportLength else {
            return .ignored
        }

        let contactCountOffset = 1 + Self.slotsPerReport * Self.slotByteSize // 51
        let declaredCount = Int(report[contactCountOffset])

        // Hybrid HID multitouch rule (Microsoft spec):
        // First packet of a frame carries declaredCount > 0; continuation packets carry 0.
        if declaredCount > 0 {
            pendingContacts.removeAll(keepingCapacity: true)
            pendingExpectedCount = declaredCount
        } else if pendingExpectedCount == 0 {
            // Standalone report with 0 count -> treat as all fingers lifted if any were active
            let ended = emitEndedContacts(seenIDs: [])
            if ended.isEmpty {
                return .ignored
            }
            return .touchFrame(TouchFrame(timestampNs: timestampNs, sourceId: sourceId, contacts: ended))
        }

        let slotsToRead = declaredCount > 0
            ? min(Self.slotsPerReport, declaredCount)
            : min(Self.slotsPerReport, max(0, pendingExpectedCount - pendingContacts.count))

        for slot in 0..<slotsToRead {
            let base = 1 + slot * Self.slotByteSize
            let flags = report[base]
            let tipSwitch = (flags & 0x01) != 0
            let confidence = (flags & 0x04) != 0
            let id = report[base + 1]
            let rawX = readUInt16LE(report, offset: base + 2)
            let rawY = readUInt16LE(report, offset: base + 4)
            let rawW = readUInt16LE(report, offset: base + 6)
            let rawH = readUInt16LE(report, offset: base + 8)

            let nx = min(max(Double(rawX) / logicalMax, 0.0), 1.0)
            let ny = min(max(Double(rawY) / logicalMax, 0.0), 1.0)
            let w = rawW > 0 ? Double(rawW) / logicalMax : nil
            let h = rawH > 0 ? Double(rawH) / logicalMax : nil

            let phase: TouchPhase
            if tipSwitch {
                if let prev = lastPositions[id], activeContactIDs.contains(id) {
                    phase = (prev.distance(to: Point2D(x: nx, y: ny)) < 1e-4) ? .stationary : .moved
                } else {
                    phase = .began
                }
            } else {
                phase = .ended
            }

            pendingContacts.append(TouchContact(
                id: id,
                phase: phase,
                normX: nx,
                normY: ny,
                confidence: confidence,
                width: w,
                height: h
            ))
        }

        if pendingContacts.count < pendingExpectedCount {
            return .awaitingContinuation(
                expectedTotal: pendingExpectedCount,
                receivedSoFar: pendingContacts.count
            )
        }

        var finalized = pendingContacts
        pendingContacts.removeAll(keepingCapacity: true)
        pendingExpectedCount = 0

        var stillActive: Set<UInt8> = []
        var reportedIDs: Set<UInt8> = []
        for c in finalized {
            reportedIDs.insert(c.id)
            if c.phase != .ended && c.phase != .cancelled {
                stillActive.insert(c.id)
                lastPositions[c.id] = c.point
            } else {
                lastPositions.removeValue(forKey: c.id)
            }
        }

        // Synthesize .ended for contacts that vanished between frames
        let missing = activeContactIDs.subtracting(reportedIDs)
        for id in missing.sorted() {
            let p = lastPositions.removeValue(forKey: id) ?? Point2D(x: 0, y: 0)
            finalized.append(TouchContact(id: id, phase: .ended, normX: p.x, normY: p.y))
        }
        activeContactIDs = stillActive

        return .touchFrame(TouchFrame(
            timestampNs: timestampNs,
            sourceId: sourceId,
            contacts: finalized
        ))
    }

    private mutating func emitEndedContacts(seenIDs: Set<UInt8>) -> [TouchContact] {
        let missing = activeContactIDs.subtracting(seenIDs)
        var ended: [TouchContact] = []
        for id in missing.sorted() {
            let p = lastPositions.removeValue(forKey: id) ?? Point2D(x: 0, y: 0)
            ended.append(TouchContact(id: id, phase: .ended, normX: p.x, normY: p.y))
        }
        activeContactIDs = seenIDs
        return ended
    }

    private func readUInt16LE(_ bytes: [UInt8], offset: Int) -> UInt16 {
        UInt16(bytes[offset]) | (UInt16(bytes[offset + 1]) << 8)
    }
}
