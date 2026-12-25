import Darwin
import Foundation
import TouchCore

/// Unix Domain Socket IPC server (chmod 0600) for wisecoco-ctl, menu bar UI, and Tier 2 clients.
final class IPCServer: @unchecked Sendable {
    enum StartError: LocalizedError {
        case alreadyRunning(String)

        var errorDescription: String? {
            switch self {
            case .alreadyRunning(let path):
                return "Another wisecoco-bard instance is already running for \(path)"
            }
        }
    }

    let socketPath: String
    /// Async request handler invoked on `queue`; call `reply` from any queue to send the response.
    /// Avoids blocking `queue` on `DispatchQueue.main.sync`, preventing AB-BA deadlock during SIGINT/SIGTERM.
    var onRequest: ((IPCMessage, @escaping @Sendable (IPCMessage) -> Void) -> Void)?

    private var lockFD: Int32 = -1
    private var listenFD: Int32 = -1
    private var acceptSource: DispatchSourceRead?
    private let queue = DispatchQueue(label: "dev.wisecoco.bar.ipc")
    private var subscribers: [Int32] = []
    private var clientBuffers: [Int32: [UInt8]] = [:]
    private var clientSources: [Int32: DispatchSourceRead] = [:]

    init(socketPath: String = IPCFraming.defaultSocketPath) {
        self.socketPath = socketPath
    }

    deinit {
        stop()
    }

    func start() throws {
        let dir = URL(fileURLWithPath: socketPath).deletingLastPathComponent()
        try FileManager.default.createDirectory(
            at: dir,
            withIntermediateDirectories: true,
            attributes: [.posixPermissions: 0o700]
        )

        // Acquire an exclusive non-blocking lock before touching `socketPath` so a second
        // daemon never unlinks a live socket or steals the seized HID device.
        let lockPath = "\(socketPath).lock"
        let lfd = open(lockPath, O_CREAT | O_RDWR, S_IRUSR | S_IWUSR)
        guard lfd >= 0 else {
            throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
        }
        if flock(lfd, LOCK_EX | LOCK_NB) != 0 {
            let e = errno
            close(lfd)
            if e == EWOULDBLOCK || e == EAGAIN {
                throw StartError.alreadyRunning(socketPath)
            }
            throw POSIXError(POSIXErrorCode(rawValue: e) ?? .EIO)
        }
        lockFD = lfd

        unlink(socketPath)

        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else {
            let e = errno
            releaseLock()
            throw POSIXError(POSIXErrorCode(rawValue: e) ?? .EIO)
        }

        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        let bytes = Array(socketPath.utf8CString)
        guard bytes.count <= MemoryLayout.size(ofValue: addr.sun_path) else {
            close(fd)
            releaseLock()
            throw CocoaError(.fileWriteInvalidFileName)
        }
        withUnsafeMutableBytes(of: &addr.sun_path) { raw in
            for (i, b) in bytes.enumerated() { raw[i] = UInt8(bitPattern: b) }
        }

        let bindRes = withUnsafePointer(to: &addr) { ptr in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.bind(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
        guard bindRes == 0 else {
            let e = errno
            close(fd)
            releaseLock()
            throw POSIXError(POSIXErrorCode(rawValue: e) ?? .EADDRINUSE)
        }

        chmod(socketPath, 0o600)
        guard listen(fd, 16) == 0 else {
            let e = errno
            close(fd)
            unlink(socketPath)
            releaseLock()
            throw POSIXError(POSIXErrorCode(rawValue: e) ?? .EIO)
        }

        _ = fcntl(fd, F_SETFL, O_NONBLOCK)
        listenFD = fd

        let src = DispatchSource.makeReadSource(fileDescriptor: fd, queue: queue)
        src.setEventHandler { [weak self] in
            self?.acceptPending()
        }
        src.resume()
        acceptSource = src
    }

    func stop() {
        acceptSource?.cancel()
        acceptSource = nil
        var hadSocket = false
        queue.sync {
            for (fd, s) in clientSources {
                shutdown(fd, SHUT_RDWR)
                s.cancel()
            }
            clientSources.removeAll()
            clientBuffers.removeAll()
            subscribers.removeAll()
            if listenFD >= 0 {
                close(listenFD)
                listenFD = -1
                hadSocket = true
            }
        }
        if hadSocket {
            unlink(socketPath)
        }
        releaseLock()
    }

    private func releaseLock() {
        if lockFD >= 0 {
            flock(lockFD, LOCK_UN)
            close(lockFD)
            lockFD = -1
        }
    }

    func broadcastTouch(_ frame: TouchFrame) {
        queue.async { [weak self] in
            guard let self, !self.subscribers.isEmpty else { return }
            guard let data = try? IPCFraming.encode(.touchFrame(frame)) else { return }
            for fd in self.subscribers {
                self.sendBytes(data, to: fd)
            }
        }
    }

    private func acceptPending() {
        while true {
            let clientFD = accept(listenFD, nil, nil)
            if clientFD < 0 { break }
            _ = fcntl(clientFD, F_SETFL, O_NONBLOCK)
            var noSigPipe: Int32 = 1
            setsockopt(clientFD, SOL_SOCKET, SO_NOSIGPIPE, &noSigPipe, socklen_t(MemoryLayout<Int32>.size))

            clientBuffers[clientFD] = []
            let src = DispatchSource.makeReadSource(fileDescriptor: clientFD, queue: queue)
            src.setEventHandler { [weak self] in
                self?.readFromClient(clientFD)
            }
            src.setCancelHandler {
                close(clientFD)
            }
            src.resume()
            clientSources[clientFD] = src
        }
    }

    private func readFromClient(_ fd: Int32) {
        var temp = [UInt8](repeating: 0, count: 4096)
        let n = read(fd, &temp, temp.count)
        if n <= 0 {
            disconnect(fd)
            return
        }
        clientBuffers[fd, default: []].append(contentsOf: temp.prefix(n))
        while true {
            do {
                guard let msg = try IPCFraming.decode(from: &clientBuffers[fd, default: []]) else { break }
                if case .subscribeTouch = msg {
                    if !subscribers.contains(fd) {
                        subscribers.append(fd)
                    }
                    send(.ack("subscribed"), to: fd)
                    continue
                }
                if let onRequest {
                    onRequest(msg) { [weak self] reply in
                        self?.queue.async { [weak self] in
                            guard let self, self.clientSources[fd] != nil else { return }
                            self.send(reply, to: fd)
                        }
                    }
                } else {
                    send(.error("unhandled"), to: fd)
                }
            } catch {
                send(.error("decode error"), to: fd)
                disconnect(fd)
                return
            }
        }
    }

    private func disconnect(_ fd: Int32) {
        subscribers.removeAll { $0 == fd }
        clientBuffers.removeValue(forKey: fd)
        if let src = clientSources.removeValue(forKey: fd) {
            src.cancel()
        }
    }

    private func send(_ msg: IPCMessage, to fd: Int32) {
        guard let bytes = try? IPCFraming.encode(msg) else { return }
        sendBytes(bytes, to: fd)
    }

    private func sendBytes(_ bytes: [UInt8], to fd: Int32) {
        bytes.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return }
            var sent = 0
            while sent < raw.count {
                let n = write(fd, base.advanced(by: sent), raw.count - sent)
                if n <= 0 { break }
                sent += n
            }
        }
    }
}
