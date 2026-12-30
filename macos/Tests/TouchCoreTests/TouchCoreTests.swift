import Foundation
import Testing
@testable import TouchCore

// Real 858-byte HID Report Descriptor captured from Istaric 3632:0503 (Wisecoco 14").
private let istaricDescriptorHex =
    "050d0904a1018522050d0922a10209421500250175019501810209328102094781027505810109517508257f810205010930550e6511150026ff7f350046680675109501810205010931550e6511150026ff7f350046e001751095018102050d0948550e6511150026ff7f3500466806751095018102050d0949550e6511150026ff7f350046e001751095018102c0050d0922a10209421500250175019501810209328102094781027505810109517508257f810205010930550e6511150026ff7f350046680675109501810205010931550e6511150026ff7f350046e001751095018102050d0948550e6511150026ff7f3500466806751095018102050d0949550e6511150026ff7f350046e001751095018102c0050d0922a10209421500250175019501810209328102094781027505810109517508257f810205010930550e6511150026ff7f350046680675109501810205010931550e6511150026ff7f350046e001751095018102050d0948550e6511150026ff7f3500466806751095018102050d0949550e6511150026ff7f350046e001751095018102c0050d0922a10209421500250175019501810209328102094781027505810109517508257f810205010930550e6511150026ff7f350046680675109501810205010931550e6511150026ff7f350046e001751095018102050d0948550e6511150026ff7f3500466806751095018102050d0949550e6511150026ff7f350046e001751095018102c0050d0922a10209421500250175019501810209328102094781027505810109517508257f810205010930550e6511150026ff7f350046680675109501810205010931550e6511150026ff7f350046e001751095018102050d0948550e6511150026ff7f3500466806751095018102050d0949550e6511150026ff7f350046e001751095018102c0050d09541500252875089501810295048101050d850209550953150026800075089502b102c0050d090ea10185050923a102095209531500250a75089502b102c0c005010902a10185230901a10005091901290815002501950875018102050109381581257f750895018106150026ff7f0930350046904209313500468025751095028102c0c00600ff0901a101850e0901190029ff1580257f953e750891020901190029ff1580257f953e8102c0"

private func hexBytes(_ hex: String) -> [UInt8] {
    var out: [UInt8] = []
    let chars = Array(hex)
    var i = 0
    while i + 1 < chars.count {
        let pair = String([chars[i], chars[i + 1]])
        if let b = UInt8(pair, radix: 16) { out.append(b) }
        i += 2
    }
    return out
}

private func makeIstaricReport(
    contacts: [(tip: Bool, conf: Bool, id: UInt8, x: UInt16, y: UInt16)],
    declaredCount: UInt8
) -> [UInt8] {
    var buf = [UInt8](repeating: 0, count: 56)
    buf[0] = 0x22
    for (idx, c) in contacts.prefix(5).enumerated() {
        let base = 1 + idx * 10
        buf[base] = (c.tip ? 0x01 : 0x00) | (c.tip ? 0x02 : 0x00) | (c.conf ? 0x04 : 0x00)
        buf[base + 1] = c.id
        buf[base + 2] = UInt8(c.x & 0xFF)
        buf[base + 3] = UInt8(c.x >> 8)
        buf[base + 4] = UInt8(c.y & 0xFF)
        buf[base + 5] = UInt8(c.y >> 8)
    }
    buf[51] = declaredCount
    return buf
}

@Test func parsesRealIstaricDescriptor() {
    let info = HIDDescriptorParser.parse(hexBytes(istaricDescriptorHex))
    #expect(info.hasTouchScreenCollection == true)
    #expect(info.hasMouseCollection == true)
    #expect(info.fingerSlotsPerReport == 5)
    #expect(info.digitizerReportID == 0x22)
    #expect(info.mouseReportID == 0x23)
    #expect(info.contactCountMaxFeatureID == 0x02)
    #expect(info.inputModeFeatureID == 0x05)
    #expect(info.logicalMaxX == 32767)
    #expect(info.logicalMaxY == 32767)
    #expect(KnownTouchDevice.match(vendorID: 0x3632, productID: 0x0503) == .istaric3632)
}

@Test func istaricHybridMultiPacketTenPointSplit() {
    var parser = IstaricReportParser()
    let p1 = makeIstaricReport(
        contacts: (0..<5).map { (true, true, UInt8($0), UInt16($0 * 4000), 16384) },
        declaredCount: 7
    )
    let r1 = parser.parse(report: p1, timestampNs: 1_000_000)
    #expect(r1 == .awaitingContinuation(expectedTotal: 7, receivedSoFar: 5))

    let p2 = makeIstaricReport(
        contacts: [
            (true, true, 5, 24000, 16384),
            (true, true, 6, 30000, 16384),
        ],
        declaredCount: 0
    )
    let r2 = parser.parse(report: p2, timestampNs: 2_000_000)
    guard case .touchFrame(let frame) = r2 else {
        Issue.record("Expected touchFrame after continuation packet")
        return
    }
    #expect(frame.contacts.count == 7)
    #expect(frame.contacts.allSatisfy { $0.phase == .began })
    #expect(abs(frame.contacts[0].normY - 0.5) < 0.001)

    // Next frame omits all fingers -> parser emits synthesized .ended for all 7
    let lift = makeIstaricReport(contacts: [], declaredCount: 0)
    guard case .touchFrame(let liftFrame) = parser.parse(report: lift, timestampNs: 10_000_000) else {
        Issue.record("Expected synthesized lift frame")
        return
    }
    #expect(liftFrame.contacts.count == 7)
    #expect(liftFrame.contacts.allSatisfy { $0.phase == .ended })
}

@Test func istaricMouseFallbackParsed() {
    var parser = IstaricReportParser()
    let report: [UInt8] = [0x23, 0x01, 0xFF, 0xFF, 0x3F, 0x00, 0x40] // btn=1, wheel=-1, x=16383, y=16384
    guard case .mouseFallback(let m) = parser.parse(report: report, timestampNs: 0) else {
        Issue.record("Expected mouse fallback")
        return
    }
    #expect(m.buttons == 1)
    #expect(m.wheel == -1)
    #expect(abs(m.normX - 0.5) < 0.001)
    #expect(abs(m.normY - 0.5) < 0.001)
}

@Test func calibrationImprovesErrorAndPreservesRotation() {
    let targets = CalibrationModel.defaultEighteenTargets()
    #expect(targets.count == 18)

    let samples = targets.map { t -> CalibrationSample in
        // Simulate shifted/scaled sensor + slight edge compression
        let mx = (t.x - 0.03) / 0.94
        let my = (t.y + 0.02) / 0.95
        return CalibrationSample(target: t, measured: Point2D(x: mx, y: my))
    }

    let rawErr = CalibrationModel.identity.rmsError(on: samples)
    var fitted = CalibrationModel.fit(samples: samples, rotation: .deg0)
    let fitErr = fitted.rmsError(on: samples)
    #expect(fitErr < rawErr * 0.1)

    fitted.rotation = .deg180
    let p = fitted.transform(Point2D(x: (0.2 - 0.03) / 0.94, y: (0.25 + 0.02) / 0.95))
    #expect(abs(p.x - 0.8) < 0.01)
    #expect(abs(p.y - 0.75) < 0.01)
}

@Test func stormFilterQuarantinesAndRecovers() {
    var filter = StormFilter(config: .init(maxSpeedNormPerMs: 0.02, anomalyThreshold: 3, silenceRecoveryNs: 1_000_000_000, recoveryTapCount: 3))

    // Initial valid contact
    let f0 = TouchFrame(timestampNs: 0, sourceId: "s", contacts: [TouchContact(id: 0, phase: .began, normX: 0.1, normY: 0.5)])
    #expect(filter.filter(f0) != nil)

    // 3 wild jumps in 3ms -> quarantine
    for i in 1...3 {
        let x = (i % 2 == 0) ? 0.05 : 0.95
        let f = TouchFrame(timestampNs: UInt64(i) * 1_000_000, sourceId: "s", contacts: [TouchContact(id: 0, phase: .moved, normX: x, normY: 0.5)])
        _ = filter.filter(f)
    }
    #expect(filter.mode == .quarantined)

    // After >1s silence + 3 clean taps, recover
    var ts: UInt64 = 2_000_000_000
    for _ in 0..<3 {
        let down = TouchFrame(timestampNs: ts, sourceId: "s", contacts: [TouchContact(id: 1, phase: .began, normX: 0.5, normY: 0.5)])
        let up = TouchFrame(timestampNs: ts + 50_000_000, sourceId: "s", contacts: [TouchContact(id: 1, phase: .ended, normX: 0.5, normY: 0.5)])
        _ = filter.filter(down)
        _ = filter.filter(up)
        ts += 200_000_000
    }
    #expect(filter.mode == .normal)
}

@Test func wfb1RoundTripAndDirtyRectMerge() throws {
    let frame = TouchFrame(
        timestampNs: 123_456_000,
        sourceId: "remote",
        contacts: [
            TouchContact(id: 0, phase: .began, normX: 0.25, normY: 0.75),
            TouchContact(id: 1, phase: .moved, normX: 0.80, normY: 0.10),
        ]
    )
    let payload = WFB1.encodeTouchPayload(frame)
    let packet = WFB1.Packet(type: .touchFrame, codec: .raw, flags: 0, sequence: 42, payload: payload)
    let wire = WFB1.encode(packet)
    let (decoded, consumed) = try WFB1.decode(wire)
    #expect(consumed == wire.count)
    #expect(decoded == packet)

    let decodedFrame = WFB1.decodeTouchPayload(decoded.payload)
    #expect(decodedFrame?.contacts.count == 2)
    #expect(abs((decodedFrame?.contacts[0].normX ?? 0) - 0.25) < 0.001)

    let merged = DirtyRectMerger.merge([
        DirtyRect(x: 0, y: 0, width: 100, height: 100),
        DirtyRect(x: 80, y: 50, width: 50, height: 50),
        DirtyRect(x: 300, y: 0, width: 50, height: 50),
    ], boundsWidth: 3840, boundsHeight: 1100)
    #expect(merged.count == 2)
    let tiles = DirtyRectMerger.slice(merged, tileSize: 64)
    // (0,0,130,100) -> 3x2 = 6 tiles, (300,0,50,50) -> 1 tile
    #expect(tiles.count == 7)
}

@Test func gestureEngineTapDoubleTapAndWakeGuard() {
    var engine = GestureEngine()

    // Wake guard swallows first touch while display is asleep
    let wakeDown = TouchFrame(timestampNs: 0, sourceId: "t", contacts: [TouchContact(id: 0, phase: .began, normX: 0.5, normY: 0.5)])
    #expect(engine.process(frame: wakeDown, displayIsAsleep: true) == [.wakeDisplay])
    let wakeUp = TouchFrame(timestampNs: 50_000_000, sourceId: "t", contacts: [TouchContact(id: 0, phase: .ended, normX: 0.5, normY: 0.5)])
    #expect(engine.process(frame: wakeUp, displayIsAsleep: false).isEmpty)

    // Single tap with slight lift-off jump -> median suppresses jump
    let t1 = TouchFrame(timestampNs: 200_000_000, sourceId: "t", contacts: [TouchContact(id: 0, phase: .began, normX: 0.40, normY: 0.50)])
    let t2 = TouchFrame(timestampNs: 220_000_000, sourceId: "t", contacts: [TouchContact(id: 0, phase: .stationary, normX: 0.40, normY: 0.50)])
    let t3 = TouchFrame(timestampNs: 240_000_000, sourceId: "t", contacts: [TouchContact(id: 0, phase: .moved, normX: 0.412, normY: 0.50)])
    let t4 = TouchFrame(timestampNs: 260_000_000, sourceId: "t", contacts: [TouchContact(id: 0, phase: .ended, normX: 0.412, normY: 0.50)])
    #expect(engine.process(frame: t1).isEmpty)
    #expect(engine.process(frame: t2).isEmpty)
    #expect(engine.process(frame: t3).isEmpty)
    let tapOut = engine.process(frame: t4)
    #expect(tapOut == [.tap(Point2D(x: 0.40, y: 0.50))])

    // Second quick tap -> doubleTap
    let d1 = TouchFrame(timestampNs: 400_000_000, sourceId: "t", contacts: [TouchContact(id: 0, phase: .began, normX: 0.402, normY: 0.501)])
    let d2 = TouchFrame(timestampNs: 450_000_000, sourceId: "t", contacts: [TouchContact(id: 0, phase: .ended, normX: 0.402, normY: 0.501)])
    #expect(engine.process(frame: d1).isEmpty)
    #expect(engine.process(frame: d2) == [.doubleTap(Point2D(x: 0.40, y: 0.50))])
}

@Test func gestureEngineLongPressScrollPinchAndSwipe() {
    var engine = GestureEngine()

    // Long press -> rightClick
    let lp1 = TouchFrame(timestampNs: 0, sourceId: "t", contacts: [TouchContact(id: 0, phase: .began, normX: 0.2, normY: 0.3)])
    let lp2 = TouchFrame(timestampNs: 700_000_000, sourceId: "t", contacts: [TouchContact(id: 0, phase: .stationary, normX: 0.2, normY: 0.3)])
    let lp3 = TouchFrame(timestampNs: 750_000_000, sourceId: "t", contacts: [TouchContact(id: 0, phase: .ended, normX: 0.2, normY: 0.3)])
    #expect(engine.process(frame: lp1).isEmpty)
    #expect(engine.process(frame: lp2) == [.rightClick(Point2D(x: 0.2, y: 0.3))])
    #expect(engine.process(frame: lp3).isEmpty)

    // 2-finger scroll
    let s1 = TouchFrame(timestampNs: 1_000_000_000, sourceId: "t", contacts: [
        TouchContact(id: 0, phase: .began, normX: 0.4, normY: 0.4),
        TouchContact(id: 1, phase: .began, normX: 0.5, normY: 0.4),
    ])
    let s2 = TouchFrame(timestampNs: 1_020_000_000, sourceId: "t", contacts: [
        TouchContact(id: 0, phase: .moved, normX: 0.4, normY: 0.45),
        TouchContact(id: 1, phase: .moved, normX: 0.5, normY: 0.45),
    ])
    let s3 = TouchFrame(timestampNs: 1_040_000_000, sourceId: "t", contacts: [
        TouchContact(id: 0, phase: .ended, normX: 0.4, normY: 0.45),
        TouchContact(id: 1, phase: .ended, normX: 0.5, normY: 0.45),
    ])
    #expect(engine.process(frame: s1).isEmpty)
    let scrollActions = engine.process(frame: s2)
    #expect(scrollActions.count == 2) // .began + .changed
    #expect(engine.process(frame: s3) == [.scroll(deltaX: 0, deltaY: 0, phase: .ended)])

    // 3-finger right swipe
    let w1 = TouchFrame(timestampNs: 2_000_000_000, sourceId: "t", contacts: [
        TouchContact(id: 0, phase: .began, normX: 0.30, normY: 0.5),
        TouchContact(id: 1, phase: .began, normX: 0.35, normY: 0.5),
        TouchContact(id: 2, phase: .began, normX: 0.40, normY: 0.5),
    ])
    let w2 = TouchFrame(timestampNs: 2_050_000_000, sourceId: "t", contacts: [
        TouchContact(id: 0, phase: .moved, normX: 0.45, normY: 0.5),
        TouchContact(id: 1, phase: .moved, normX: 0.50, normY: 0.5),
        TouchContact(id: 2, phase: .moved, normX: 0.55, normY: 0.5),
    ])
    #expect(engine.process(frame: w1).isEmpty)
    #expect(engine.process(frame: w2) == [.swipe(fingers: 3, direction: .right)])
}

@Test func ipcFramingAndProfileRoundTrip() throws {
    let status = DaemonStatus(
        state: .active,
        mode: .osMonitor,
        deviceVIDPID: "3632:0503",
        deviceProduct: "istaric",
        displayID: 3,
        displayBounds: "(1470,0 3840x1100)",
        reportCount: 201,
        frameCount: 201,
        surfaceActive: true
    )
    var buf = try IPCFraming.encode(.status(status))
    buf.append(contentsOf: try IPCFraming.encode(.setMode(.exclusiveFB)))

    let m1 = try IPCFraming.decode(from: &buf)
    let m2 = try IPCFraming.decode(from: &buf)
    #expect(m1 == .status(status))
    #expect(m2 == .setMode(.exclusiveFB))
    #expect(buf.isEmpty)

    // Legacy DaemonStatus JSON without surfaceActive defaults to false
    let legacyStatusJSON = Data(#"{"state":"active","mode":"exclusive_fb","reportCount":1,"frameCount":2,"stormMode":false,"stormDropped":0}"#.utf8)
    let legacyStatus = try JSONDecoder().decode(DaemonStatus.self, from: legacyStatusJSON)
    #expect(legacyStatus.surfaceActive == false)

    let encoded = try JSONEncoder().encode(DeviceProfile.wisecocoIstaricDefault)
    let decoded = try JSONDecoder().decode(DeviceProfile.self, from: encoded)
    #expect(decoded == .wisecocoIstaricDefault)

    // Phase 3 framebuffer IPC messages
    let spec = FramebufferSpec(width: 1920, height: 550, bytesPerRow: 1920 * 4, shmNames: ["/wisecoco_bar_fb_0", "/wisecoco_bar_fb_1"])
    var fbBuf = try IPCFraming.encode(.fbAcquire(width: 1920, height: 550, format: "BGRA8888"))
    fbBuf.append(contentsOf: try IPCFraming.encode(.fbAcquired(spec)))
    fbBuf.append(contentsOf: try IPCFraming.encode(.fbCommit(bufferIdx: 1, rects: [DirtyRect(x: 0, y: 0, width: 100, height: 50)])))
    fbBuf.append(contentsOf: try IPCFraming.encode(.fbReleased(bufferIdx: 1, frameSeq: 7, surfaceActive: false)))

    #expect(try IPCFraming.decode(from: &fbBuf) == .fbAcquire(width: 1920, height: 550, format: "BGRA8888"))
    #expect(try IPCFraming.decode(from: &fbBuf) == .fbAcquired(spec))
    #expect(try IPCFraming.decode(from: &fbBuf) == .fbCommit(bufferIdx: 1, rects: [DirtyRect(x: 0, y: 0, width: 100, height: 50)]))
    #expect(try IPCFraming.decode(from: &fbBuf) == .fbReleased(bufferIdx: 1, frameSeq: 7, surfaceActive: false))

    // Legacy fb_released JSON without surface_active defaults to true
    let legacyReleasedJSON = Data(#"{"type":"fb_released","buffer_idx":0,"frame_seq":3}"#.utf8)
    let legacyReleased = try JSONDecoder().decode(IPCMessage.self, from: legacyReleasedJSON)
    #expect(legacyReleased == .fbReleased(bufferIdx: 0, frameSeq: 3, surfaceActive: true))
}
