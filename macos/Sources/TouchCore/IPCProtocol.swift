import Foundation

public struct DaemonStatus: Sendable, Codable, Equatable {
    public var state: DaemonState
    public var mode: DaemonMode
    public var deviceVIDPID: String?
    public var deviceProduct: String?
    public var displayID: UInt32?
    public var displayBounds: String?
    public var reportCount: UInt64
    public var frameCount: UInt64
    public var stormMode: Bool
    public var stormDropped: Int
    public var lastError: String?
    public var surfaceActive: Bool

    private enum CodingKeys: String, CodingKey {
        case state, mode, deviceVIDPID, deviceProduct, displayID, displayBounds
        case reportCount, frameCount, stormMode, stormDropped, lastError, surfaceActive
    }

    public init(
        state: DaemonState,
        mode: DaemonMode,
        deviceVIDPID: String? = nil,
        deviceProduct: String? = nil,
        displayID: UInt32? = nil,
        displayBounds: String? = nil,
        reportCount: UInt64 = 0,
        frameCount: UInt64 = 0,
        stormMode: Bool = false,
        stormDropped: Int = 0,
        lastError: String? = nil,
        surfaceActive: Bool = false
    ) {
        self.state = state
        self.mode = mode
        self.deviceVIDPID = deviceVIDPID
        self.deviceProduct = deviceProduct
        self.displayID = displayID
        self.displayBounds = displayBounds
        self.reportCount = reportCount
        self.frameCount = frameCount
        self.stormMode = stormMode
        self.stormDropped = stormDropped
        self.lastError = lastError
        self.surfaceActive = surfaceActive
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.state = try c.decode(DaemonState.self, forKey: .state)
        self.mode = try c.decode(DaemonMode.self, forKey: .mode)
        self.deviceVIDPID = try c.decodeIfPresent(String.self, forKey: .deviceVIDPID)
        self.deviceProduct = try c.decodeIfPresent(String.self, forKey: .deviceProduct)
        self.displayID = try c.decodeIfPresent(UInt32.self, forKey: .displayID)
        self.displayBounds = try c.decodeIfPresent(String.self, forKey: .displayBounds)
        self.reportCount = try c.decode(UInt64.self, forKey: .reportCount)
        self.frameCount = try c.decode(UInt64.self, forKey: .frameCount)
        self.stormMode = try c.decode(Bool.self, forKey: .stormMode)
        self.stormDropped = try c.decode(Int.self, forKey: .stormDropped)
        self.lastError = try c.decodeIfPresent(String.self, forKey: .lastError)
        self.surfaceActive = try c.decodeIfPresent(Bool.self, forKey: .surfaceActive) ?? false
    }
}

public struct FramebufferSpec: Sendable, Codable, Equatable {
    public var width: Int
    public var height: Int
    public var bytesPerRow: Int
    public var format: String
    public var shmNames: [String]

    public init(
        width: Int,
        height: Int,
        bytesPerRow: Int,
        format: String = "BGRA8888",
        shmNames: [String]
    ) {
        self.width = width
        self.height = height
        self.bytesPerRow = bytesPerRow
        self.format = format
        self.shmNames = shmNames
    }
}

public enum IPCMessage: Sendable, Codable, Equatable {
    case getStatus
    case setMode(DaemonMode)
    case setPaused(Bool)
    case subscribeTouch
    case fbAcquire(width: Int, height: Int, format: String)
    case fbAcquired(FramebufferSpec)
    case fbCommit(bufferIdx: Int, rects: [DirtyRect])
    case fbReleased(bufferIdx: Int, frameSeq: UInt64, surfaceActive: Bool = true)
    case status(DaemonStatus)
    case touchFrame(TouchFrame)
    case ack(String)
    case error(String)

    private enum CodingKeys: String, CodingKey {
        case type, mode, paused, status, frame, message
        case width, height, format, spec
        case bufferIdx = "buffer_idx"
        case rects
        case frameSeq = "frame_seq"
        case surfaceActive = "surface_active"
    }

    private enum Kind: String, Codable {
        case getStatus = "get_status"
        case setMode = "set_mode"
        case setPaused = "set_paused"
        case subscribeTouch = "subscribe_touch"
        case fbAcquire = "fb_acquire"
        case fbAcquired = "fb_acquired"
        case fbCommit = "fb_commit"
        case fbReleased = "fb_released"
        case status
        case touchFrame = "touch_frame"
        case ack
        case error
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let kind = try c.decode(Kind.self, forKey: .type)
        switch kind {
        case .getStatus: self = .getStatus
        case .setMode: self = .setMode(try c.decode(DaemonMode.self, forKey: .mode))
        case .setPaused: self = .setPaused(try c.decode(Bool.self, forKey: .paused))
        case .subscribeTouch: self = .subscribeTouch
        case .fbAcquire:
            self = .fbAcquire(
                width: try c.decode(Int.self, forKey: .width),
                height: try c.decode(Int.self, forKey: .height),
                format: try c.decodeIfPresent(String.self, forKey: .format) ?? "BGRA8888"
            )
        case .fbAcquired:
            self = .fbAcquired(try c.decode(FramebufferSpec.self, forKey: .spec))
        case .fbCommit:
            self = .fbCommit(
                bufferIdx: try c.decode(Int.self, forKey: .bufferIdx),
                rects: try c.decodeIfPresent([DirtyRect].self, forKey: .rects) ?? []
            )
        case .fbReleased:
            self = .fbReleased(
                bufferIdx: try c.decode(Int.self, forKey: .bufferIdx),
                frameSeq: try c.decode(UInt64.self, forKey: .frameSeq),
                surfaceActive: try c.decodeIfPresent(Bool.self, forKey: .surfaceActive) ?? true
            )
        case .status: self = .status(try c.decode(DaemonStatus.self, forKey: .status))
        case .touchFrame: self = .touchFrame(try c.decode(TouchFrame.self, forKey: .frame))
        case .ack: self = .ack(try c.decode(String.self, forKey: .message))
        case .error: self = .error(try c.decode(String.self, forKey: .message))
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .getStatus:
            try c.encode(Kind.getStatus, forKey: .type)
        case .setMode(let mode):
            try c.encode(Kind.setMode, forKey: .type)
            try c.encode(mode, forKey: .mode)
        case .setPaused(let paused):
            try c.encode(Kind.setPaused, forKey: .type)
            try c.encode(paused, forKey: .paused)
        case .subscribeTouch:
            try c.encode(Kind.subscribeTouch, forKey: .type)
        case .fbAcquire(let width, let height, let format):
            try c.encode(Kind.fbAcquire, forKey: .type)
            try c.encode(width, forKey: .width)
            try c.encode(height, forKey: .height)
            try c.encode(format, forKey: .format)
        case .fbAcquired(let spec):
            try c.encode(Kind.fbAcquired, forKey: .type)
            try c.encode(spec, forKey: .spec)
        case .fbCommit(let bufferIdx, let rects):
            try c.encode(Kind.fbCommit, forKey: .type)
            try c.encode(bufferIdx, forKey: .bufferIdx)
            try c.encode(rects, forKey: .rects)
        case .fbReleased(let bufferIdx, let frameSeq, let surfaceActive):
            try c.encode(Kind.fbReleased, forKey: .type)
            try c.encode(bufferIdx, forKey: .bufferIdx)
            try c.encode(frameSeq, forKey: .frameSeq)
            try c.encode(surfaceActive, forKey: .surfaceActive)
        case .status(let s):
            try c.encode(Kind.status, forKey: .type)
            try c.encode(s, forKey: .status)
        case .touchFrame(let f):
            try c.encode(Kind.touchFrame, forKey: .type)
            try c.encode(f, forKey: .frame)
        case .ack(let msg):
            try c.encode(Kind.ack, forKey: .type)
            try c.encode(msg, forKey: .message)
        case .error(let msg):
            try c.encode(Kind.error, forKey: .type)
            try c.encode(msg, forKey: .message)
        }
    }
}

/// 4-byte Little-Endian length-prefixed JSON framing over Unix Domain Socket.
public enum IPCFraming {
    public static let defaultSocketPath: String = {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("Library/Application Support")
        return base.appendingPathComponent("WisecocoBar/run/bard.sock").path
    }()

    public static func encode(_ message: IPCMessage) throws -> [UInt8] {
        let payload = try JSONEncoder().encode(message)
        let len = UInt32(payload.count)
        var out: [UInt8] = [
            UInt8(len & 0xFF),
            UInt8((len >> 8) & 0xFF),
            UInt8((len >> 16) & 0xFF),
            UInt8((len >> 24) & 0xFF),
        ]
        out.append(contentsOf: payload)
        return out
    }

    public static func decode(from buffer: inout [UInt8]) throws -> IPCMessage? {
        guard buffer.count >= 4 else { return nil }
        let len = Int(UInt32(buffer[0])
            | (UInt32(buffer[1]) << 8)
            | (UInt32(buffer[2]) << 16)
            | (UInt32(buffer[3]) << 24))
        guard len >= 0 && len <= 16 * 1024 * 1024 else {
            buffer.removeAll()
            throw CocoaError(.fileReadCorruptFile)
        }
        guard buffer.count >= 4 + len else { return nil }
        let data = Data(buffer[4..<(4 + len)])
        buffer.removeFirst(4 + len)
        return try JSONDecoder().decode(IPCMessage.self, from: data)
    }
}
