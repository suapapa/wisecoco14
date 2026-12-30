use std::ffi::CString;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::ptr;
use std::slice;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct DirtyRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FramebufferSpec {
    pub width: usize,
    pub height: usize,
    pub bytes_per_row: usize,
    pub format: String,
    pub shm_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TouchContact {
    pub id: u8,
    /// 0=began, 1=moved, 2=stationary, 3=ended, 4=cancelled
    pub phase: u8,
    pub norm_x: f64,
    pub norm_y: f64,
}

impl TouchContact {
    pub fn is_ended(&self) -> bool {
        self.phase == 3 || self.phase == 4
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TouchFrame {
    pub timestamp_ns: u64,
    pub source_id: String,
    pub contacts: Vec<TouchContact>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DaemonStatus {
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default, rename = "displayID")]
    pub display_id: Option<u32>,
    #[serde(default)]
    pub display_bounds: Option<String>,
    #[serde(default)]
    pub surface_active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommitReply {
    pub frame_seq: u64,
    pub surface_active: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcMessage {
    GetStatus,
    Status {
        status: DaemonStatus,
    },
    SetMode {
        mode: String,
    },
    SubscribeTouch,
    FbAcquire {
        width: usize,
        height: usize,
        format: String,
    },
    FbAcquired {
        spec: FramebufferSpec,
    },
    FbCommit {
        buffer_idx: usize,
        rects: Vec<DirtyRect>,
    },
    FbReleased {
        buffer_idx: usize,
        frame_seq: u64,
        #[serde(default = "default_true")]
        surface_active: bool,
    },
    TouchFrame {
        frame: TouchFrame,
    },
    Ack {
        message: String,
    },
    Error {
        message: String,
    },
}

pub fn default_socket_path() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join("Library/Application Support/WisecocoBar/run/bard.sock")
}

pub fn send_msg(stream: &mut UnixStream, msg: &IpcMessage) -> io::Result<()> {
    let payload =
        serde_json::to_vec(msg).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let len = u32::try_from(payload.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "IPC payload too large"))?;
    stream.write_all(&len.to_le_bytes())?;
    stream.write_all(&payload)?;
    stream.flush()
}

pub fn recv_msg(stream: &mut UnixStream) -> io::Result<IpcMessage> {
    let mut len_buf = [0u8; 4];
    stream.read_exact(&mut len_buf)?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > 16 * 1024 * 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "IPC message exceeds 16 MiB limit",
        ));
    }
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload)?;
    serde_json::from_slice(&payload).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Non-blocking reader that decodes 4-byte LE length-prefixed IPC messages.
pub struct TouchSubscriber {
    stream: UnixStream,
    rx_buf: Vec<u8>,
}

impl TouchSubscriber {
    pub fn connect(socket_path: &str) -> io::Result<Self> {
        let mut stream = UnixStream::connect(socket_path)?;
        send_msg(&mut stream, &IpcMessage::SubscribeTouch)?;
        match recv_msg(&mut stream)? {
            IpcMessage::Ack { .. } => {}
            other => {
                return Err(io::Error::other(format!(
                    "unexpected subscribe reply: {other:?}"
                )));
            }
        }
        stream.set_nonblocking(true)?;
        Ok(Self {
            stream,
            rx_buf: Vec::with_capacity(8192),
        })
    }

    pub fn poll_frames(&mut self) -> io::Result<Vec<TouchFrame>> {
        let mut tmp = [0u8; 8192];
        loop {
            match self.stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => self.rx_buf.extend_from_slice(&tmp[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }

        let mut frames = Vec::new();
        let mut offset = 0usize;
        while self.rx_buf.len() - offset >= 4 {
            let mut len_bytes = [0u8; 4];
            len_bytes.copy_from_slice(&self.rx_buf[offset..offset + 4]);
            let plen = u32::from_le_bytes(len_bytes) as usize;
            if self.rx_buf.len() - offset < 4 + plen {
                break;
            }
            let raw = &self.rx_buf[offset + 4..offset + 4 + plen];
            offset += 4 + plen;
            if let Ok(IpcMessage::TouchFrame { frame }) = serde_json::from_slice::<IpcMessage>(raw)
            {
                frames.push(frame);
            }
        }
        if offset > 0 {
            self.rx_buf.drain(..offset);
        }
        Ok(frames)
    }
}

/// RAII wrapper around a POSIX shared-memory mapping (`BGRA8888`).
pub struct ShmBuffer {
    ptr: *mut u8,
    len: usize,
}

impl ShmBuffer {
    pub fn open(name: &str, len: usize) -> io::Result<Self> {
        let c_name = CString::new(name)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "SHM name contains NUL"))?;
        // SAFETY: `c_name` is a valid NUL-terminated C string. O_RDWR without O_CREAT
        // ignores the variadic mode argument on Darwin/POSIX.
        let fd = unsafe { libc::shm_open(c_name.as_ptr(), libc::O_RDWR, 0) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }

        // SAFETY: `fd` is a valid open shared-memory descriptor of size `len`.
        let mapped = unsafe {
            libc::mmap(
                ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd,
                0,
            )
        };
        // SAFETY: Closing `fd` after `mmap` keeps the mapping valid.
        unsafe {
            libc::close(fd);
        }
        if mapped == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            ptr: mapped.cast::<u8>(),
            len,
        })
    }

    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        // SAFETY: `self.ptr` points to a valid writable mapping of `self.len` bytes
        // for the lifetime of `self`.
        unsafe { slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}

impl Drop for ShmBuffer {
    fn drop(&mut self) {
        if !self.ptr.is_null() && self.len > 0 {
            // SAFETY: `self.ptr` and `self.len` came directly from a successful `mmap`.
            unsafe {
                libc::munmap(self.ptr.cast::<libc::c_void>(), self.len);
            }
        }
    }
}

/// High-level client owning the control socket and double-buffered SHM slots.
pub struct FramebufferClient {
    ctrl: UnixStream,
    pub spec: FramebufferSpec,
    buffers: Vec<ShmBuffer>,
    next_idx: usize,
}

impl FramebufferClient {
    pub fn connect_exclusive(socket_path: &str, width: usize, height: usize) -> io::Result<Self> {
        let mut ctrl = UnixStream::connect(socket_path)?;
        send_msg(
            &mut ctrl,
            &IpcMessage::SetMode {
                mode: "exclusive_fb".to_string(),
            },
        )?;
        match recv_msg(&mut ctrl)? {
            IpcMessage::Ack { .. } => {}
            other => {
                return Err(io::Error::other(format!(
                    "failed to switch to exclusive_fb: {other:?}"
                )));
            }
        }

        send_msg(
            &mut ctrl,
            &IpcMessage::FbAcquire {
                width,
                height,
                format: "BGRA8888".to_string(),
            },
        )?;
        let spec = match recv_msg(&mut ctrl)? {
            IpcMessage::FbAcquired { spec } => spec,
            other => {
                return Err(io::Error::other(format!("fb_acquire failed: {other:?}")));
            }
        };

        let buf_len = spec.bytes_per_row * spec.height;
        let mut buffers = Vec::with_capacity(spec.shm_names.len());
        for name in &spec.shm_names {
            buffers.push(ShmBuffer::open(name, buf_len)?);
        }

        Ok(Self {
            ctrl,
            spec,
            buffers,
            next_idx: 0,
        })
    }

    pub fn back_buffer(&mut self) -> &mut [u8] {
        self.buffers[self.next_idx].as_mut_slice()
    }

    pub fn query_status(&mut self) -> io::Result<DaemonStatus> {
        send_msg(&mut self.ctrl, &IpcMessage::GetStatus)?;
        match recv_msg(&mut self.ctrl)? {
            IpcMessage::Status { status } => Ok(status),
            other => Err(io::Error::other(format!(
                "unexpected get_status reply: {other:?}"
            ))),
        }
    }

    pub fn commit(&mut self, rects: Vec<DirtyRect>) -> io::Result<CommitReply> {
        let idx = self.next_idx;
        send_msg(
            &mut self.ctrl,
            &IpcMessage::FbCommit {
                buffer_idx: idx,
                rects,
            },
        )?;
        let reply = match recv_msg(&mut self.ctrl)? {
            IpcMessage::FbReleased {
                frame_seq,
                surface_active,
                ..
            } => CommitReply {
                frame_seq,
                surface_active,
            },
            other => {
                return Err(io::Error::other(format!(
                    "unexpected fb_commit reply: {other:?}"
                )));
            }
        };
        self.next_idx = (idx + 1) % self.buffers.len();
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_message_serializes_matching_swift_schema() {
        let msg = IpcMessage::FbCommit {
            buffer_idx: 1,
            rects: vec![DirtyRect {
                x: 10,
                y: 20,
                width: 100,
                height: 50,
            }],
        };
        let json = serde_json::to_string(&msg).unwrap();
        assert!(json.contains("\"type\":\"fb_commit\""));
        assert!(json.contains("\"buffer_idx\":1"));
    }

    #[test]
    fn touch_frame_deserializes_swift_camel_case() {
        let raw = r#"{"type":"touch_frame","frame":{"timestampNs":123,"sourceId":"3632:0503","contacts":[{"id":0,"phase":0,"normX":0.25,"normY":0.75}]}}"#;
        let msg: IpcMessage = serde_json::from_str(raw).unwrap();
        match msg {
            IpcMessage::TouchFrame { frame } => {
                assert_eq!(frame.contacts.len(), 1);
                assert!(!frame.contacts[0].is_ended());
            }
            other => panic!("unexpected variant: {other:?}"),
        }
    }

    #[test]
    fn fb_released_surface_active_and_defaults() {
        let raw_inactive =
            r#"{"type":"fb_released","buffer_idx":1,"frame_seq":42,"surface_active":false}"#;
        match serde_json::from_str::<IpcMessage>(raw_inactive).unwrap() {
            IpcMessage::FbReleased {
                buffer_idx,
                frame_seq,
                surface_active,
            } => {
                assert_eq!(buffer_idx, 1);
                assert_eq!(frame_seq, 42);
                assert!(!surface_active);
            }
            other => panic!("unexpected variant: {other:?}"),
        }

        let raw_legacy = r#"{"type":"fb_released","buffer_idx":0,"frame_seq":7}"#;
        match serde_json::from_str::<IpcMessage>(raw_legacy).unwrap() {
            IpcMessage::FbReleased { surface_active, .. } => assert!(surface_active),
            other => panic!("unexpected variant: {other:?}"),
        }
    }

    #[test]
    fn status_deserializes_swift_camel_case() {
        let raw = r#"{"type":"status","status":{"state":"active","mode":"exclusive_fb","displayID":3,"displayBounds":"(1470,0 3840x1100)","surfaceActive":true}}"#;
        match serde_json::from_str::<IpcMessage>(raw).unwrap() {
            IpcMessage::Status { status } => {
                assert_eq!(status.state, "active");
                assert_eq!(status.mode, "exclusive_fb");
                assert_eq!(status.display_id, Some(3));
                assert!(status.surface_active);
            }
            other => panic!("unexpected variant: {other:?}"),
        }
    }
}
