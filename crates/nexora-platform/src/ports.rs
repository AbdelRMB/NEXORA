//! The TCP ports programs listen to on this computer.

use nexora_core::AppError;

/// A port listened to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Listener {
    /// The port.
    pub port: u16,
    /// The process that listens.
    pub pid: u32,
    /// Only this computer can reach it.
    pub local: bool,
}

/// Every port listened to, in order, once per process.
///
/// # Errors
///
/// `INTERNAL` if the ports cannot be listed.
pub fn listeners() -> Result<Vec<Listener>, AppError> {
    let mut all = imp::listeners()?;
    // Listened to on IPv4 and IPv6, or on several addresses: the widest one.
    all.sort_unstable();
    all.dedup_by_key(|l| (l.port, l.pid));
    Ok(all)
}

#[cfg(windows)]
mod imp {
    use std::net::{Ipv4Addr, Ipv6Addr};

    use nexora_core::AppError;
    use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
    };

    use super::Listener;

    const IPV4: u32 = 2;
    const IPV6: u32 = 23;
    /// Largest table read.
    const MAX_BYTES: u32 = 16 * 1024 * 1024;

    /// The port of a row, in network byte order in its two low bytes.
    fn port(raw: u32) -> u16 {
        u16::from_be_bytes([raw.to_le_bytes()[0], raw.to_le_bytes()[1]])
    }

    /// The rows of the table of `family`, whose rows are `R`.
    fn rows<R: Copy>(family: u32) -> Result<Vec<R>, AppError> {
        // The table grows between two calls: asked again with more room.
        let mut size = 64 * 1024_u32;
        for _ in 0..8 {
            // Of `u32`, for the alignment of the rows.
            let mut table = vec![0_u32; size.div_ceil(4) as usize];
            size = u32::try_from(table.len() * 4).unwrap_or(u32::MAX);
            // SAFETY: `table` is writable, holds `size` bytes and outlives
            // the call; `size` is a valid pointer.
            let status = unsafe {
                GetExtendedTcpTable(
                    Some(table.as_mut_ptr().cast()),
                    &raw mut size,
                    false,
                    family,
                    TCP_TABLE_OWNER_PID_LISTENER,
                    0,
                )
            };
            if status == ERROR_INSUFFICIENT_BUFFER.0 && size <= MAX_BYTES {
                size += 4096;
                continue;
            }
            if status != NO_ERROR.0 {
                return Err(AppError::internal(format!("ports not listed: {status}")));
            }
            const {
                assert!(align_of::<R>() == 4 && size_of::<R>().is_multiple_of(4));
            }
            let words = size_of::<R>() / 4;
            let count = table[0] as usize;
            return Ok(table[1..]
                .chunks_exact(words)
                .take(count)
                .map(|row| {
                    // SAFETY: `row` holds the bytes of one `R`, a structure of
                    // integers aligned as `u32`: any value is valid.
                    unsafe { row.as_ptr().cast::<R>().read() }
                })
                .collect());
        }
        Err(AppError::internal("ports not listed: the table keeps growing"))
    }

    pub(super) fn listeners() -> Result<Vec<Listener>, AppError> {
        let mut out: Vec<Listener> = rows::<MIB_TCPROW_OWNER_PID>(IPV4)?
            .iter()
            .map(|r| Listener {
                port: port(r.dwLocalPort),
                pid: r.dwOwningPid,
                local: Ipv4Addr::from(r.dwLocalAddr.to_le_bytes()).is_loopback(),
            })
            .collect();
        out.extend(rows::<MIB_TCP6ROW_OWNER_PID>(IPV6)?.iter().map(|r| Listener {
            port: port(r.dwLocalPort),
            pid: r.dwOwningPid,
            local: Ipv6Addr::from(r.ucLocalAddr).is_loopback(),
        }));
        Ok(out)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn a_port_is_read_in_network_order() {
            assert_eq!(super::port(u32::from(8080_u16.to_be())), 8080);
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use nexora_core::AppError;

    use super::Listener;

    pub(super) fn listeners() -> Result<Vec<Listener>, AppError> {
        Ok(Vec::new())
    }
}

#[cfg(all(windows, test))]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn the_ports_of_this_process_are_found() {
        let near = TcpListener::bind("127.0.0.1:0").unwrap();
        let near6 = TcpListener::bind("[::1]:0");
        let found = listeners().unwrap();
        let of = |l: &TcpListener| {
            let port = l.local_addr().unwrap().port();
            found.iter().find(|f| f.port == port).copied()
        };
        let mine = |l: &TcpListener| Listener {
            port: l.local_addr().unwrap().port(),
            pid: std::process::id(),
            local: true,
        };
        assert_eq!(of(&near), Some(mine(&near)));
        // Without IPv6 there is nothing to look for.
        if let Ok(near6) = near6 {
            assert_eq!(of(&near6), Some(mine(&near6)));
        }
    }
}
