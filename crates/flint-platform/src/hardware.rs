//! What this machine can run: operating system, CPU architecture, C library,
//! GPUs and the GPU programming interfaces available. Flint uses it to pick a
//! runtime variant for a package, and shows it with `flint doctor`.
//!
//! Probing only reads system files and runs the vendor's own read-only query
//! tools (`system_profiler`, `nvidia-smi`, PowerShell's CIM query), each with a
//! short timeout. A missing tool means "not found", never an error.
use serde::Serialize;
use std::{
    io::Read,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// One graphics adapter.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gpu {
    /// nvidia, amd, intel, apple or other.
    pub vendor: String,
    pub name: String,
    /// Dedicated memory, or the shared memory an integrated GPU can use
    /// (Apple silicon), when known.
    pub vram_bytes: Option<u64>,
}

/// GPU programming interfaces this machine offers.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Accelerators {
    pub metal: bool,
    /// An NVIDIA driver new enough for CUDA 12 (525 or newer).
    pub cuda: bool,
    /// An NVIDIA driver new enough for CUDA 13 (580 or newer).
    #[serde(default)]
    pub cuda13: bool,
    pub directml: bool,
    pub vulkan: bool,
    pub rocm: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    /// macos, windows or linux.
    pub os: String,
    /// x86_64 or aarch64.
    pub arch: String,
    /// The GNU C library version on Linux, e.g. "2.39".
    pub glibc: Option<String>,
    /// The macOS version, e.g. "15.2".
    pub macos: Option<String>,
    pub memory_bytes: Option<u64>,
    pub gpus: Vec<Gpu>,
    pub accelerators: Accelerators,
    /// NVIDIA driver version, when one is installed.
    pub nvidia_driver: Option<String>,
    /// Runtime variants this machine can run, most capable first; always
    /// ends with "cpu".
    pub variants: Vec<String>,
}

/// Probe this machine. Takes up to a few seconds the first time on macOS and
/// Windows; callers should cache the result.
pub fn probe() -> Hardware {
    let mut h = Hardware {
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        ..Default::default()
    };
    imp::probe(&mut h);
    nvidia(&mut h);
    h.variants = variants(&h.accelerators);
    h
}

/// The variants an accelerator set supports, most capable first.
pub fn variants(a: &Accelerators) -> Vec<String> {
    [
        (a.cuda13, "cuda13"),
        (a.cuda, "cuda12"),
        (a.rocm, "rocm"),
        (a.metal, "metal"),
        (a.directml, "directml"),
        (a.vulkan, "vulkan"),
        (true, "cpu"),
    ]
    .into_iter()
    .filter(|(ok, _)| *ok)
    .map(|(_, v)| v.to_owned())
    .collect()
}

fn vendor_of(text: &str) -> &'static str {
    let t = text.to_ascii_lowercase();
    if t.contains("nvidia") || t.contains("0x10de") {
        "nvidia"
    } else if t.contains("amd")
        || t.contains("radeon")
        || t.contains("advanced micro")
        || t.contains("0x1002")
    {
        "amd"
    } else if t.contains("intel") || t.contains("0x8086") {
        "intel"
    } else if t.contains("apple") {
        "apple"
    } else {
        "other"
    }
}

/// Run a read-only query tool, returning its stdout if it exits successfully
/// within `timeout`.
fn query(program: &str, args: &[&str], timeout: Duration) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window flashing up from the desktop app.
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        let _ = stdout.read_to_string(&mut out);
        out
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let out = reader.join().ok()?;
                return status.success().then_some(out);
            }
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// NVIDIA GPUs and driver through nvidia-smi, which ships with the driver on
/// Linux and Windows. Replaces less precise entries found earlier.
fn nvidia(h: &mut Hardware) {
    let Some(out) = query(
        "nvidia-smi",
        &[
            "--query-gpu=name,memory.total,driver_version",
            "--format=csv,noheader,nounits",
        ],
        Duration::from_secs(5),
    ) else {
        return;
    };
    let found = parse_nvidia_smi(&out);
    if found.is_empty() {
        return;
    }
    h.gpus.retain(|g| g.vendor != "nvidia");
    for (gpu, driver) in found {
        h.gpus.push(gpu);
        h.nvidia_driver = Some(driver);
    }
    let major = h
        .nvidia_driver
        .as_deref()
        .and_then(|d| d.split('.').next()?.parse::<u32>().ok());
    h.accelerators.cuda = major.is_some_and(|m| m >= 525);
    h.accelerators.cuda13 = major.is_some_and(|m| m >= 580);
}

fn parse_nvidia_smi(out: &str) -> Vec<(Gpu, String)> {
    out.lines()
        .filter_map(|line| {
            let mut parts = line.split(',').map(str::trim);
            let name = parts.next().filter(|n| !n.is_empty())?;
            let mib = parts.next()?.parse::<u64>().ok();
            let driver = parts.next()?.to_owned();
            Some((
                Gpu {
                    vendor: "nvidia".into(),
                    name: name.into(),
                    vram_bytes: mib.map(|m| m * 1024 * 1024),
                },
                driver,
            ))
        })
        .collect()
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;

    pub fn probe(h: &mut Hardware) {
        h.memory_bytes = query("sysctl", &["-n", "hw.memsize"], Duration::from_secs(3))
            .and_then(|s| s.trim().parse().ok());
        h.macos = query("sw_vers", &["-productVersion"], Duration::from_secs(3))
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        // Every Mac that runs a supported macOS has a Metal GPU.
        h.accelerators.metal = true;
        if let Some(out) = query(
            "system_profiler",
            &["SPDisplaysDataType", "-json"],
            Duration::from_secs(10),
        ) {
            h.gpus = parse_system_profiler(&out, h.memory_bytes);
        }
    }

    pub(super) fn parse_system_profiler(out: &str, memory: Option<u64>) -> Vec<Gpu> {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(out) else {
            return Vec::new();
        };
        v["SPDisplaysDataType"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|g| {
                let name = g["sppci_model"].as_str().unwrap_or("GPU").to_owned();
                let vendor = super::vendor_of(
                    &(g["spdisplays_vendor"].as_str().unwrap_or("").to_owned() + " " + &name),
                );
                // "8 GB" style dedicated memory; Apple silicon shares RAM.
                let vram = ["spdisplays_vram", "spdisplays_vram_shared"]
                    .iter()
                    .find_map(|k| g[*k].as_str())
                    .and_then(super::parse_size)
                    .or(if vendor == "apple" { memory } else { None });
                Gpu {
                    vendor: vendor.into(),
                    name,
                    vram_bytes: vram,
                }
            })
            .collect()
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::{fs, path::Path};

    pub fn probe(h: &mut Hardware) {
        h.glibc = glibc();
        h.memory_bytes = fs::read_to_string("/proc/meminfo").ok().and_then(|m| {
            let kib = m
                .lines()
                .find(|l| l.starts_with("MemTotal:"))?
                .split_whitespace()
                .nth(1)?
                .parse::<u64>()
                .ok()?;
            Some(kib * 1024)
        });
        for entry in fs::read_dir("/sys/class/drm")
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name().to_string_lossy().into_owned();
            // card0, card1...; skip connectors such as card0-HDMI-A-1.
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }
            let device = entry.path().join("device");
            let Ok(vendor_id) = fs::read_to_string(device.join("vendor")) else {
                continue;
            };
            let vendor = vendor_of(vendor_id.trim());
            let vram = fs::read_to_string(device.join("mem_info_vram_total"))
                .ok()
                .and_then(|s| s.trim().parse().ok());
            let model = fs::read_to_string(device.join("device"))
                .map(|d| format!("{} GPU {}", vendor, d.trim()))
                .unwrap_or_else(|_| format!("{vendor} GPU"));
            h.gpus.push(Gpu {
                vendor: vendor.into(),
                name: model,
                vram_bytes: vram,
            });
        }
        h.accelerators.rocm = Path::new("/dev/kfd").exists()
            && h.gpus.iter().any(|g| g.vendor == "amd")
            && Path::new("/opt/rocm").exists();
        h.accelerators.vulkan = !h.gpus.is_empty() && has_library("libvulkan.so.1");
    }

    fn has_library(name: &str) -> bool {
        [
            "/usr/lib",
            "/usr/lib64",
            "/usr/lib/x86_64-linux-gnu",
            "/usr/lib/aarch64-linux-gnu",
            "/lib/x86_64-linux-gnu",
            "/lib/aarch64-linux-gnu",
        ]
        .iter()
        .any(|dir| Path::new(dir).join(name).exists())
    }

    #[cfg(target_env = "gnu")]
    fn glibc() -> Option<String> {
        extern "C" {
            fn gnu_get_libc_version() -> *const std::os::raw::c_char;
        }
        // SAFETY: returns a pointer to a static, NUL-terminated string.
        let version = unsafe { std::ffi::CStr::from_ptr(gnu_get_libc_version()) };
        version.to_str().ok().map(str::to_owned)
    }
    #[cfg(not(target_env = "gnu"))]
    fn glibc() -> Option<String> {
        None
    }
}

#[cfg(windows)]
mod imp {
    use super::*;

    pub fn probe(h: &mut Hardware) {
        let script = "$ErrorActionPreference='Stop';\
            $g=@(Get-CimInstance Win32_VideoController | Select-Object Name,AdapterCompatibility,AdapterRAM);\
            $m=(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory;\
            ConvertTo-Json -Compress @{gpus=$g;memory=$m}";
        if let Some(out) = query(
            "powershell.exe",
            &["-NoProfile", "-NonInteractive", "-Command", script],
            Duration::from_secs(15),
        ) {
            let (gpus, memory) = parse_cim(&out);
            h.gpus = gpus;
            h.memory_bytes = memory;
        }
        // DirectML runs on any DirectX 12 GPU on Windows 10 1903 or newer;
        // drop the software renderer from the count.
        let real = h
            .gpus
            .iter()
            .any(|g| !g.name.to_ascii_lowercase().contains("basic render"));
        h.accelerators.directml = real;
        let system = std::env::var_os("SystemRoot")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| "C:\\Windows".into());
        h.accelerators.vulkan = real && system.join("System32\\vulkan-1.dll").exists();
    }

    pub(super) fn parse_cim(out: &str) -> (Vec<Gpu>, Option<u64>) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(out) else {
            return (Vec::new(), None);
        };
        // One adapter may come back as an object rather than a list.
        let list = match &v["gpus"] {
            serde_json::Value::Array(a) => a.clone(),
            serde_json::Value::Object(_) => vec![v["gpus"].clone()],
            _ => Vec::new(),
        };
        let gpus = list
            .iter()
            .map(|g| {
                let name = g["Name"].as_str().unwrap_or("GPU").to_owned();
                let company = g["AdapterCompatibility"].as_str().unwrap_or("");
                Gpu {
                    vendor: vendor_of(&format!("{company} {name}")).into(),
                    // AdapterRAM is 32-bit and saturates at 4 GiB; nvidia-smi
                    // replaces NVIDIA entries with exact values.
                    vram_bytes: g["AdapterRAM"].as_u64().filter(|b| *b > 0),
                    name,
                }
            })
            .collect();
        (gpus, v["memory"].as_u64())
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod imp {
    pub fn probe(_: &mut super::Hardware) {}
}

/// "8 GB", "1536 MB" to bytes.
#[allow(dead_code)]
fn parse_size(text: &str) -> Option<u64> {
    let mut parts = text.split_whitespace();
    let n: f64 = parts.next()?.parse().ok()?;
    let unit = match parts.next()?.to_ascii_uppercase().as_str() {
        "TB" => 1u64 << 40,
        "GB" => 1 << 30,
        "MB" => 1 << 20,
        _ => return None,
    };
    Some((n * unit as f64) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_follow_the_accelerators() {
        assert_eq!(variants(&Accelerators::default()), ["cpu"]);
        let a = Accelerators {
            cuda: true,
            vulkan: true,
            ..Default::default()
        };
        assert_eq!(variants(&a), ["cuda12", "vulkan", "cpu"]);
        let newer = Accelerators { cuda13: true, ..a };
        assert_eq!(variants(&newer), ["cuda13", "cuda12", "vulkan", "cpu"]);
    }

    #[test]
    fn nvidia_smi_lines_parse() {
        let found = parse_nvidia_smi("NVIDIA GeForce RTX 4090, 24564, 560.35.03\nbad line\n");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0.vram_bytes, Some(24564 * 1024 * 1024));
        assert_eq!(found[0].1, "560.35.03");
    }

    #[test]
    fn sizes_and_vendors() {
        assert_eq!(parse_size("8 GB"), Some(8 << 30));
        assert_eq!(parse_size("1536 MB"), Some(1536 << 20));
        assert_eq!(parse_size("lots"), None);
        assert_eq!(vendor_of("0x10de"), "nvidia");
        assert_eq!(vendor_of("Advanced Micro Devices, Inc."), "amd");
        assert_eq!(vendor_of("Apple M4 Max"), "apple");
    }

    #[test]
    fn probing_this_machine_never_fails() {
        let h = probe();
        assert_eq!(h.os, std::env::consts::OS);
        assert_eq!(h.variants.last().map(String::as_str), Some("cpu"));
        if cfg!(target_os = "macos") {
            assert!(h.accelerators.metal);
            assert!(h.macos.is_some());
        }
        if cfg!(all(target_os = "linux", target_env = "gnu")) {
            assert!(h.glibc.is_some());
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn system_profiler_output_parses() {
        let out = r#"{"SPDisplaysDataType":[{"sppci_model":"Apple M5 Max","spdisplays_vendor":"sppci_vendor_Apple"}]}"#;
        let gpus = imp::parse_system_profiler(out, Some(128 << 30));
        assert_eq!(gpus[0].vendor, "apple");
        assert_eq!(gpus[0].vram_bytes, Some(128 << 30));
    }

    #[cfg(windows)]
    #[test]
    fn cim_output_parses() {
        let out = r#"{"gpus":{"Name":"NVIDIA GeForce RTX 3060","AdapterCompatibility":"NVIDIA","AdapterRAM":4293918720},"memory":34359738368}"#;
        let (gpus, memory) = imp::parse_cim(out);
        assert_eq!(gpus[0].vendor, "nvidia");
        assert_eq!(memory, Some(34359738368));
    }
}
