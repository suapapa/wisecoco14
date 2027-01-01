import AppKit
import CoreGraphics
import CoreImage
import Foundation
import Metal
import QuartzCore
import TouchCore

/// Borderless panel that refuses AppKit's automatic frame clamping during lock/unlock or
/// display rearrangement transitions so it stays pinned pixel-accurately to Wisecoco.
private final class UnconstrainedPanel: NSPanel {
    override func constrainFrameRect(_ frameRect: NSRect, to screen: NSScreen?) -> NSRect {
        frameRect
    }
}

/// Borderless, non-activating Metal overlay panel pinned pixel-accurately to Wisecoco's display bounds.
/// Uploads only dirty rectangles from POSIX SHM `BGRA8888` buffers and presents via `CAMetalLayer`.
@MainActor
final class ExclusiveMetalSurface {
    private var panel: NSPanel?
    private var metalLayer: CAMetalLayer?
    private var device: MTLDevice?
    private var commandQueue: MTLCommandQueue?
    private var ciContext: CIContext?
    private var texture: MTLTexture?
    private var textureWidth: Int = 0
    private var textureHeight: Int = 0
    private var currentDisplayID: CGDirectDisplayID?
    private(set) var isVisible = false
    private var needsFullUpload = true

    init() {
        let dev = MTLCreateSystemDefaultDevice()
        self.device = dev
        self.commandQueue = dev?.makeCommandQueue()
        self.ciContext = dev.map { CIContext(mtlDevice: $0) }
    }

    func show(on display: MatchedDisplay) {
        ensureAppInitialized()

        guard isExternalNonMainDisplay(display.id),
              let targetScreen = screen(for: display.id) else {
            print("[wisecoco-bard] ExclusiveMetalSurface: display \(display.id) unavailable or main; hiding")
            fflush(stdout)
            hide()
            return
        }

        currentDisplayID = display.id
        if panel == nil {
            // Do NOT pass `screen: targetScreen` together with `targetScreen.frame` —
            // AppKit adds `screen.frame.origin` to `contentRect.origin`, shifting the panel off-screen!
            let p = UnconstrainedPanel(
                contentRect: targetScreen.frame,
                styleMask: [.borderless, .nonactivatingPanel],
                backing: .buffered,
                defer: false
            )
            p.setFrame(targetScreen.frame, display: true)
            p.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.mainMenuWindow)) + 1)
            p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
            p.isOpaque = true
            p.backgroundColor = NSColor(red: 0.05, green: 0.06, blue: 0.09, alpha: 1.0)
            p.hasShadow = false
            p.ignoresMouseEvents = true
            p.hidesOnDeactivate = false
            p.titleVisibility = .hidden

            let layer = CAMetalLayer()
            layer.device = device
            layer.pixelFormat = .bgra8Unorm
            layer.framebufferOnly = false
            layer.frame = CGRect(origin: .zero, size: targetScreen.frame.size)
            layer.contentsScale = targetScreen.backingScaleFactor
            layer.drawableSize = CGSize(
                width: targetScreen.frame.width * targetScreen.backingScaleFactor,
                height: targetScreen.frame.height * targetScreen.backingScaleFactor
            )

            let view = NSView(frame: CGRect(origin: .zero, size: targetScreen.frame.size))
            view.autoresizingMask = [.width, .height]
            view.wantsLayer = true
            view.layer = layer
            p.contentView = view

            self.panel = p
            self.metalLayer = layer
        } else {
            reposition(on: targetScreen, expectedDisplayID: display.id, force: true, orderFront: false)
        }

        panel?.orderFrontRegardless()
        if let actualID = screenID(of: panel?.screen), actualID != display.id {
            print("[wisecoco-bard] ExclusiveMetalSurface: WindowServer placed panel on display \(actualID) instead of \(display.id); hiding")
            fflush(stdout)
            hide()
            return
        }
        needsFullUpload = true
        isVisible = true
        let actualFrame = panel?.frame ?? .zero
        print("[wisecoco-bard] ExclusiveMetalSurface shown on CG=\(display.boundsDescription) AppKit=\(actualFrame) scale=\(targetScreen.backingScaleFactor)")
        fflush(stdout)
    }

    func hide() {
        let wasVisible = isVisible
        panel?.orderOut(nil)
        isVisible = false
        currentDisplayID = nil
        needsFullUpload = true
        if wasVisible {
            print("[wisecoco-bard] ExclusiveMetalSurface hidden")
            fflush(stdout)
        }
    }

    func showOrReposition(on display: MatchedDisplay, force: Bool = false) {
        if !isVisible || panel == nil {
            show(on: display)
        } else {
            repositionIfNeeded(on: display, force: force)
        }
    }

    func repositionIfNeeded(on display: MatchedDisplay, force: Bool = false) {
        guard isVisible else { return }
        guard isExternalNonMainDisplay(display.id),
              let targetScreen = screen(for: display.id) else {
            hide()
            return
        }
        currentDisplayID = display.id
        reposition(on: targetScreen, expectedDisplayID: display.id, force: force)
    }

    func present(
        from shmPointer: UnsafeRawPointer,
        spec: FramebufferSpec,
        dirtyRects: [DirtyRect]
    ) {
        guard isVisible,
              let device,
              let commandQueue,
              let metalLayer else {
            return
        }

        // Self-heal if WindowServer shifted the panel between reconfiguration notifications,
        // and immediately hide if the target display went offline, became main, or lost its NSScreen.
        guard let displayID = currentDisplayID,
              isExternalNonMainDisplay(displayID),
              let targetScreen = screen(for: displayID) else {
            hide()
            return
        }
        reposition(on: targetScreen, expectedDisplayID: displayID, force: false)
        guard isVisible else { return }
        if let actualID = screenID(of: panel?.screen), actualID != displayID {
            print("[wisecoco-bard] ExclusiveMetalSurface: WindowServer placed panel on display \(actualID) instead of \(displayID); hiding")
            fflush(stdout)
            hide()
            return
        }

        // Recreate staging texture if client framebuffer dimensions changed
        if texture == nil || textureWidth != spec.width || textureHeight != spec.height {
            let desc = MTLTextureDescriptor.texture2DDescriptor(
                pixelFormat: .bgra8Unorm,
                width: spec.width,
                height: spec.height,
                mipmapped: false
            )
            desc.usage = [.shaderRead]
            desc.storageMode = .shared
            guard let tex = device.makeTexture(descriptor: desc) else { return }
            texture = tex
            textureWidth = spec.width
            textureHeight = spec.height
            needsFullUpload = true
        }

        guard let texture else { return }

        let rectsToUpload: [DirtyRect]
        if needsFullUpload || dirtyRects.isEmpty {
            rectsToUpload = [DirtyRect(x: 0, y: 0, width: spec.width, height: spec.height)]
            needsFullUpload = false
        } else {
            rectsToUpload = DirtyRectMerger.merge(dirtyRects, boundsWidth: spec.width, boundsHeight: spec.height)
        }

        for r in rectsToUpload {
            let offset = r.y * spec.bytesPerRow + r.x * 4
            let region = MTLRegionMake2D(r.x, r.y, r.width, r.height)
            texture.replace(
                region: region,
                mipmapLevel: 0,
                withBytes: shmPointer.advanced(by: offset),
                bytesPerRow: spec.bytesPerRow
            )
        }

        guard let drawable = metalLayer.nextDrawable(),
              let cmdBuf = commandQueue.makeCommandBuffer(),
              let blit = cmdBuf.makeBlitCommandEncoder() else {
            return
        }

        let dstTex = drawable.texture
        if dstTex.width == texture.width && dstTex.height == texture.height {
            blit.copy(
                from: texture,
                sourceSlice: 0,
                sourceLevel: 0,
                sourceOrigin: MTLOrigin(x: 0, y: 0, z: 0),
                sourceSize: MTLSize(width: texture.width, height: texture.height, depth: 1),
                to: dstTex,
                destinationSlice: 0,
                destinationLevel: 0,
                destinationOrigin: MTLOrigin(x: 0, y: 0, z: 0)
            )
            blit.endEncoding()
        } else {
            blit.endEncoding()
            // Scale cleanly (e.g. 1920x550 -> 3840x1100) using nearest-neighbor/linear copy fallback via CoreImage
            let ciImage = CIImage(mtlTexture: texture, options: [.colorSpace: CGColorSpaceCreateDeviceRGB()])
            if let img = ciImage, let ciContext {
                // CIImage(mtlTexture:) treats texture row 0 as bottom-left; flip vertically
                // so BGRA row 0 stays at the top edge of the screen.
                let flipped = img.oriented(.downMirrored)
                let sx = CGFloat(dstTex.width) / CGFloat(texture.width)
                let sy = CGFloat(dstTex.height) / CGFloat(texture.height)
                let scaled = flipped.transformed(by: CGAffineTransform(scaleX: sx, y: sy))
                let bounds = CGRect(x: 0, y: 0, width: dstTex.width, height: dstTex.height)
                ciContext.render(scaled, to: dstTex, commandBuffer: cmdBuf, bounds: bounds, colorSpace: CGColorSpaceCreateDeviceRGB())
            }
        }

        cmdBuf.present(drawable)
        cmdBuf.commit()
    }

    private func ensureAppInitialized() {
        if NSApp == nil {
            let app = NSApplication.shared
            app.setActivationPolicy(.prohibited)
        }
    }

    private func screenID(of screen: NSScreen?) -> CGDirectDisplayID? {
        let num = screen?.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber
        return num?.uint32Value
    }

    private func isExternalNonMainDisplay(_ displayID: CGDirectDisplayID) -> Bool {
        CGDisplayIsActive(displayID) != 0
            && CGDisplayIsOnline(displayID) != 0
            && CGDisplayIsBuiltin(displayID) == 0
            && CGDisplayIsMain(displayID) == 0
    }

    private func screen(for displayID: CGDirectDisplayID) -> NSScreen? {
        NSScreen.screens.first { screenID(of: $0) == displayID }
    }

    private func reposition(on targetScreen: NSScreen, expectedDisplayID: CGDirectDisplayID, force: Bool, orderFront: Bool = true) {
        let targetFrame = targetScreen.frame
        let targetSize = CGRect(origin: .zero, size: targetFrame.size)
        let targetScale = targetScreen.backingScaleFactor
        let targetDrawable = CGSize(
            width: targetFrame.width * targetScale,
            height: targetFrame.height * targetScale
        )

        let frameChanged = (panel?.frame != targetFrame)
        let layerChanged = (metalLayer?.frame != targetSize)
            || (metalLayer?.contentsScale != targetScale)
            || (metalLayer?.drawableSize != targetDrawable)

        guard force || frameChanged || layerChanged else { return }

        panel?.setFrame(targetFrame, display: true)
        panel?.contentView?.frame = targetSize
        metalLayer?.frame = targetSize
        metalLayer?.contentsScale = targetScale
        metalLayer?.drawableSize = targetDrawable
        if force && orderFront {
            panel?.orderFrontRegardless()
        }
        if panel?.isVisible == true,
           let actualID = screenID(of: panel?.screen),
           actualID != expectedDisplayID {
            print("[wisecoco-bard] ExclusiveMetalSurface: WindowServer placed panel on display \(actualID) instead of \(expectedDisplayID); hiding")
            fflush(stdout)
            hide()
            return
        }
        print("[wisecoco-bard] ExclusiveMetalSurface repositioned -> AppKit=\(panel?.frame ?? .zero) scale=\(targetScale) force=\(force)")
        fflush(stdout)
    }
}
