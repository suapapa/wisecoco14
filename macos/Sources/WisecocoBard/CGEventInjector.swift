import ApplicationServices
import CoreGraphics
import Foundation
import IOKit.pwr_mgt
import TouchCore

/// Converts high-level GestureActions into macOS CGEvents mapped to the Wisecoco display.
/// Supports pointer return after touch, cross-display 150ms drag guard, and display wake assertion.
final class CGEventInjector {
    private let source: CGEventSource?
    private var savedPointer: CGPoint?
    private var savedFromOtherDisplay = false
    private var dragActive = false
    private var wakeAssertionID: IOPMAssertionID = 0

    var returnPointerAfterTouch: Bool
    var enableGestures: Bool

    init(returnPointerAfterTouch: Bool = true, enableGestures: Bool = true) {
        self.source = CGEventSource(stateID: .hidSystemState)
        self.returnPointerAfterTouch = returnPointerAfterTouch
        self.enableGestures = enableGestures
    }

    func execute(_ actions: [GestureAction], on display: MatchedDisplay) {
        for action in actions {
            switch action {
            case .wakeDisplay:
                declareUserActivity()

            case .tap(let norm):
                let pt = screenPoint(for: norm, in: display.bounds)
                let prev = currentCursorPosition()
                let jumping = !display.bounds.contains(prev)
                if returnPointerAfterTouch && jumping { savedPointer = prev }
                warpAndClick(at: pt, button: .left, clickCount: 1)
                restorePointerIfNeeded()

            case .doubleTap(let norm):
                let pt = screenPoint(for: norm, in: display.bounds)
                let prev = currentCursorPosition()
                let jumping = !display.bounds.contains(prev)
                if returnPointerAfterTouch && jumping { savedPointer = prev }
                warpAndClick(at: pt, button: .left, clickCount: 1)
                warpAndClick(at: pt, button: .left, clickCount: 2)
                restorePointerIfNeeded()

            case .rightClick(let norm):
                let pt = screenPoint(for: norm, in: display.bounds)
                let prev = currentCursorPosition()
                let jumping = !display.bounds.contains(prev)
                if returnPointerAfterTouch && jumping { savedPointer = prev }
                warpAndClick(at: pt, button: .right, clickCount: 1)
                restorePointerIfNeeded()

            case .pointerDown(let norm):
                let pt = screenPoint(for: norm, in: display.bounds)
                let prev = currentCursorPosition()
                savedFromOtherDisplay = !display.bounds.contains(prev)
                if returnPointerAfterTouch && savedFromOtherDisplay {
                    savedPointer = prev
                }
                CGWarpMouseCursorPosition(pt)
                if savedFromOtherDisplay {
                    // 150ms guard so WindowServer registers the target window on the other display
                    Thread.sleep(forTimeInterval: 0.15)
                }
                postMouse(type: .leftMouseDown, at: pt, button: .left, clickCount: 1)
                dragActive = true

            case .pointerMove(let norm):
                guard dragActive else { continue }
                let pt = screenPoint(for: norm, in: display.bounds)
                postMouse(type: .leftMouseDragged, at: pt, button: .left, clickCount: 1)

            case .pointerUp(let norm):
                let pt = screenPoint(for: norm, in: display.bounds)
                if dragActive {
                    postMouse(type: .leftMouseUp, at: pt, button: .left, clickCount: 1)
                    dragActive = false
                }
                restorePointerIfNeeded()

            case .scroll(let dx, let dy, let phase):
                guard enableGestures else { continue }
                if let ev = CGEvent(
                    scrollWheelEvent2Source: source,
                    units: .pixel,
                    wheelCount: 2,
                    wheel1: Int32(dy),
                    wheel2: Int32(dx),
                    wheel3: 0
                ) {
                    ev.setIntegerValueField(.scrollWheelEventIsContinuous, value: 1)
                    ev.setIntegerValueField(.scrollWheelEventScrollPhase, value: Int64(phase.rawValue))
                    ev.post(tap: .cghidEventTap)
                }

            case .pinch(let scaleDelta, _):
                guard enableGestures else { continue }
                // Emulate zoom using Cmd + '=' / Cmd + '-' above a step threshold
                if scaleDelta > 0.04 {
                    postKeyCombo(keyCode: 24, flags: .maskCommand) // Cmd+'='
                } else if scaleDelta < -0.04 {
                    postKeyCombo(keyCode: 27, flags: .maskCommand) // Cmd+'-'
                }

            case .swipe(let fingers, let dir):
                guard enableGestures, fingers >= 3 else { continue }
                switch dir {
                case .left:  postKeyCombo(keyCode: 124, flags: .maskControl) // Ctrl+Right (next Space)
                case .right: postKeyCombo(keyCode: 123, flags: .maskControl) // Ctrl+Left (prev Space)
                case .up:    postKeyCombo(keyCode: 126, flags: .maskControl) // Ctrl+Up (Mission Control)
                case .down:  postKeyCombo(keyCode: 125, flags: .maskControl) // Ctrl+Down (App Expose)
                }
            }
        }
    }

    private func screenPoint(for norm: Point2D, in bounds: CGRect) -> CGPoint {
        let clamped = norm.clampedToUnit()
        return CGPoint(
            x: bounds.origin.x + clamped.x * bounds.size.width,
            y: bounds.origin.y + clamped.y * bounds.size.height
        )
    }

    private func currentCursorPosition() -> CGPoint {
        CGEvent(source: nil)?.location ?? .zero
    }

    private func warpAndClick(at pt: CGPoint, button: CGMouseButton, clickCount: Int64) {
        CGWarpMouseCursorPosition(pt)
        let downType: CGEventType = button == .right ? .rightMouseDown : .leftMouseDown
        let upType: CGEventType = button == .right ? .rightMouseUp : .leftMouseUp
        postMouse(type: downType, at: pt, button: button, clickCount: clickCount)
        postMouse(type: upType, at: pt, button: button, clickCount: clickCount)
    }

    private func postMouse(type: CGEventType, at pt: CGPoint, button: CGMouseButton, clickCount: Int64) {
        guard let ev = CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: pt, mouseButton: button) else {
            return
        }
        ev.setIntegerValueField(.mouseEventClickState, value: clickCount)
        ev.post(tap: .cghidEventTap)
    }

    private func restorePointerIfNeeded() {
        guard returnPointerAfterTouch, let saved = savedPointer else { return }
        savedPointer = nil
        savedFromOtherDisplay = false
        CGWarpMouseCursorPosition(saved)
    }

    private func postKeyCombo(keyCode: CGKeyCode, flags: CGEventFlags) {
        guard let down = CGEvent(keyboardEventSource: source, virtualKey: keyCode, keyDown: true),
              let up = CGEvent(keyboardEventSource: source, virtualKey: keyCode, keyDown: false) else {
            return
        }
        down.flags = flags
        up.flags = flags
        down.post(tap: .cghidEventTap)
        up.post(tap: .cghidEventTap)
    }

    private func declareUserActivity() {
        IOPMAssertionDeclareUserActivity(
            "Wisecoco 14\" touch wake" as CFString,
            kIOPMUserActiveLocal,
            &wakeAssertionID
        )
    }
}
