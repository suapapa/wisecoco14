use std::collections::VecDeque;
use std::process::Command;
use std::time::Instant;

const HISTORY_LEN: usize = 24;

#[derive(Debug, Clone)]
pub struct SystemSnapshot {
    pub model_label: String,
    pub cpu_total_pct: f32,
    pub cpu_history: VecDeque<f32>,
    pub core_pcts: Vec<f32>,
    pub p_cores: u32,
    pub e_cores: u32,
    pub load_1m: f64,
    pub mem_used_gb: f64,
    pub mem_total_gb: f64,
    pub mem_active_gb: f64,
    pub mem_wired_gb: f64,
    pub mem_compressed_gb: f64,
    pub mem_free_gb: f64,
    pub mem_pct: f32,
    pub gpu_pct: Option<u8>,
    pub gpu_cores: Option<u32>,
    pub disk_used_pct: u8,
    pub disk_free_gb: f64,
    pub net_rx_mbps: f64,
    pub net_tx_mbps: f64,
}

impl Default for SystemSnapshot {
    fn default() -> Self {
        Self {
            model_label: "MACOS HOST".to_string(),
            cpu_total_pct: 0.0,
            cpu_history: VecDeque::from(vec![0.0; HISTORY_LEN]),
            core_pcts: Vec::new(),
            p_cores: 0,
            e_cores: 0,
            load_1m: 0.0,
            mem_used_gb: 0.0,
            mem_total_gb: 16.0,
            mem_active_gb: 0.0,
            mem_wired_gb: 0.0,
            mem_compressed_gb: 0.0,
            mem_free_gb: 0.0,
            mem_pct: 0.0,
            gpu_pct: None,
            gpu_cores: None,
            disk_used_pct: 0,
            disk_free_gb: 0.0,
            net_rx_mbps: 0.0,
            net_tx_mbps: 0.0,
        }
    }
}

pub fn format_model_label(hw_model: &str, brand: &str) -> String {
    match hw_model.trim() {
        "Mac15,12" | "Mac15,13" => "MACBOOK AIR M3".to_string(),
        "Mac14,2" | "Mac14,15" => "MACBOOK AIR M2".to_string(),
        "Mac16,12" | "Mac16,13" => "MACBOOK AIR M4".to_string(),
        "Mac15,3" | "Mac15,6" | "Mac15,7" | "Mac15,8" | "Mac15,9" | "Mac15,10" | "Mac15,11" => {
            "MACBOOK PRO M3".to_string()
        }
        "Mac16,1" | "Mac16,5" | "Mac16,6" | "Mac16,7" | "Mac16,8" => "MACBOOK PRO M4".to_string(),
        _ => {
            let b = brand.trim();
            if b.is_empty() {
                "MACOS HOST".to_string()
            } else {
                b.to_ascii_uppercase()
            }
        }
    }
}

/// Computes `(device_util_pct, gpu_core_count)` from `ioreg -r -d 1 -w 0 -c IOAccelerator` output.
pub fn parse_ioreg_gpu(output: &str) -> (Option<u8>, Option<u32>) {
    let mut util = None;
    let mut cores = None;
    if let Some(idx) = output.find("\"Device Utilization %\"=") {
        let rest = &output[idx + "\"Device Utilization %\"=".len()..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(v) = digits.parse::<u32>() {
            util = Some(v.min(100) as u8);
        }
    }
    if let Some(idx) = output.find("\"gpu-core-count\" = ") {
        let rest = &output[idx + "\"gpu-core-count\" = ".len()..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(v) = digits.parse::<u32>() {
            cores = Some(v);
        }
    }
    (util, cores)
}

pub fn compute_mem_breakdown(
    total_bytes: u64,
    page_size: u64,
    active_pages: u64,
    wired_pages: u64,
    compressor_pages: u64,
    free_pages: u64,
) -> (f64, f64, f64, f64, f64, f64, f32) {
    let gib = 1024.0 * 1024.0 * 1024.0;
    let total_gb = total_bytes as f64 / gib;
    let active_gb = (active_pages.saturating_mul(page_size)) as f64 / gib;
    let wired_gb = (wired_pages.saturating_mul(page_size)) as f64 / gib;
    let comp_gb = (compressor_pages.saturating_mul(page_size)) as f64 / gib;
    let free_gb = (free_pages.saturating_mul(page_size)) as f64 / gib;
    let used_gb = (active_gb + wired_gb + comp_gb).clamp(0.0, total_gb);
    let pct = if total_gb > 0.0 {
        ((used_gb / total_gb) * 100.0).clamp(0.0, 100.0) as f32
    } else {
        0.0
    };
    (
        used_gb, total_gb, active_gb, wired_gb, comp_gb, free_gb, pct,
    )
}

pub struct SystemCollector {
    model_label: String,
    p_cores: u32,
    e_cores: u32,
    mem_total_bytes: u64,
    page_size: u64,
    prev_cpu_ticks: Vec<[u32; 4]>,
    prev_net: Option<(u64, u64, Instant)>,
    history: VecDeque<f32>,
    gpu_cores: Option<u32>,
    last_gpu_poll: Option<Instant>,
    last_gpu_pct: Option<u8>,
}

impl SystemCollector {
    pub fn new() -> Self {
        let hw_model = sysctl_string("hw.model").unwrap_or_default();
        let brand = sysctl_string("machdep.cpu.brand_string").unwrap_or_default();
        let p_cores = sysctl_u32("hw.perflevel0.physicalcpu").unwrap_or(0);
        let e_cores = sysctl_u32("hw.perflevel1.physicalcpu").unwrap_or(0);
        let mem_total_bytes = sysctl_u64("hw.memsize").unwrap_or(16 * 1024 * 1024 * 1024);
        let page_size = sysctl_u64("hw.pagesize").unwrap_or(16384);

        let mut collector = Self {
            model_label: format_model_label(&hw_model, &brand),
            p_cores,
            e_cores,
            mem_total_bytes,
            page_size,
            prev_cpu_ticks: Vec::new(),
            prev_net: None,
            history: VecDeque::from(vec![0.0; HISTORY_LEN]),
            gpu_cores: None,
            last_gpu_poll: None,
            last_gpu_pct: None,
        };
        // Prime initial CPU and net counters so the first visible sample has real deltas.
        let _ = collector.sample();
        collector
    }

    pub fn sample(&mut self) -> SystemSnapshot {
        let (core_pcts, cpu_total_pct) = self.sample_cpu();
        self.history.push_back(cpu_total_pct);
        while self.history.len() > HISTORY_LEN {
            self.history.pop_front();
        }

        let load_1m = read_load_1m();
        let (
            mem_used_gb,
            mem_total_gb,
            mem_active_gb,
            mem_wired_gb,
            mem_compressed_gb,
            mem_free_gb,
            mem_pct,
        ) = self.sample_memory();
        let (disk_used_pct, disk_free_gb) = read_disk_usage();
        let (net_rx_mbps, net_tx_mbps) = self.sample_net();

        let now = Instant::now();
        if self
            .last_gpu_poll
            .is_none_or(|t| now.duration_since(t).as_secs() >= 2)
        {
            if let Ok(out) = Command::new("/usr/sbin/ioreg")
                .args(["-r", "-d", "1", "-w", "0", "-c", "IOAccelerator"])
                .output()
            {
                let text = String::from_utf8_lossy(&out.stdout);
                let (util, cores) = parse_ioreg_gpu(&text);
                if util.is_some() {
                    self.last_gpu_pct = util;
                }
                if cores.is_some() {
                    self.gpu_cores = cores;
                }
            }
            self.last_gpu_poll = Some(now);
        }

        let core_total = core_pcts.len() as u32;
        let (p_cores, e_cores) = if self.p_cores + self.e_cores > 0 {
            (self.p_cores, self.e_cores)
        } else {
            (core_total, 0)
        };

        SystemSnapshot {
            model_label: self.model_label.clone(),
            cpu_total_pct,
            cpu_history: self.history.clone(),
            core_pcts,
            p_cores,
            e_cores,
            load_1m,
            mem_used_gb,
            mem_total_gb,
            mem_active_gb,
            mem_wired_gb,
            mem_compressed_gb,
            mem_free_gb,
            mem_pct,
            gpu_pct: self.last_gpu_pct,
            gpu_cores: self.gpu_cores,
            disk_used_pct,
            disk_free_gb,
            net_rx_mbps,
            net_tx_mbps,
        }
    }

    #[cfg(target_os = "macos")]
    fn sample_cpu(&mut self) -> (Vec<f32>, f32) {
        let cur = read_mach_cpu_ticks();
        if cur.is_empty() {
            return (Vec::new(), 0.0);
        }
        let mut core_pcts = Vec::with_capacity(cur.len());
        let mut busy_sum = 0u64;
        let mut total_sum = 0u64;

        if self.prev_cpu_ticks.len() == cur.len() {
            for (c, p) in cur.iter().zip(self.prev_cpu_ticks.iter()) {
                let d_user = c[0].wrapping_sub(p[0]) as u64;
                let d_sys = c[1].wrapping_sub(p[1]) as u64;
                let d_idle = c[2].wrapping_sub(p[2]) as u64;
                let d_nice = c[3].wrapping_sub(p[3]) as u64;
                let busy = d_user + d_sys + d_nice;
                let total = busy + d_idle;
                busy_sum += busy;
                total_sum += total;
                let pct = if total > 0 {
                    (busy as f32 / total as f32 * 100.0).clamp(0.0, 100.0)
                } else {
                    0.0
                };
                core_pcts.push(pct);
            }
        } else {
            core_pcts.resize(cur.len(), 0.0);
        }

        self.prev_cpu_ticks = cur;
        let total_pct = if total_sum > 0 {
            (busy_sum as f32 / total_sum as f32 * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        (core_pcts, total_pct)
    }

    #[cfg(not(target_os = "macos"))]
    fn sample_cpu(&mut self) -> (Vec<f32>, f32) {
        (Vec::new(), 0.0)
    }

    #[cfg(target_os = "macos")]
    fn sample_memory(&self) -> (f64, f64, f64, f64, f64, f64, f32) {
        if let Some((active, wired, comp, free)) = read_mach_vm_pages() {
            compute_mem_breakdown(
                self.mem_total_bytes,
                self.page_size,
                active,
                wired,
                comp,
                free,
            )
        } else {
            (
                0.0,
                self.mem_total_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
            )
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn sample_memory(&self) -> (f64, f64, f64, f64, f64, f64, f32) {
        (0.0, 16.0, 0.0, 0.0, 0.0, 0.0, 0.0)
    }

    fn sample_net(&mut self) -> (f64, f64) {
        let Some((rx, tx)) = read_net_totals() else {
            return (0.0, 0.0);
        };
        let now = Instant::now();
        let rates = if let Some((prx, ptx, prev_t)) = self.prev_net {
            let dt = now.duration_since(prev_t).as_secs_f64();
            if dt > 0.05 {
                let d_rx = rx.saturating_sub(prx) as f64 / (1024.0 * 1024.0) / dt;
                let d_tx = tx.saturating_sub(ptx) as f64 / (1024.0 * 1024.0) / dt;
                (d_rx.max(0.0), d_tx.max(0.0))
            } else {
                (0.0, 0.0)
            }
        } else {
            (0.0, 0.0)
        };
        self.prev_net = Some((rx, tx, now));
        rates
    }
}

#[cfg(target_os = "macos")]
fn sysctl_raw(name: &str) -> Option<Vec<u8>> {
    let cname = std::ffi::CString::new(name).ok()?;
    let mut size: libc::size_t = 0;
    // SAFETY: Querying size of a valid NUL-terminated sysctl name.
    if unsafe {
        libc::sysctlbyname(
            cname.as_ptr(),
            std::ptr::null_mut(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    } != 0
        || size == 0
    {
        return None;
    }
    let mut buf = vec![0u8; size];
    // SAFETY: `buf` holds `size` writable bytes for sysctlbyname output.
    if unsafe {
        libc::sysctlbyname(
            cname.as_ptr(),
            buf.as_mut_ptr().cast::<libc::c_void>(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    } != 0
    {
        return None;
    }
    buf.truncate(size);
    Some(buf)
}

#[cfg(not(target_os = "macos"))]
fn sysctl_raw(_name: &str) -> Option<Vec<u8>> {
    None
}

fn sysctl_string(name: &str) -> Option<String> {
    let mut bytes = sysctl_raw(name)?;
    while bytes.last() == Some(&0) {
        bytes.pop();
    }
    String::from_utf8(bytes).ok()
}

fn sysctl_u32(name: &str) -> Option<u32> {
    let bytes = sysctl_raw(name)?;
    let arr: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
    Some(u32::from_ne_bytes(arr))
}

fn sysctl_u64(name: &str) -> Option<u64> {
    let bytes = sysctl_raw(name)?;
    if bytes.len() >= 8 {
        let arr: [u8; 8] = bytes.get(..8)?.try_into().ok()?;
        Some(u64::from_ne_bytes(arr))
    } else if bytes.len() >= 4 {
        let arr: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
        Some(u64::from(u32::from_ne_bytes(arr)))
    } else {
        None
    }
}

fn read_load_1m() -> f64 {
    let mut avg = [0.0f64; 3];
    // SAFETY: `avg` holds 3 f64 entries as required by getloadavg.
    let n = unsafe { libc::getloadavg(avg.as_mut_ptr(), 3) };
    if n >= 1 { avg[0].max(0.0) } else { 0.0 }
}

fn read_disk_usage() -> (u8, f64) {
    for mount in ["/System/Volumes/Data", "/"] {
        let Ok(cpath) = std::ffi::CString::new(mount) else {
            continue;
        };
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: `cpath` is a valid C string and `st` is valid writable storage.
        if unsafe { libc::statvfs(cpath.as_ptr(), &mut st) } == 0 && st.f_blocks > 0 {
            let frsize = if st.f_frsize > 0 {
                st.f_frsize
            } else {
                st.f_bsize
            } as u64;
            let total = (st.f_blocks as u64).saturating_mul(frsize);
            let avail = (st.f_bavail as u64).saturating_mul(frsize);
            let used = total.saturating_sub(avail);
            let used_pct = if total > 0 {
                ((used as f64 / total as f64) * 100.0).round().clamp(0.0, 100.0) as u8
            } else {
                0
            };
            let free_gb = avail as f64 / (1000.0 * 1000.0 * 1000.0);
            return (used_pct, free_gb);
        }
    }
    (0, 0.0)
}

#[cfg(target_os = "macos")]
fn read_net_totals() -> Option<(u64, u64)> {
    let mut addrs: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: Standard POSIX getifaddrs / freeifaddrs pair.
    if unsafe { libc::getifaddrs(&mut addrs) } != 0 || addrs.is_null() {
        return None;
    }
    let mut rx = 0u64;
    let mut tx = 0u64;
    let mut cur = addrs;
    unsafe {
        while !cur.is_null() {
            let ifa = &*cur;
            if !ifa.ifa_addr.is_null()
                && !ifa.ifa_data.is_null()
                && (*ifa.ifa_addr).sa_family as i32 == libc::AF_LINK
            {
                let name = std::ffi::CStr::from_ptr(ifa.ifa_name).to_string_lossy();
                if name != "lo0" {
                    let data = &*(ifa.ifa_data as *const libc::if_data);
                    rx = rx.saturating_add(u64::from(data.ifi_ibytes));
                    tx = tx.saturating_add(u64::from(data.ifi_obytes));
                }
            }
            cur = ifa.ifa_next;
        }
        libc::freeifaddrs(addrs);
    }
    Some((rx, tx))
}

#[cfg(not(target_os = "macos"))]
fn read_net_totals() -> Option<(u64, u64)> {
    None
}

#[cfg(target_os = "macos")]
mod mach {
    const PROCESSOR_CPU_LOAD_INFO: i32 = 2;
    const HOST_VM_INFO64: i32 = 4;
    const CPU_STATE_MAX: usize = 4;

    #[repr(C)]
    #[derive(Default, Copy, Clone)]
    struct VmStatistics64 {
        free_count: u32,
        active_count: u32,
        inactive_count: u32,
        wire_count: u32,
        zero_fill_count: u64,
        reactivations: u64,
        pageins: u64,
        pageouts: u64,
        faults: u64,
        cow_faults: u64,
        lookups: u64,
        hits: u64,
        purges: u64,
        purgeable_count: u32,
        speculative_count: u32,
        decompressions: u64,
        compressions: u64,
        swapins: u64,
        swapouts: u64,
        compressor_page_count: u32,
        throttled_count: u32,
        external_page_count: u32,
        internal_page_count: u32,
        total_uncompressed_pages_in_compressor: u64,
    }

    unsafe extern "C" {
        fn mach_host_self() -> u32;
        static mach_task_self_: u32;
        fn host_processor_info(
            host: u32,
            flavor: i32,
            out_processor_count: *mut u32,
            out_processor_info: *mut *mut i32,
            out_processor_info_cnt: *mut u32,
        ) -> i32;
        fn host_statistics64(
            host: u32,
            flavor: i32,
            host_info_out: *mut i32,
            host_info_out_cnt: *mut u32,
        ) -> i32;
        fn vm_deallocate(target_task: u32, address: usize, size: usize) -> i32;
    }

    pub fn read_cpu_ticks() -> Vec<[u32; 4]> {
        let mut num_cpu: u32 = 0;
        let mut info_ptr: *mut i32 = std::ptr::null_mut();
        let mut info_cnt: u32 = 0;
        // SAFETY: Mach kernel allocates `info_ptr` of `info_cnt` i32 values, which we release via `vm_deallocate`.
        let kr = unsafe {
            host_processor_info(
                mach_host_self(),
                PROCESSOR_CPU_LOAD_INFO,
                &mut num_cpu,
                &mut info_ptr,
                &mut info_cnt,
            )
        };
        if kr != 0 || info_ptr.is_null() {
            return Vec::new();
        }
        let mut ticks = Vec::with_capacity(num_cpu as usize);
        unsafe {
            let slice = std::slice::from_raw_parts(info_ptr as *const u32, info_cnt as usize);
            for i in 0..num_cpu as usize {
                let base = i * CPU_STATE_MAX;
                if base + 3 < slice.len() {
                    ticks.push([
                        slice[base],
                        slice[base + 1],
                        slice[base + 2],
                        slice[base + 3],
                    ]);
                }
            }
            let _ = vm_deallocate(
                mach_task_self_,
                info_ptr as usize,
                (info_cnt as usize) * std::mem::size_of::<i32>(),
            );
        }
        ticks
    }

    pub fn read_vm_pages() -> Option<(u64, u64, u64, u64)> {
        let mut st = VmStatistics64::default();
        let mut count = (std::mem::size_of::<VmStatistics64>() / std::mem::size_of::<i32>()) as u32;
        // SAFETY: `st` has `count * 4` writable bytes matching `HOST_VM_INFO64_COUNT`.
        let kr = unsafe {
            host_statistics64(
                mach_host_self(),
                HOST_VM_INFO64,
                (&mut st as *mut VmStatistics64).cast::<i32>(),
                &mut count,
            )
        };
        if kr != 0 {
            return None;
        }
        let free = u64::from(st.free_count).saturating_add(u64::from(st.speculative_count));
        Some((
            u64::from(st.active_count),
            u64::from(st.wire_count),
            u64::from(st.compressor_page_count),
            free,
        ))
    }
}

#[cfg(target_os = "macos")]
fn read_mach_cpu_ticks() -> Vec<[u32; 4]> {
    mach::read_cpu_ticks()
}

#[cfg(target_os = "macos")]
fn read_mach_vm_pages() -> Option<(u64, u64, u64, u64)> {
    mach::read_vm_pages()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ioreg_gpu_stats_from_real_m3_format() {
        let sample = r#"
      "PerformanceStatistics" = {"In use system memory (driver)"=0,"Alloc system memory"=3600056320,"Tiler Utilization %"=37,"Device Utilization %"=42}
      "model" = "Apple M3"
      "gpu-core-count" = 10
"#;
        assert_eq!(parse_ioreg_gpu(sample), (Some(42), Some(10)));
    }

    #[test]
    fn computes_mem_breakdown_correctly() {
        let gib = 1024u64 * 1024 * 1024;
        let page = 16384u64;
        let (used, total, act, wir, cmp, free, pct) = compute_mem_breakdown(
            16 * gib,
            page,
            (6 * gib) / page,
            (3 * gib) / page,
            (2 * gib) / page,
            (5 * gib) / page,
        );
        assert!((total - 16.0).abs() < 0.01);
        assert!((act - 6.0).abs() < 0.01);
        assert!((wir - 3.0).abs() < 0.01);
        assert!((cmp - 2.0).abs() < 0.01);
        assert!((free - 5.0).abs() < 0.01);
        assert!((used - 11.0).abs() < 0.01);
        assert!((pct - 68.75).abs() < 0.1);
    }

    #[test]
    fn formats_known_mac_model_ids() {
        assert_eq!(format_model_label("Mac15,12", "Apple M3"), "MACBOOK AIR M3");
        assert_eq!(format_model_label("Unknown99,1", "Apple M5"), "APPLE M5");
    }
}
