import Foundation

public struct CalibrationSample: Sendable, Codable, Equatable {
    public let target: Point2D
    public let measured: Point2D

    public init(target: Point2D, measured: Point2D) {
        self.target = target
        self.measured = measured
    }
}

/// 18-point edge-aware affine + edge-zone calibration model stored in panel-native coordinates.
/// Applying rotation after calibration avoids re-calibration when rotating the bar display.
public struct CalibrationModel: Sendable, Codable, Equatable {
    public var scaleX: Double
    public var offsetX: Double
    public var scaleY: Double
    public var offsetY: Double
    /// Residual bias corrections for edge bands (left, right, top, bottom) in normalized units.
    public var edgeBiasLeft: Double
    public var edgeBiasRight: Double
    public var edgeBiasTop: Double
    public var edgeBiasBottom: Double
    public var rotation: DisplayRotation

    public static let identity = CalibrationModel(
        scaleX: 1.0, offsetX: 0.0,
        scaleY: 1.0, offsetY: 0.0,
        edgeBiasLeft: 0.0, edgeBiasRight: 0.0,
        edgeBiasTop: 0.0, edgeBiasBottom: 0.0,
        rotation: .deg0
    )

    public init(
        scaleX: Double,
        offsetX: Double,
        scaleY: Double,
        offsetY: Double,
        edgeBiasLeft: Double = 0.0,
        edgeBiasRight: Double = 0.0,
        edgeBiasTop: Double = 0.0,
        edgeBiasBottom: Double = 0.0,
        rotation: DisplayRotation = .deg0
    ) {
        self.scaleX = scaleX
        self.offsetX = offsetX
        self.scaleY = scaleY
        self.offsetY = offsetY
        self.edgeBiasLeft = edgeBiasLeft
        self.edgeBiasRight = edgeBiasRight
        self.edgeBiasTop = edgeBiasTop
        self.edgeBiasBottom = edgeBiasBottom
        self.rotation = rotation
    }

    /// Generates 18 calibration targets: 9 interior (3x3) + 9 edge/corner points.
    public static func defaultEighteenTargets() -> [Point2D] {
        var targets: [Point2D] = []
        // 9 interior points (3x3 grid)
        let innerX = [0.2, 0.5, 0.8]
        let innerY = [0.25, 0.5, 0.75]
        for y in innerY {
            for x in innerX {
                targets.append(Point2D(x: x, y: y))
            }
        }
        // 9 edge / corner points (within 5% of edges, plus bottom-center and top-center)
        let edgePoints: [Point2D] = [
            Point2D(x: 0.04, y: 0.08),
            Point2D(x: 0.50, y: 0.08),
            Point2D(x: 0.96, y: 0.08),
            Point2D(x: 0.04, y: 0.50),
            Point2D(x: 0.96, y: 0.50),
            Point2D(x: 0.04, y: 0.92),
            Point2D(x: 0.50, y: 0.92),
            Point2D(x: 0.96, y: 0.92),
            Point2D(x: 0.25, y: 0.08),
        ]
        targets.append(contentsOf: edgePoints)
        return targets
    }

    /// Fits target = scale * measured + offset via ordinary least squares,
    /// then estimates nonlinear residuals for the outer 10% edge bands.
    public static func fit(samples: [CalibrationSample], rotation: DisplayRotation = .deg0) -> CalibrationModel {
        guard samples.count >= 2 else { return .identity }

        let (sx, ox) = linearFit(samples.map { ($0.measured.x, $0.target.x) })
        let (sy, oy) = linearFit(samples.map { ($0.measured.y, $0.target.y) })

        let edgeThreshold = 0.12
        var leftRes: [Double] = []
        var rightRes: [Double] = []
        var topRes: [Double] = []
        var bottomRes: [Double] = []

        for s in samples {
            let px = sx * s.measured.x + ox
            let py = sy * s.measured.y + oy
            if s.target.x <= edgeThreshold { leftRes.append(s.target.x - px) }
            if s.target.x >= 1.0 - edgeThreshold { rightRes.append(s.target.x - px) }
            if s.target.y <= edgeThreshold { topRes.append(s.target.y - py) }
            if s.target.y >= 1.0 - edgeThreshold { bottomRes.append(s.target.y - py) }
        }

        func mean(_ xs: [Double]) -> Double {
            guard !xs.isEmpty else { return 0.0 }
            return xs.reduce(0.0, +) / Double(xs.count)
        }

        return CalibrationModel(
            scaleX: sx,
            offsetX: ox,
            scaleY: sy,
            offsetY: oy,
            edgeBiasLeft: mean(leftRes),
            edgeBiasRight: mean(rightRes),
            edgeBiasTop: mean(topRes),
            edgeBiasBottom: mean(bottomRes),
            rotation: rotation
        )
    }

    /// Applies linear + edge-band correction in panel-native coordinates, then rotates.
    public func transform(_ raw: Point2D) -> Point2D {
        var x = scaleX * raw.x + offsetX
        var y = scaleY * raw.y + offsetY

        let band = 0.10
        if x < band {
            let w = max(0.0, (band - x) / band)
            x += edgeBiasLeft * w
        } else if x > 1.0 - band {
            let w = max(0.0, (x - (1.0 - band)) / band)
            x += edgeBiasRight * w
        }

        if y < band {
            let w = max(0.0, (band - y) / band)
            y += edgeBiasTop * w
        } else if y > 1.0 - band {
            let w = max(0.0, (y - (1.0 - band)) / band)
            y += edgeBiasBottom * w
        }

        return rotation.apply(to: Point2D(x: x, y: y).clampedToUnit())
    }

    public func rmsError(on samples: [CalibrationSample]) -> Double {
        guard !samples.isEmpty else { return 0.0 }
        let base = CalibrationModel(
            scaleX: scaleX, offsetX: offsetX,
            scaleY: scaleY, offsetY: offsetY,
            edgeBiasLeft: edgeBiasLeft, edgeBiasRight: edgeBiasRight,
            edgeBiasTop: edgeBiasTop, edgeBiasBottom: edgeBiasBottom,
            rotation: .deg0
        )
        let sumSq = samples.reduce(0.0) { acc, s in
            let p = base.transform(s.measured)
            let d = p.distance(to: s.target)
            return acc + d * d
        }
        return sqrt(sumSq / Double(samples.count))
    }

    private static func linearFit(_ pairs: [(x: Double, y: Double)]) -> (scale: Double, offset: Double) {
        let n = Double(pairs.count)
        let meanX = pairs.reduce(0.0) { $0 + $1.x } / n
        let meanY = pairs.reduce(0.0) { $0 + $1.y } / n
        var num = 0.0
        var den = 0.0
        for p in pairs {
            let dx = p.x - meanX
            num += dx * (p.y - meanY)
            den += dx * dx
        }
        guard abs(den) > 1e-9 else { return (1.0, 0.0) }
        let scale = num / den
        let offset = meanY - scale * meanX
        return (scale, offset)
    }
}
