use super::*;
use std::net::{Ipv6Addr, SocketAddrV6};

pub fn ensure_port_free(port: u16) -> Result<()> {
    let owners = listener_details(port);
    if !owners.is_empty() {
        return Err(conflict_message(port, &owners));
    }
    // Probe wildcard addresses in both families, sequentially. Holding the IPv4
    // socket while binding a dual-stack IPv6 socket would conflict with ourselves.
    for address in [
        std::net::SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port)),
        std::net::SocketAddr::V6(SocketAddrV6::new(Ipv6Addr::UNSPECIFIED, port, 0, 0)),
    ] {
        match TcpListener::bind(address) {
            Ok(listener) => drop(listener),
            Err(error) if address.is_ipv6() && ipv6_unavailable(&error) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
                return Err(conflict_message(port, &listener_details(port)));
            }
            Err(error) => {
                return Err(msg!(
                    "port_check_failed",
                    port = port,
                    address = address.to_string(),
                    error = error.to_string()
                ))
            }
        }
    }
    Ok(())
}
fn ipv6_unavailable(error: &std::io::Error) -> bool {
    if matches!(
        error.kind(),
        std::io::ErrorKind::Unsupported | std::io::ErrorKind::AddrNotAvailable
    ) {
        return true;
    }
    #[cfg(unix)]
    if matches!(
        error.raw_os_error(),
        Some(libc::EAFNOSUPPORT | libc::EPROTONOSUPPORT)
    ) {
        return true;
    }
    false
}
fn conflict_message(port: u16, owners: &[String]) -> Message {
    if owners.is_empty() {
        msg!("port_in_use", port = port)
    } else {
        msg!("port_in_use_by", port = port, owners = owners.join("; "))
    }
}
/// Human-readable owners of a listening port, for conflict messages.
fn listener_details(port: u16) -> Vec<String> {
    let mut owners: Vec<String> = Vec::new();
    for l in flint_platform::ports::listeners(port) {
        // Language-neutral on purpose: it is embedded in every locale's message.
        let item = if l.name.is_empty() {
            format!("PID {} ({} {})", l.pid, l.family, l.address)
        } else {
            format!("{} (PID {}, {} {})", l.name, l.pid, l.family, l.address)
        };
        if !owners.contains(&item) {
            owners.push(item);
        }
    }
    owners.truncate(4);
    owners
}

/// Whether the service's own process tree is listening on its port, so a
/// health check is not answered by an unrelated process.
pub(super) fn owned_by(tree: &flint_platform::process::ProcessTree, port: u16) -> bool {
    flint_platform::ports::listeners(port)
        .iter()
        .any(|l| tree.contains(l.pid))
}

pub(super) fn exit_error(
    port: u16,
    exit: std::process::ExitStatus,
    ready: bool,
    log_path: &Path,
    offset: u64,
) -> Message {
    if !ready {
        // Only inspect output from this attempt, not an old failed launch.
        let collision = (|| -> std::io::Result<bool> {
            let mut file = File::open(log_path)?;
            let end = file.metadata()?.len();
            let start = if end < offset { 0 } else { offset };
            file.seek(SeekFrom::Start(start.max(end.saturating_sub(8192))))?;
            let mut output = String::new();
            file.read_to_string(&mut output)?;
            let lower = output.to_ascii_lowercase();
            Ok(output.contains("EADDRINUSE") || lower.contains("address already in use"))
        })()
        .unwrap_or(false);
        let owners = listener_details(port);
        if collision || !owners.is_empty() {
            return msg!(
                "startup_failed",
                exit = exit,
                error = conflict_message(port, &owners)
            );
        }
    }
    msg!("exited_unexpectedly", exit = exit)
}
