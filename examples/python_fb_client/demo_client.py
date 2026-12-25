#!/usr/bin/env python3
"""
Wisecoco 14" Tier 2 (exclusive_fb) demo client.

Uses only Python stdlib (socket, mmap, ctypes for POSIX shm_open) to:
  1. Switch wisecoco-bard to `exclusive_fb` mode
  2. Acquire double-buffered BGRA8888 POSIX shared memory (default 1920x550 -> 2x scaled to 3840x1100)
  3. Subscribe to calibrated multi-touch frames (zero mouse cursor interference!)
  4. Render an animated scan bar + live 10-point multi-touch ripples via dirty-rect commits.

Run while `wisecoco-bard` is running:
  python3 examples/python_fb_client/demo_client.py
"""

import argparse
import ctypes
import ctypes.util
import json
import mmap
import os
import socket
import struct
import sys
import time

O_RDWR = os.O_RDWR
PROT_READ = mmap.PROT_READ
PROT_WRITE = mmap.PROT_WRITE
MAP_SHARED = mmap.MAP_SHARED

libc = ctypes.CDLL(ctypes.util.find_library("c"), use_errno=True)
libc.shm_open.argtypes = [ctypes.c_char_p, ctypes.c_int, ctypes.c_uint16]
libc.shm_open.restype = ctypes.c_int


def default_socket_path() -> str:
    return os.path.expanduser("~/Library/Application Support/WisecocoBar/run/bard.sock")


def send_msg(sock: socket.socket, obj: dict) -> None:
    payload = json.dumps(obj).encode("utf-8")
    sock.sendall(struct.pack("<I", len(payload)) + payload)


def recv_exact(sock: socket.socket, n: int) -> bytes:
    buf = bytearray()
    while len(buf) < n:
        chunk = sock.recv(n - len(buf))
        if not chunk:
            raise ConnectionError("IPC socket closed")
        buf.extend(chunk)
    return bytes(buf)


def recv_msg(sock: socket.socket) -> dict:
    (length,) = struct.unpack("<I", recv_exact(sock, 4))
    raw = recv_exact(sock, length)
    return json.loads(raw.decode("utf-8"))


def open_shm(name: str, size: int) -> mmap.mmap:
    fd = libc.shm_open(name.encode("utf-8"), O_RDWR, 0)
    if fd < 0:
        err = ctypes.get_errno()
        raise OSError(err, os.strerror(err), name)
    try:
        return mmap.mmap(fd, size, flags=MAP_SHARED, prot=PROT_READ | PROT_WRITE)
    finally:
        os.close(fd)


def fill_rect(buf: bytearray, stride: int, w: int, h: int, x0: int, y0: int, rw: int, rh: int, bgra: bytes) -> None:
    x1 = max(0, min(w, x0 + rw))
    y1 = max(0, min(h, y0 + rh))
    x0 = max(0, x0)
    y0 = max(0, y0)
    if x1 <= x0 or y1 <= y0:
        return
    row_bytes = bgra * (x1 - x0)
    for y in range(y0, y1):
        off = y * stride + x0 * 4
        buf[off : off + len(row_bytes)] = row_bytes


def draw_circle_outline(buf: bytearray, stride: int, w: int, h: int, cx: int, cy: int, radius: int, thickness: int, bgra: bytes) -> None:
    r_outer = radius + thickness
    r_in_sq = max(0, radius - thickness) ** 2
    r_out_sq = r_outer ** 2
    y_min = max(0, cy - r_outer)
    y_max = min(h - 1, cy + r_outer)
    x_min = max(0, cx - r_outer)
    x_max = min(w - 1, cx + r_outer)
    for y in range(y_min, y_max + 1):
        dy = y - cy
        dy2 = dy * dy
        row_off = y * stride
        for x in range(x_min, x_max + 1):
            dx = x - cx
            d2 = dx * dx + dy2
            if r_in_sq <= d2 <= r_out_sq:
                off = row_off + x * 4
                buf[off : off + 4] = bgra


def main() -> None:
    parser = argparse.ArgumentParser(description="Wisecoco 14\" Tier 2 SHM demo client")
    parser.add_argument("--socket", default=default_socket_path())
    parser.add_argument("--width", type=int, default=1920)
    parser.add_argument("--height", type=int, default=550)
    parser.add_argument("--fps", type=int, default=30)
    parser.add_argument("--duration", type=float, default=0.0, help="Seconds to run (0 = until Ctrl+C)")
    args = parser.parse_args()

    # 1. Control + Framebuffer socket
    ctrl = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    ctrl.connect(args.socket)

    send_msg(ctrl, {"type": "set_mode", "mode": "exclusive_fb"})
    print("mode:", recv_msg(ctrl))

    send_msg(ctrl, {"type": "fb_acquire", "width": args.width, "height": args.height, "format": "BGRA8888"})
    acq = recv_msg(ctrl)
    if acq.get("type") != "fb_acquired":
        print("ERROR:", acq, file=sys.stderr)
        sys.exit(1)
    spec = acq["spec"]
    w, h, stride = spec["width"], spec["height"], spec["bytesPerRow"]
    buf_size = stride * h
    shm_bufs = [open_shm(name, buf_size) for name in spec["shmNames"]]
    print(f"Acquired SHM {w}x{h} ({buf_size / (1024*1024):.1f} MB x {len(shm_bufs)}): {spec['shmNames']}")

    # 2. Dedicated touch subscription socket (non-blocking)
    touch_sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    touch_sock.connect(args.socket)
    send_msg(touch_sock, {"type": "subscribe_touch"})
    _ = recv_msg(touch_sock)
    touch_sock.setblocking(False)

    # Pre-build background frame (dark slate + subtle horizontal accent grid)
    base = bytearray(b"\x1a\x12\x0e\xff" * (w * h))
    fill_rect(base, stride, w, h, 0, 0, w, 6, b"\xe8\x9b\x38\xff")          # top cyan-blue accent bar
    fill_rect(base, stride, w, h, 0, h - 6, w, 6, b"\x58\xb4\x28\xff")      # bottom emerald accent bar
    for gx in range(0, w, w // 12):
        fill_rect(base, stride, w, h, gx, 6, 2, h - 12, b"\x28\x1e\x19\xff")
    for gy in range(0, h, h // 4):
        fill_rect(base, stride, w, h, 0, gy, w, 2, b"\x28\x1e\x19\xff")

    palette = [
        b"\xff\xb0\x40\xff",
        b"\x80\xff\x60\xff",
        b"\x50\xa0\xff\xff",
        b"\xff\x60\xd0\xff",
        b"\x60\xf0\xff\xff",
    ]
    active_touches: dict[int, tuple[float, float]] = {}
    ripples: list[tuple[float, float, float, bytes]] = []
    touch_rx_buf = bytearray()

    work = bytearray(base)
    idx = 0
    frame_interval = 1.0 / max(1, args.fps)
    t_start = time.monotonic()
    frames = 0

    print("Rendering exclusive_fb demo. Touch the Wisecoco screen! (Ctrl+C to exit)")
    try:
        while True:
            loop_t0 = time.monotonic()
            if args.duration > 0 and (loop_t0 - t_start) >= args.duration:
                break

            # Drain incoming touch frames
            try:
                while True:
                    chunk = touch_sock.recv(8192)
                    if not chunk:
                        break
                    touch_rx_buf.extend(chunk)
            except BlockingIOError:
                pass

            while len(touch_rx_buf) >= 4:
                (plen,) = struct.unpack("<I", touch_rx_buf[:4])
                if len(touch_rx_buf) < 4 + plen:
                    break
                msg = json.loads(touch_rx_buf[4 : 4 + plen].decode("utf-8"))
                del touch_rx_buf[: 4 + plen]
                if msg.get("type") == "touch_frame":
                    for c in msg["frame"]["contacts"]:
                        cid = c["id"]
                        phase = c["phase"]
                        if phase in (3, 4, "ended", "cancelled"):
                            active_touches.pop(cid, None)
                        else:
                            nx, ny = c["normX"], c["normY"]
                            active_touches[cid] = (nx, ny)
                            color = palette[cid % len(palette)]
                            ripples.append((nx, ny, loop_t0, color))

            # Render fresh frame into working buffer
            work[:] = base

            # Animated vertical scanner bar showing live 60Hz/30Hz smoothness
            scan_x = int(((loop_t0 - t_start) * 260.0) % w)
            fill_rect(work, stride, w, h, scan_x, 6, 18, h - 12, b"\x55\x3a\x22\xff")

            # Expanding touch ripples
            new_ripples = []
            for rx, ry, born, color in ripples:
                age = loop_t0 - born
                if age < 0.65:
                    radius = int(16 + age * 150)
                    draw_circle_outline(work, stride, w, h, int(rx * w), int(ry * h), radius, 3, color)
                    new_ripples.append((rx, ry, born, color))
            ripples = new_ripples[-40:]

            # Solid-ring active fingers
            for cid, (nx, ny) in active_touches.items():
                cx, cy = int(nx * w), int(ny * h)
                color = palette[cid % len(palette)]
                fill_rect(work, stride, w, h, cx - 20, cy - 20, 40, 40, color)

            # Copy into shared memory slot & commit
            shm_bufs[idx][:] = work
            send_msg(
                ctrl,
                {
                    "type": "fb_commit",
                    "buffer_idx": idx,
                    "rects": [{"x": 0, "y": 0, "width": w, "height": h}],
                },
            )
            _ = recv_msg(ctrl)
            idx = 1 - idx
            frames += 1

            elapsed = time.monotonic() - loop_t0
            if elapsed < frame_interval:
                time.sleep(frame_interval - elapsed)
    except KeyboardInterrupt:
        pass
    finally:
        for m in shm_bufs:
            m.close()
        touch_sock.close()
        ctrl.close()
        dt = max(0.001, time.monotonic() - t_start)
        print(f"Stopped after {frames} frames ({frames / dt:.1f} fps).")


if __name__ == "__main__":
    main()
