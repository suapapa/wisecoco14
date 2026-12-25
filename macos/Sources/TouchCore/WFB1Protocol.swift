import Foundation

/// Wire protocol framing for Tier 3A remote framebuffer bridge (Mac <-> RPi 4/5 over USB-NCM).
public enum WFB1 {
    public static let magic: [UInt8] = [0x57, 0x46, 0x42, 0x31] // "WFB1"
    public static let headerSize = 16

    public enum MsgType: UInt8, Sendable, Equatable {
        case hello = 0x01
        case frameTile = 0x02
        case frameSync = 0x03
        case touchFrame = 0x10
        case displayCtrl = 0x20
        case ping = 0x30
        case pong = 0x31
    }

    public enum Codec: UInt8, Sendable, Equatable {
        case raw = 0x00
        case lz4 = 0x01
        case zstd = 0x02
        case qoi = 0x03
        case jpeg420 = 0x04
    }

    public struct Packet: Sendable, Equatable {
        public let type: MsgType
        public let codec: Codec
        public let flags: UInt16
        public let sequence: UInt32
        public let payload: [UInt8]

        public init(
            type: MsgType,
            codec: Codec = .raw,
            flags: UInt16 = 0,
            sequence: UInt32,
            payload: [UInt8] = []
        ) {
            self.type = type
            self.codec = codec
            self.flags = flags
            self.sequence = sequence
            self.payload = payload
        }
    }

    public enum DecodeError: Error, Equatable {
        case incomplete
        case invalidMagic
        case unknownMsgType(UInt8)
        case unknownCodec(UInt8)
    }

    public static func encode(_ packet: Packet) -> [UInt8] {
        var out: [UInt8] = []
        out.reserveCapacity(headerSize + packet.payload.count)
        out.append(contentsOf: magic)
        out.append(packet.type.rawValue)
        out.append(packet.codec.rawValue)
        appendUInt16LE(&out, packet.flags)
        appendUInt32LE(&out, packet.sequence)
        appendUInt32LE(&out, UInt32(packet.payload.count))
        out.append(contentsOf: packet.payload)
        return out
    }

    public static func decode(_ bytes: [UInt8]) throws -> (packet: Packet, bytesConsumed: Int) {
        guard bytes.count >= headerSize else { throw DecodeError.incomplete }
        guard Array(bytes[0..<4]) == magic else { throw DecodeError.invalidMagic }
        guard let msgType = MsgType(rawValue: bytes[4]) else {
            throw DecodeError.unknownMsgType(bytes[4])
        }
        guard let codec = Codec(rawValue: bytes[5]) else {
            throw DecodeError.unknownCodec(bytes[5])
        }
        let flags = readUInt16LE(bytes, offset: 6)
        let sequence = readUInt32LE(bytes, offset: 8)
        let payloadLen = Int(readUInt32LE(bytes, offset: 12))
        let totalLen = headerSize + payloadLen
        guard bytes.count >= totalLen else { throw DecodeError.incomplete }
        let payload = Array(bytes[headerSize..<totalLen])
        return (Packet(type: msgType, codec: codec, flags: flags, sequence: sequence, payload: payload), totalLen)
    }

    /// Encodes a TOUCH_FRAME payload: [ts_us: u64, count: u8] + count * [id: u8, phase: u8, x_u16, y_u16].
    public static func encodeTouchPayload(_ frame: TouchFrame) -> [UInt8] {
        let count = min(frame.contacts.count, 255)
        var payload: [UInt8] = []
        payload.reserveCapacity(9 + count * 6)
        appendUInt64LE(&payload, frame.timestampNs / 1_000)
        payload.append(UInt8(count))
        for c in frame.contacts.prefix(count) {
            payload.append(c.id)
            payload.append(c.phase.rawValue)
            let x = UInt16(min(max(c.normX, 0.0), 1.0) * 65535.0)
            let y = UInt16(min(max(c.normY, 0.0), 1.0) * 65535.0)
            appendUInt16LE(&payload, x)
            appendUInt16LE(&payload, y)
        }
        return payload
    }

    public static func decodeTouchPayload(_ payload: [UInt8], sourceId: String = "remote-evdev") -> TouchFrame? {
        guard payload.count >= 9 else { return nil }
        let tsUs = readUInt64LE(payload, offset: 0)
        let count = Int(payload[8])
        guard payload.count >= 9 + count * 6 else { return nil }
        var contacts: [TouchContact] = []
        contacts.reserveCapacity(count)
        for i in 0..<count {
            let base = 9 + i * 6
            let id = payload[base]
            let phase = TouchPhase(rawValue: payload[base + 1]) ?? .cancelled
            let nx = Double(readUInt16LE(payload, offset: base + 2)) / 65535.0
            let ny = Double(readUInt16LE(payload, offset: base + 4)) / 65535.0
            contacts.append(TouchContact(id: id, phase: phase, normX: nx, normY: ny))
        }
        return TouchFrame(timestampNs: tsUs * 1_000, sourceId: sourceId, contacts: contacts)
    }

    private static func appendUInt16LE(_ buf: inout [UInt8], _ v: UInt16) {
        buf.append(UInt8(v & 0xFF))
        buf.append(UInt8((v >> 8) & 0xFF))
    }

    private static func appendUInt32LE(_ buf: inout [UInt8], _ v: UInt32) {
        for shift in stride(from: 0, through: 24, by: 8) {
            buf.append(UInt8((v >> shift) & 0xFF))
        }
    }

    private static func appendUInt64LE(_ buf: inout [UInt8], _ v: UInt64) {
        for shift in stride(from: 0, through: 56, by: 8) {
            buf.append(UInt8((v >> shift) & 0xFF))
        }
    }

    private static func readUInt16LE(_ b: [UInt8], offset: Int) -> UInt16 {
        UInt16(b[offset]) | (UInt16(b[offset + 1]) << 8)
    }

    private static func readUInt32LE(_ b: [UInt8], offset: Int) -> UInt32 {
        UInt32(b[offset])
            | (UInt32(b[offset + 1]) << 8)
            | (UInt32(b[offset + 2]) << 16)
            | (UInt32(b[offset + 3]) << 24)
    }

    private static func readUInt64LE(_ b: [UInt8], offset: Int) -> UInt64 {
        var v: UInt64 = 0
        for i in 0..<8 {
            v |= UInt64(b[offset + i]) << (i * 8)
        }
        return v
    }
}

/// Merges overlapping or adjacent dirty rectangles and slices them into bounded tiles.
public enum DirtyRectMerger {
    public static func merge(_ rects: [DirtyRect], boundsWidth: Int, boundsHeight: Int) -> [DirtyRect] {
        var working = rects.compactMap { $0.clamped(toWidth: boundsWidth, height: boundsHeight) }
        var changed = true
        while changed {
            changed = false
            var next: [DirtyRect] = []
            for r in working {
                if let idx = next.firstIndex(where: { $0.intersectsOrTouches(r) }) {
                    next[idx] = next[idx].union(with: r)
                    changed = true
                } else {
                    next.append(r)
                }
            }
            working = next
        }
        return working
    }

    public static func slice(_ rects: [DirtyRect], tileSize: Int = 64) -> [DirtyRect] {
        precondition(tileSize > 0)
        var tiles: [DirtyRect] = []
        for r in rects {
            var y = r.y
            while y < r.maxY {
                let th = min(tileSize, r.maxY - y)
                var x = r.x
                while x < r.maxX {
                    let tw = min(tileSize, r.maxX - x)
                    tiles.append(DirtyRect(x: x, y: y, width: tw, height: th))
                    x += tw
                }
                y += th
            }
        }
        return tiles
    }
}
