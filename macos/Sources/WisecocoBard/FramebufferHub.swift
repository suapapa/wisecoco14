import Darwin
import Foundation
import ShmShim
import TouchCore

/// Double-buffered POSIX shared-memory framebuffer (`BGRA8888`) shared between
/// IPC clients and `ExclusiveMetalSurface` (or future Tier 3A `RemoteUsbFbBackend`).
final class FramebufferHub: @unchecked Sendable {
    // Keep names short (< 31 bytes PSHMNAMLEN on macOS) and scoped to this daemon's PID
    // so separate instances never overwrite or unlink each other's shared memory.
    private let shmNames: [String] = {
        let pid = getpid()
        return ["/wisecoco_\(pid)_fb0", "/wisecoco_\(pid)_fb1"]
    }()

    private(set) var spec: FramebufferSpec?
    private var fds: [Int32] = []
    private var mappings: [UnsafeMutableRawPointer] = []
    private var mappingSize: Int = 0
    private(set) var frameSeq: UInt64 = 0

    deinit {
        releaseAll()
    }

    func acquire(width: Int, height: Int, format: String = "BGRA8888") throws -> FramebufferSpec {
        guard width > 0, height > 0, width <= 4096, height <= 2160 else {
            throw CocoaError(.validationNumberTooLarge)
        }
        guard format == "BGRA8888" else {
            throw CocoaError(.featureUnsupported)
        }

        // Reuse existing SHM mapping if dimensions match
        if let existing = spec, existing.width == width, existing.height == height, existing.format == format {
            return existing
        }

        releaseAll()
        let bytesPerRow = width * 4
        let size = bytesPerRow * height
        var openedFDs: [Int32] = []
        var mapped: [UnsafeMutableRawPointer] = []

        do {
            for name in shmNames {
                shm_unlink(name)
                let fd = wisecoco_shm_open_create(name, O_CREAT | O_RDWR, S_IRUSR | S_IWUSR)
                guard fd >= 0 else {
                    throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
                }
                if ftruncate(fd, off_t(size)) != 0 {
                    let e = errno
                    close(fd)
                    shm_unlink(name)
                    throw POSIXError(POSIXErrorCode(rawValue: e) ?? .ENOSPC)
                }
                let ptr = mmap(nil, size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0)
                guard ptr != MAP_FAILED, let validPtr = ptr else {
                    let e = errno
                    close(fd)
                    shm_unlink(name)
                    throw POSIXError(POSIXErrorCode(rawValue: e) ?? .ENOMEM)
                }
                // Clear buffer to dark slate background
                memset(validPtr, 0, size)
                openedFDs.append(fd)
                mapped.append(validPtr)
            }
        } catch {
            for i in 0..<mapped.count {
                munmap(mapped[i], size)
                close(openedFDs[i])
                shm_unlink(shmNames[i])
            }
            throw error
        }

        self.fds = openedFDs
        self.mappings = mapped
        self.mappingSize = size
        let newSpec = FramebufferSpec(
            width: width,
            height: height,
            bytesPerRow: bytesPerRow,
            format: format,
            shmNames: shmNames
        )
        self.spec = newSpec
        return newSpec
    }

    func bufferPointer(index: Int) -> UnsafeMutableRawPointer? {
        guard index >= 0, index < mappings.count else { return nil }
        return mappings[index]
    }

    func nextFrameSequence() -> UInt64 {
        frameSeq += 1
        return frameSeq
    }

    func releaseAll() {
        for i in 0..<mappings.count {
            munmap(mappings[i], mappingSize)
        }
        mappings.removeAll()
        for fd in fds {
            close(fd)
        }
        fds.removeAll()
        if spec != nil {
            for name in shmNames {
                shm_unlink(name)
            }
        }
        spec = nil
        mappingSize = 0
    }
}
