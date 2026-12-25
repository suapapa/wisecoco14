import Foundation

/// Detects hardware touch-report storms (erratic jumps / burst noise) and quarantines
/// the controller until 1 second of raw silence + 3 clean taps occur.
public struct StormFilter: Sendable {
    public enum Mode: Sendable, Equatable {
        case normal
        case quarantined
    }

    public struct Config: Sendable {
        /// Normalized distance per millisecond considered physically impossible for one finger.
        public var maxSpeedNormPerMs: Double
        /// Number of consecutive anomalous packets before quarantining.
        public var anomalyThreshold: Int
        /// Raw silence window (ns) required before accepting recovery taps.
        public var silenceRecoveryNs: UInt64
        /// Number of clean completed taps required to leave quarantine.
        public var recoveryTapCount: Int

        public init(
            maxSpeedNormPerMs: Double = 0.025,
            anomalyThreshold: Int = 4,
            silenceRecoveryNs: UInt64 = 1_000_000_000,
            recoveryTapCount: Int = 3
        ) {
            self.maxSpeedNormPerMs = maxSpeedNormPerMs
            self.anomalyThreshold = anomalyThreshold
            self.silenceRecoveryNs = silenceRecoveryNs
            self.recoveryTapCount = recoveryTapCount
        }
    }

    public private(set) var mode: Mode = .normal
    public private(set) var droppedCount: Int = 0

    private let config: Config
    private var lastFrameNs: UInt64?
    private var lastPositions: [UInt8: (point: Point2D, tsNs: UInt64)] = [:]
    private var consecutiveAnomalies: Int = 0
    private var observedSilenceSinceQuarantine: Bool = false
    private var cleanTapsInRecovery: Int = 0
    private var recoveryTapActiveID: UInt8?

    public init(config: Config = Config()) {
        self.config = config
    }

    public mutating func reset() {
        mode = .normal
        droppedCount = 0
        lastFrameNs = nil
        lastPositions.removeAll()
        consecutiveAnomalies = 0
        observedSilenceSinceQuarantine = false
        cleanTapsInRecovery = 0
        recoveryTapActiveID = nil
    }

    /// Returns a filtered TouchFrame, or nil if dropped due to storm quarantine.
    public mutating func filter(_ frame: TouchFrame) -> TouchFrame? {
        let now = frame.timestampNs
        let gapNs = lastFrameNs.map { now >= $0 ? now - $0 : 0 } ?? 0
        lastFrameNs = now

        if mode == .quarantined {
            if gapNs >= config.silenceRecoveryNs {
                observedSilenceSinceQuarantine = true
                cleanTapsInRecovery = 0
                recoveryTapActiveID = nil
            }
            if observedSilenceSinceQuarantine && isCleanSingleFingerFrame(frame) {
                if let c = frame.contacts.first {
                    switch c.phase {
                    case .began:
                        recoveryTapActiveID = c.id
                    case .ended where recoveryTapActiveID == c.id:
                        recoveryTapActiveID = nil
                        cleanTapsInRecovery += 1
                        if cleanTapsInRecovery >= config.recoveryTapCount {
                            mode = .normal
                            consecutiveAnomalies = 0
                            observedSilenceSinceQuarantine = false
                            cleanTapsInRecovery = 0
                        }
                    default:
                        break
                    }
                }
            }
            droppedCount += 1
            return nil
        }

        // Normal mode: check per-contact velocity anomalies & low confidence
        var hasAnomaly = false
        var accepted: [TouchContact] = []
        for c in frame.contacts {
            if c.phase == .ended || c.phase == .cancelled {
                lastPositions.removeValue(forKey: c.id)
                accepted.append(c)
                continue
            }
            if !c.confidence {
                hasAnomaly = true
                continue
            }
            if let prev = lastPositions[c.id], now > prev.tsNs {
                let dtMs = Double(now - prev.tsNs) / 1_000_000.0
                if dtMs > 0.1 {
                    let speed = c.point.distance(to: prev.point) / dtMs
                    if speed > config.maxSpeedNormPerMs {
                        hasAnomaly = true
                        continue
                    }
                }
            }
            lastPositions[c.id] = (c.point, now)
            accepted.append(c)
        }

        if hasAnomaly {
            consecutiveAnomalies += 1
            droppedCount += 1
            if consecutiveAnomalies >= config.anomalyThreshold {
                mode = .quarantined
                observedSilenceSinceQuarantine = false
                cleanTapsInRecovery = 0
                recoveryTapActiveID = nil
                lastPositions.removeAll()
                return nil
            }
            return accepted.isEmpty ? nil : TouchFrame(
                timestampNs: frame.timestampNs,
                sourceId: frame.sourceId,
                contacts: accepted
            )
        }

        consecutiveAnomalies = 0
        return frame
    }

    private func isCleanSingleFingerFrame(_ frame: TouchFrame) -> Bool {
        frame.contacts.count == 1 && frame.contacts[0].confidence
    }
}
