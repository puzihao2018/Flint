//! Which processes are listening on a local TCP port.
//!
//! - macOS: `lsof`
//! - Linux: `/proc/net/tcp{,6}` matched to socket inodes under `/proc/<pid>/fd`
//! - Windows: `GetExtendedTcpTable`
//!
//! Only listeners whose owning process can be identified are returned; another
//! user's process may be invisible without elevated rights.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listener {
    pub pid: u32,
    /// Process name, or empty if it could not be read.
    pub name: String,
    /// "IPv4" or "IPv6".
    pub family: &'static str,
    /// Local address, e.g. `127.0.0.1:3000`, `[::1]:3000` or `*:3000`.
    pub address: String,
}

pub fn listeners(port: u16) -> Vec<Listener> {
    let mut found = imp::listeners(port);
    found.dedup();
    found
}

#[cfg(target_os = "macos")]
mod imp {
    use super::Listener;
    pub fn listeners(port: u16) -> Vec<Listener> {
        let Ok(out) = std::process::Command::new("/usr/sbin/lsof")
            .args(["-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN", "-Fpcnt"])
            .output()
        else {
            return Vec::new();
        };
        super::parse_lsof(&String::from_utf8_lossy(&out.stdout))
    }
}

/// Parses `lsof -F pcnt` output (one field per line, tagged by its first byte).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn parse_lsof(text: &str) -> Vec<Listener> {
    let (mut pid, mut name, mut family) = (None, String::new(), "");
    let mut result = Vec::new();
    for line in text.lines() {
        let Some(value) = line.get(1..) else {
            continue;
        };
        let value: String = value
            .chars()
            .filter(|c| !c.is_control())
            .take(120)
            .collect();
        match line.as_bytes()[0] {
            b'p' => {
                pid = value.parse::<u32>().ok();
                name.clear();
                family = "";
            }
            b'c' => name = value,
            b'f' => family = "",
            b't' => {
                family = match value.as_str() {
                    "IPv4" => "IPv4",
                    "IPv6" => "IPv6",
                    _ => "",
                }
            }
            b'n' => {
                if let Some(pid) = pid {
                    let item = Listener {
                        pid,
                        name: name.clone(),
                        family,
                        address: value,
                    };
                    if !result.contains(&item) {
                        result.push(item);
                    }
                }
            }
            _ => {}
        }
    }
    result
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use super::Listener;
    use std::{
        collections::HashMap,
        fs,
        net::{Ipv4Addr, Ipv6Addr},
    };

    pub fn listeners(port: u16) -> Vec<Listener> {
        // Socket inode -> (family, address) for every listener on the port.
        let mut sockets = HashMap::new();
        for (file, family) in [("/proc/net/tcp", "IPv4"), ("/proc/net/tcp6", "IPv6")] {
            if let Ok(table) = fs::read_to_string(file) {
                for (inode, address) in parse_proc_net_tcp(&table, port) {
                    sockets.insert(inode, (family, address));
                }
            }
        }
        if sockets.is_empty() {
            return Vec::new();
        }
        let mut result = Vec::new();
        let Ok(processes) = fs::read_dir("/proc") else {
            return result;
        };
        for process in processes.flatten() {
            let Some(pid) = process
                .file_name()
                .to_str()
                .and_then(|s| s.parse::<u32>().ok())
            else {
                continue;
            };
            let Ok(fds) = fs::read_dir(process.path().join("fd")) else {
                continue;
            };
            for fd in fds.flatten() {
                let Ok(target) = fs::read_link(fd.path()) else {
                    continue;
                };
                let Some(inode) = target
                    .to_str()
                    .and_then(|t| t.strip_prefix("socket:["))
                    .and_then(|t| t.strip_suffix(']'))
                    .and_then(|t| t.parse::<u64>().ok())
                else {
                    continue;
                };
                if let Some((family, address)) = sockets.get(&inode) {
                    let name = fs::read_to_string(process.path().join("comm"))
                        .map(|n| n.trim().to_owned())
                        .unwrap_or_default();
                    let item = Listener {
                        pid,
                        name,
                        family,
                        address: address.clone(),
                    };
                    if !result.contains(&item) {
                        result.push(item);
                    }
                }
            }
        }
        result
    }

    /// Returns (inode, display address) for LISTEN rows on `port`.
    pub(super) fn parse_proc_net_tcp(table: &str, port: u16) -> Vec<(u64, String)> {
        let mut rows = Vec::new();
        for line in table.lines().skip(1) {
            let fields: Vec<&str> = line.split_whitespace().collect();
            // sl local rem st tx:rx tr:when retrnsmt uid timeout inode
            if fields.len() < 10 || fields[3] != "0A" {
                continue;
            }
            let Some((ip, p)) = fields[1].split_once(':') else {
                continue;
            };
            if u16::from_str_radix(p, 16).ok() != Some(port) {
                continue;
            }
            let Ok(inode) = fields[9].parse::<u64>() else {
                continue;
            };
            if let Some(address) = decode_address(ip) {
                rows.push((inode, format!("{address}:{port}")));
            }
        }
        rows
    }

    /// /proc encodes addresses as 32-bit words in host (little-endian) order.
    fn decode_address(hex: &str) -> Option<String> {
        let words: Option<Vec<u32>> = (0..hex.len() / 8)
            .map(|i| u32::from_str_radix(&hex[i * 8..i * 8 + 8], 16).ok())
            .collect();
        let bytes: Vec<u8> = words?.iter().flat_map(|w| w.to_le_bytes()).collect();
        match bytes.len() {
            4 => {
                let ip = Ipv4Addr::new(bytes[0], bytes[1], bytes[2], bytes[3]);
                Some(if ip.is_unspecified() {
                    "*".into()
                } else {
                    ip.to_string()
                })
            }
            16 => {
                let ip = Ipv6Addr::from(<[u8; 16]>::try_from(bytes).ok()?);
                Some(if ip.is_unspecified() {
                    "*".into()
                } else {
                    format!("[{ip}]")
                })
            }
            _ => None,
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::Listener;
    use std::net::{Ipv4Addr, Ipv6Addr};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER, NO_ERROR},
        NetworkManagement::IpHelper::{
            GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID,
            TCP_TABLE_OWNER_PID_LISTENER,
        },
        Networking::WinSock::{AF_INET, AF_INET6},
        System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        },
    };

    /// Fetches a TCP listener table; the buffer is u64-aligned for the row structs.
    fn table(family: u16) -> Option<Vec<u64>> {
        let mut size = 0u32;
        let mut buffer: Vec<u64> = Vec::new();
        for _ in 0..4 {
            let status = unsafe {
                GetExtendedTcpTable(
                    buffer.as_mut_ptr().cast(),
                    &mut size,
                    0,
                    family as u32,
                    TCP_TABLE_OWNER_PID_LISTENER,
                    0,
                )
            };
            match status {
                NO_ERROR => return Some(buffer),
                ERROR_INSUFFICIENT_BUFFER => buffer = vec![0; (size as usize).div_ceil(8) + 1],
                _ => return None,
            }
        }
        None
    }

    /// The rows follow a u32 entry count, padded to the row alignment (4 bytes).
    unsafe fn rows<T>(buffer: &[u64]) -> &[T] {
        let base = buffer.as_ptr().cast::<u8>();
        let count = *(base as *const u32) as usize;
        std::slice::from_raw_parts(base.add(4).cast::<T>(), count)
    }

    fn port_of(raw: u32) -> u16 {
        u16::from_be((raw & 0xffff) as u16)
    }

    pub fn listeners(port: u16) -> Vec<Listener> {
        let mut result = Vec::new();
        if let Some(buffer) = table(AF_INET) {
            for row in unsafe { rows::<MIB_TCPROW_OWNER_PID>(&buffer) } {
                if port_of(row.dwLocalPort) == port {
                    let ip = Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes());
                    let host = if ip.is_unspecified() {
                        "*".into()
                    } else {
                        ip.to_string()
                    };
                    result.push(listener(row.dwOwningPid, "IPv4", format!("{host}:{port}")));
                }
            }
        }
        if let Some(buffer) = table(AF_INET6) {
            for row in unsafe { rows::<MIB_TCP6ROW_OWNER_PID>(&buffer) } {
                if port_of(row.dwLocalPort) == port {
                    let ip = Ipv6Addr::from(row.ucLocalAddr);
                    let host = if ip.is_unspecified() {
                        "*".into()
                    } else {
                        format!("[{ip}]")
                    };
                    result.push(listener(row.dwOwningPid, "IPv6", format!("{host}:{port}")));
                }
            }
        }
        result
    }

    fn listener(pid: u32, family: &'static str, address: String) -> Listener {
        Listener {
            pid,
            name: process_name(pid).unwrap_or_default(),
            family,
            address,
        }
    }

    fn process_name(pid: u32) -> Option<String> {
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut buffer = [0u16; 1024];
            let mut len = buffer.len() as u32;
            let ok = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                buffer.as_mut_ptr(),
                &mut len,
            );
            CloseHandle(process);
            if ok == 0 {
                return None;
            }
            let path = String::from_utf16_lossy(&buffer[..len as usize]);
            path.rsplit(['\\', '/']).next().map(str::to_owned)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn lsof_output_keeps_ipv4_and_ipv6_process_details() {
        let owners = parse_lsof(
            "p123\ncnode\nf12\ntIPv6\nn*:3000\np456\ncpython\nf8\ntIPv4\nn127.0.0.1:3000\n",
        );
        assert_eq!(owners.len(), 2);
        assert_eq!(
            owners[0],
            Listener {
                pid: 123,
                name: "node".into(),
                family: "IPv6",
                address: "*:3000".into()
            }
        );
        assert_eq!(owners[1].pid, 456);
        assert_eq!(owners[1].family, "IPv4");
        assert!(parse_lsof("garbage\npnot-a-pid\nn*:3000").is_empty());
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn proc_net_rows_decode_listening_addresses() {
        let table = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 0100007F:0BB8 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 111 1\n   1: 00000000:0BB8 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 222 1\n   2: 0100007F:0BB8 0100007F:D431 01 00000000:00000000 00:00000000 00000000  1000        0 333 1\n";
        assert_eq!(
            imp::parse_proc_net_tcp(table, 3000),
            vec![(111, "127.0.0.1:3000".into()), (222, "*:3000".into())]
        );
        let v6 = "header\n   0: 00000000000000000000000001000000:0BB8 00000000000000000000000000000000:0000 0A 0:0 0:0 0 0 0 444 1\n";
        assert_eq!(
            imp::parse_proc_net_tcp(v6, 3000),
            vec![(444, "[::1]:3000".into())]
        );
    }

    #[test]
    fn finds_this_process_on_ipv4_and_ipv6() {
        for address in ["127.0.0.1:0", "0.0.0.0:0", "[::1]:0", "[::]:0"] {
            let Ok(listener) = TcpListener::bind(address) else {
                continue; // IPv6 may be disabled on the host.
            };
            let port = listener.local_addr().unwrap().port();
            let found = listeners(port);
            assert!(
                found.iter().any(|l| l.pid == std::process::id()
                    && l.family
                        == if address.starts_with('[') {
                            "IPv6"
                        } else {
                            "IPv4"
                        }),
                "{address}: {found:?}"
            );
            drop(listener);
            assert!(listeners(port).is_empty(), "{address}");
        }
    }
}
