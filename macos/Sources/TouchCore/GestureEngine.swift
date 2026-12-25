import Foundation

public enum ScrollPhase: UInt8, Sendable, Equatable {
    case began = 1
    case changed = 2
    case ended = 4
    case momentum = 8
}

public enum SwipeDirection: String, Sendable, Equatable {
    case left
    case right
    case up
    case down
}

public enum GestureAction: Sendable, Equatable {
    case wakeDisplay
    case pointerDown(Point2D)
    case pointerMove(Point2D)
    case pointerUp(Point2D)
    case tap(Point2D)
    case doubleTap(Point2D)
    case rightClick(Point2D)
    case scroll(deltaX: Double, deltaY: Double, phase: ScrollPhase)
    case pinch(scaleDelta: Double, center: Point2D)
    case swipe(fingers: Int, direction: SwipeDirection)
}

/// Converts calibrated normalized TouchFrames into macOS pointer & multitouch gesture actions.
/// Includes lift-jump suppression (settled median), long-press right-click,
/// 2-finger scroll/pinch disambiguation, 3/4-finger swipes, and first-touch wake guard.
public struct GestureEngine: Sendable {
    public struct Config: Sendable {
        public var tapMaxMoveNorm: Double
        public var tapMaxDurationNs: UInt64
        public var doubleTapMaxGapNs: UInt64
        public var doubleTapMaxDistNorm: Double
        public var longPressDurationNs: UInt64
        public var swipeMinDistNorm: Double
        public var pinchThresholdNorm: Double
        public var scrollGain: Double

        public init(
            tapMaxMoveNorm: Double = 0.015,
            tapMaxDurationNs: UInt64 = 350_000_000,
            doubleTapMaxGapNs: UInt64 = 350_000_000,
            doubleTapMaxDistNorm: Double = 0.03,
            longPressDurationNs: UInt64 = 600_000_000,
            swipeMinDistNorm: Double = 0.09,
            pinchThresholdNorm: Double = 0.035,
            scrollGain: Double = 1400.0
        ) {
            self.tapMaxMoveNorm = tapMaxMoveNorm
            self.tapMaxDurationNs = tapMaxDurationNs
            self.doubleTapMaxGapNs = doubleTapMaxGapNs
            self.doubleTapMaxDistNorm = doubleTapMaxDistNorm
            self.longPressDurationNs = longPressDurationNs
            self.swipeMinDistNorm = swipeMinDistNorm
            self.pinchThresholdNorm = pinchThresholdNorm
            self.scrollGain = scrollGain
        }
    }

    private enum State: Sendable {
        case idle
        case wakingGuard
        case oneFingerPending(id: UInt8, start: Point2D, startNs: UInt64, recent: [Point2D], longPressFired: Bool)
        case dragging(id: UInt8, last: Point2D)
        case twoFinger(lastCenter: Point2D, lastSpan: Double, mode: TwoFingerMode, initialCenter: Point2D, initialSpan: Double)
        case multiSwipe(fingerCount: Int, startCenter: Point2D, fired: Bool)
    }

    private enum TwoFingerMode: Sendable {
        case undecided
        case scroll
        case pinch
    }

    private let config: Config
    private var state: State = .idle
    private var lastTap: (point: Point2D, tsNs: UInt64)?

    public init(config: Config = Config()) {
        self.config = config
    }

    public mutating func reset() {
        state = .idle
    }

    public mutating func process(frame: TouchFrame, displayIsAsleep: Bool = false) -> [GestureAction] {
        let now = frame.timestampNs
        let active = frame.contacts.filter { $0.phase != .ended && $0.phase != .cancelled }
        let ended = frame.contacts.filter { $0.phase == .ended || $0.phase == .cancelled }

        if displayIsAsleep && !active.isEmpty {
            if case .wakingGuard = state {
                return []
            }
            state = .wakingGuard
            return [.wakeDisplay]
        }

        if case .wakingGuard = state {
            if active.isEmpty {
                state = .idle
            }
            return []
        }

        // All fingers lifted
        if active.isEmpty {
            return handleAllLifted(ended: ended, now: now)
        }

        // 3+ fingers -> swipe gesture
        if active.count >= 3 {
            let center = centroid(active.map(\.point))
            switch state {
            case .multiSwipe(let count, let startCenter, let fired) where count == active.count:
                if !fired {
                    let dx = center.x - startCenter.x
                    let dy = center.y - startCenter.y
                    if let dir = detectSwipe(dx: dx, dy: dy) {
                        state = .multiSwipe(fingerCount: count, startCenter: startCenter, fired: true)
                        return [.swipe(fingers: count, direction: dir)]
                    }
                }
                return []
            default:
                var actions: [GestureAction] = []
                if case .dragging(_, let last) = state {
                    actions.append(.pointerUp(last))
                } else if case .twoFinger(_, _, .scroll, _, _) = state {
                    actions.append(.scroll(deltaX: 0, deltaY: 0, phase: .ended))
                }
                state = .multiSwipe(fingerCount: active.count, startCenter: center, fired: false)
                return actions
            }
        }

        // 2 fingers -> scroll vs pinch disambiguation
        if active.count == 2 {
            let p0 = active[0].point
            let p1 = active[1].point
            let center = centroid([p0, p1])
            let span = p0.distance(to: p1)

            switch state {
            case .twoFinger(let lastCenter, let lastSpan, let mode, let initCenter, let initSpan):
                var nextMode = mode
                var actions: [GestureAction] = []
                if nextMode == .undecided {
                    let centerMove = center.distance(to: initCenter)
                    let spanDelta = abs(span - initSpan)
                    if spanDelta > config.pinchThresholdNorm && spanDelta > centerMove * 1.4 {
                        nextMode = .pinch
                    } else if centerMove > 0.012 {
                        nextMode = .scroll
                        actions.append(.scroll(deltaX: 0, deltaY: 0, phase: .began))
                    }
                }
                switch nextMode {
                case .scroll:
                    let dx = (center.x - lastCenter.x) * config.scrollGain
                    let dy = (center.y - lastCenter.y) * config.scrollGain
                    if abs(dx) > 0.1 || abs(dy) > 0.1 {
                        actions.append(.scroll(deltaX: dx, deltaY: dy, phase: .changed))
                    }
                case .pinch:
                    let delta = span - lastSpan
                    if abs(delta) > 0.001 {
                        actions.append(.pinch(scaleDelta: delta, center: center))
                    }
                case .undecided:
                    break
                }
                state = .twoFinger(
                    lastCenter: center,
                    lastSpan: span,
                    mode: nextMode,
                    initialCenter: initCenter,
                    initialSpan: initSpan
                )
                return actions
            default:
                var actions: [GestureAction] = []
                if case .dragging(_, let last) = state {
                    actions.append(.pointerUp(last))
                }
                state = .twoFinger(
                    lastCenter: center,
                    lastSpan: span,
                    mode: .undecided,
                    initialCenter: center,
                    initialSpan: span
                )
                return actions
            }
        }

        // Single finger
        let c = active[0]
        switch state {
        case .idle:
            state = .oneFingerPending(
                id: c.id,
                start: c.point,
                startNs: now,
                recent: [c.point],
                longPressFired: false
            )
            return []

        case .oneFingerPending(let id, let start, let startNs, var recent, var lpFired) where id == c.id:
            recent.append(c.point)
            if recent.count > 5 { recent.removeFirst() }
            let moved = c.point.distance(to: start)
            if moved > config.tapMaxMoveNorm && !lpFired {
                state = .dragging(id: id, last: c.point)
                return [.pointerDown(start), .pointerMove(c.point)]
            }
            if !lpFired && now >= startNs && (now - startNs) >= config.longPressDurationNs {
                lpFired = true
                state = .oneFingerPending(id: id, start: start, startNs: startNs, recent: recent, longPressFired: true)
                return [.rightClick(settledMedian(recent, fallback: start))]
            }
            state = .oneFingerPending(id: id, start: start, startNs: startNs, recent: recent, longPressFired: lpFired)
            return []

        case .dragging(let id, let last) where id == c.id:
            if c.point.distance(to: last) > 0.0005 {
                state = .dragging(id: id, last: c.point)
                return [.pointerMove(c.point)]
            }
            return []

        case .twoFinger(_, _, let mode, _, _):
            state = .idle
            return mode == .scroll ? [.scroll(deltaX: 0, deltaY: 0, phase: .ended)] : []

        case .multiSwipe:
            // Wait until all fingers lift after a multi-finger gesture
            return []

        default:
            state = .oneFingerPending(
                id: c.id,
                start: c.point,
                startNs: now,
                recent: [c.point],
                longPressFired: false
            )
            return []
        }
    }

    private mutating func handleAllLifted(ended: [TouchContact], now: UInt64) -> [GestureAction] {
        let current = state
        state = .idle
        switch current {
        case .oneFingerPending(_, let start, let startNs, let recent, let lpFired):
            guard !lpFired else { return [] }
            let duration = now >= startNs ? now - startNs : 0
            let settled = settledMedian(recent, fallback: ended.first?.point ?? start)
            if duration <= config.tapMaxDurationNs {
                if let prev = lastTap,
                   now >= prev.tsNs,
                   (now - prev.tsNs) <= config.doubleTapMaxGapNs,
                   settled.distance(to: prev.point) <= config.doubleTapMaxDistNorm {
                    lastTap = nil
                    return [.doubleTap(prev.point)]
                }
                lastTap = (settled, now)
                return [.tap(settled)]
            }
            return []

        case .dragging(_, let last):
            let liftPoint = ended.first?.point ?? last
            return [.pointerUp(liftPoint)]

        case .twoFinger(_, _, let mode, _, _):
            return mode == .scroll ? [.scroll(deltaX: 0, deltaY: 0, phase: .ended)] : []

        case .idle, .wakingGuard, .multiSwipe:
            return []
        }
    }

    private func detectSwipe(dx: Double, dy: Double) -> SwipeDirection? {
        if abs(dx) >= config.swipeMinDistNorm && abs(dx) >= abs(dy) * 1.25 {
            return dx > 0 ? .right : .left
        }
        if abs(dy) >= config.swipeMinDistNorm && abs(dy) >= abs(dx) * 1.25 {
            return dy > 0 ? .down : .up
        }
        return nil
    }

    private func centroid(_ pts: [Point2D]) -> Point2D {
        guard !pts.isEmpty else { return Point2D(x: 0.5, y: 0.5) }
        let sx = pts.reduce(0.0) { $0 + $1.x }
        let sy = pts.reduce(0.0) { $0 + $1.y }
        return Point2D(x: sx / Double(pts.count), y: sy / Double(pts.count))
    }

    /// Uses median of recent pre-lift samples to suppress lift-off coordinate jump.
    private func settledMedian(_ pts: [Point2D], fallback: Point2D) -> Point2D {
        guard !pts.isEmpty else { return fallback }
        // Drop the very last sample if we have >=3 points (often contains lift-off jitter)
        let pool = pts.count >= 3 ? Array(pts.dropLast()) : pts
        let xs = pool.map(\.x).sorted()
        let ys = pool.map(\.y).sorted()
        let mid = pool.count / 2
        return Point2D(x: xs[mid], y: ys[mid])
    }
}
