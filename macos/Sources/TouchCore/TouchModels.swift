import Foundation

public enum TouchPhase: UInt8, Sendable, Codable, Equatable {
    case began = 0
    case moved = 1
    case stationary = 2
    case ended = 3
    case cancelled = 4
}

public struct Point2D: Sendable, Codable, Equatable {
    public var x: Double
    public var y: Double

    public init(x: Double, y: Double) {
        self.x = x
        self.y = y
    }

    public func distance(to other: Point2D) -> Double {
        hypot(x - other.x, y - other.y)
    }

    public func clampedToUnit() -> Point2D {
        Point2D(
            x: min(max(x, 0.0), 1.0),
            y: min(max(y, 0.0), 1.0)
        )
    }
}

public struct TouchContact: Sendable, Codable, Equatable {
    public let id: UInt8
    public let phase: TouchPhase
    public let normX: Double
    public let normY: Double
    public let confidence: Bool
    public let width: Double?
    public let height: Double?

    public init(
        id: UInt8,
        phase: TouchPhase,
        normX: Double,
        normY: Double,
        confidence: Bool = true,
        width: Double? = nil,
        height: Double? = nil
    ) {
        self.id = id
        self.phase = phase
        self.normX = normX
        self.normY = normY
        self.confidence = confidence
        self.width = width
        self.height = height
    }

    public var point: Point2D { Point2D(x: normX, y: normY) }
}

public struct TouchFrame: Sendable, Codable, Equatable {
    public let timestampNs: UInt64
    public let sourceId: String
    public let contacts: [TouchContact]

    public init(timestampNs: UInt64, sourceId: String, contacts: [TouchContact]) {
        self.timestampNs = timestampNs
        self.sourceId = sourceId
        self.contacts = contacts
    }
}

public enum DisplayRotation: Int, Sendable, Codable, Equatable, CaseIterable {
    case deg0 = 0
    case deg90 = 90
    case deg180 = 180
    case deg270 = 270

    /// Transforms panel-native normalized coordinates (0...1) into display orientation.
    public func apply(to p: Point2D) -> Point2D {
        switch self {
        case .deg0:
            return p
        case .deg90:
            return Point2D(x: 1.0 - p.y, y: p.x)
        case .deg180:
            return Point2D(x: 1.0 - p.x, y: 1.0 - p.y)
        case .deg270:
            return Point2D(x: p.y, y: 1.0 - p.x)
        }
    }
}

public struct KnownTouchDevice: Sendable, Equatable {
    public let vendorID: UInt16
    public let productID: UInt16
    public let name: String
    public let maxContacts: Int
    public let requiresInputModeFeature: Bool
    public let digitizerReportID: UInt8?
    public let mouseReportID: UInt8?
    public let contactCountMaxFeatureID: UInt8?
    public let inputModeFeatureID: UInt8?

    public init(
        vendorID: UInt16,
        productID: UInt16,
        name: String,
        maxContacts: Int = 10,
        requiresInputModeFeature: Bool = true,
        digitizerReportID: UInt8? = nil,
        mouseReportID: UInt8? = nil,
        contactCountMaxFeatureID: UInt8? = nil,
        inputModeFeatureID: UInt8? = nil
    ) {
        self.vendorID = vendorID
        self.productID = productID
        self.name = name
        self.maxContacts = maxContacts
        self.requiresInputModeFeature = requiresInputModeFeature
        self.digitizerReportID = digitizerReportID
        self.mouseReportID = mouseReportID
        self.contactCountMaxFeatureID = contactCountMaxFeatureID
        self.inputModeFeatureID = inputModeFeatureID
    }

    public static let istaric3632 = KnownTouchDevice(
        vendorID: 0x3632,
        productID: 0x0503,
        name: "Istaric Touch Screen (Wisecoco 14\")",
        maxContacts: 10,
        requiresInputModeFeature: true,
        digitizerReportID: 0x22,
        mouseReportID: 0x23,
        contactCountMaxFeatureID: 0x02,
        inputModeFeatureID: 0x05
    )

    public static let ilitek222a = KnownTouchDevice(
        vendorID: 0x222A,
        productID: 0x0001,
        name: "ILITEK Multi-Touch (Wisecoco 14\" rev)",
        maxContacts: 10,
        requiresInputModeFeature: true
    )

    public static let wch27c0 = KnownTouchDevice(
        vendorID: 0x27C0,
        productID: 0x0859,
        name: "WCH Digitizer/Mouse Hybrid",
        maxContacts: 10,
        requiresInputModeFeature: true
    )

    public static let all: [KnownTouchDevice] = [.istaric3632, .ilitek222a, .wch27c0]

    public static func match(vendorID: Int, productID: Int) -> KnownTouchDevice? {
        all.first { Int($0.vendorID) == vendorID && Int($0.productID) == productID }
    }
}

public struct DirtyRect: Sendable, Codable, Equatable {
    public var x: Int
    public var y: Int
    public var width: Int
    public var height: Int

    public init(x: Int, y: Int, width: Int, height: Int) {
        self.x = x
        self.y = y
        self.width = width
        self.height = height
    }

    public var maxX: Int { x + width }
    public var maxY: Int { y + height }
    public var isEmpty: Bool { width <= 0 || height <= 0 }
    public var area: Int { max(0, width) * max(0, height) }

    public func intersectsOrTouches(_ other: DirtyRect) -> Bool {
        !(maxX < other.x || other.maxX < x || maxY < other.y || other.maxY < y)
    }

    public func union(with other: DirtyRect) -> DirtyRect {
        let minX = min(x, other.x)
        let minY = min(y, other.y)
        let endX = max(maxX, other.maxX)
        let endY = max(maxY, other.maxY)
        return DirtyRect(x: minX, y: minY, width: endX - minX, height: endY - minY)
    }

    public func clamped(toWidth maxW: Int, height maxH: Int) -> DirtyRect? {
        let nx = max(0, x)
        let ny = max(0, y)
        let endX = min(maxW, maxX)
        let endY = min(maxH, maxY)
        let r = DirtyRect(x: nx, y: ny, width: endX - nx, height: endY - ny)
        return r.isEmpty ? nil : r
    }
}
