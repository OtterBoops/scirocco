use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};
use std::time::Duration;

const TIMEOUT_MS: u32 = 1200;
const SAMPLES: usize = 2;
const DEFAULT_PORT: u16 = 1637;
const MAX_WORKERS: usize = 6;
const MAX_ENDPOINTS: usize = 128;

fn split(endpoint: &str) -> Option<(String, u16)> {
    let trimmed = endpoint.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(after_open) = trimmed.strip_prefix('[') {
        let (host, rest) = after_open.split_once(']')?;
        let host = host.trim();
        if host.is_empty() {
            return None;
        }
        let port = if rest.is_empty() {
            DEFAULT_PORT
        } else {
            let port_str = rest.strip_prefix(':')?;
            let port = port_str.parse::<u16>().ok()?;
            if port == 0 {
                return None;
            }
            port
        };
        return Some((host.to_string(), port));
    }

    if trimmed.contains('[') || trimmed.contains(']') {
        return None;
    }

    if trimmed.matches(':').count() > 1 {
        return Some((trimmed.to_string(), DEFAULT_PORT));
    }

    match trimmed.rsplit_once(':') {
        Some((host, port)) => {
            let port = port.parse::<u16>().ok()?;
            if port == 0 {
                return None;
            }
            let host = host.trim();
            if host.is_empty() {
                None
            } else {
                Some((host.to_string(), port))
            }
        }
        None => Some((trimmed.to_string(), DEFAULT_PORT)),
    }
}

fn resolve_v4(host: &str) -> Option<Ipv4Addr> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => Some(v4),
            IpAddr::V6(_) => None,
        };
    }
    (host, 0)
        .to_socket_addrs()
        .ok()?
        .find_map(|addr| match addr.ip() {
            IpAddr::V4(v4) => Some(v4),
            IpAddr::V6(_) => None,
        })
}

#[cfg(windows)]
fn echo(addr: Ipv4Addr, timeout_ms: u32) -> Option<u32> {
    use std::ffi::c_void;
    use std::mem::size_of;

    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY,
    };

    const PAYLOAD: [u8; 32] = [0u8; 32];
    const REPLY_BYTES: usize = size_of::<ICMP_ECHO_REPLY>() + PAYLOAD.len() + 64;

    #[repr(C, align(8))]
    struct Reply([u8; REPLY_BYTES]);

    unsafe {
        let handle = IcmpCreateFile();
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return None;
        }

        let destination = u32::from_ne_bytes(addr.octets());
        let mut reply = Reply([0u8; REPLY_BYTES]);
        let replies = IcmpSendEcho(
            handle,
            destination,
            PAYLOAD.as_ptr() as *const c_void,
            PAYLOAD.len() as u16,
            std::ptr::null(),
            reply.0.as_mut_ptr() as *mut c_void,
            REPLY_BYTES as u32,
            timeout_ms,
        );
        IcmpCloseHandle(handle);

        if replies == 0 {
            return None;
        }

        let echo = &*(reply.0.as_ptr() as *const ICMP_ECHO_REPLY);
        if echo.Status != 0 {
            return None;
        }
        Some(echo.RoundTripTime)
    }
}

#[cfg(not(windows))]
fn echo(addr: Ipv4Addr, timeout_ms: u32) -> Option<u32> {
    let seconds = ((timeout_ms as f64) / 1000.0).ceil().max(1.0) as u64;
    let output = std::process::Command::new("ping")
        .args(["-c", "1", "-W", &seconds.to_string(), &addr.to_string()])
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let marker = text.find("time=")?;
    let rest = &text[marker + 5..];
    let value = rest.split_whitespace().next()?.trim_end_matches("ms");
    value.parse::<f64>().ok().map(|ms| ms.round() as u32)
}

fn probe(endpoint: &str) -> Option<u32> {
    let (host, _port) = split(endpoint)?;
    let addr = resolve_v4(&host)?;

    let mut best: Option<u32> = None;
    for _ in 0..SAMPLES {
        if let Some(ms) = echo(addr, TIMEOUT_MS) {
            best = Some(best.map_or(ms, |current| current.min(ms)));
        }
    }
    best
}

pub fn measure(endpoints: &[String]) -> HashMap<String, u32> {
    let mut results = HashMap::new();
    let mut seen = HashSet::new();
    let mut unique: Vec<String> = Vec::new();
    for endpoint in endpoints {
        if !endpoint.trim().is_empty() && seen.insert(endpoint.as_str()) {
            unique.push(endpoint.clone());
        }
    }
    unique.truncate(MAX_ENDPOINTS);

    for (index, chunk) in unique.chunks(MAX_WORKERS).enumerate() {
        if index > 0 {
            std::thread::sleep(Duration::from_millis(30));
        }
        let mut handles = Vec::new();
        for endpoint in chunk.iter().cloned() {
            handles.push(std::thread::spawn(move || {
                let value = probe(&endpoint);
                (endpoint, value)
            }));
        }
        for handle in handles {
            if let Ok((label, Some(ms))) = handle.join() {
                results.insert(label, ms);
            }
        }
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_host_and_port() {
        assert_eq!(split("1.2.3.4:1637"), Some(("1.2.3.4".into(), 1637)));
        assert_eq!(split("ch3.vpn.airdns.org:1637"), Some(("ch3.vpn.airdns.org".into(), 1637)));
        assert_eq!(split("1.2.3.4"), Some(("1.2.3.4".into(), DEFAULT_PORT)));
        assert_eq!(split("[::1]:443"), Some(("::1".into(), 443)));
        assert_eq!(split("[::1]"), Some(("::1".into(), DEFAULT_PORT)));
        assert_eq!(split("::1"), Some(("::1".into(), DEFAULT_PORT)));
        assert_eq!(split("2001:db8::1"), Some(("2001:db8::1".into(), DEFAULT_PORT)));
        assert_eq!(split("[2001:db8::1]:443"), Some(("2001:db8::1".into(), 443)));
        assert_eq!(split(""), None);
        assert_eq!(split("   "), None);
        assert_eq!(split(":1637"), None);
        assert_eq!(split("[]:1637"), None);
        assert_eq!(split("[1.2.3.4:1637"), None);
        assert_eq!(split("1.2.3.4]:1637"), None);
        assert_eq!(split("[::1]extra"), None);
        assert_eq!(split("1.2.3.4:0"), None);
        assert_eq!(split("[::1]:0"), None);
        assert_eq!(split("host:notaport"), None);
    }

    #[test]
    fn resolves_literal_ipv4_without_dns() {
        assert_eq!(resolve_v4("127.0.0.1"), Some(Ipv4Addr::new(127, 0, 0, 1)));
        assert_eq!(resolve_v4("185.156.175.66"), Some(Ipv4Addr::new(185, 156, 175, 66)));
        assert_eq!(resolve_v4("::1"), None);
    }

    #[test]
    fn resolves_hostname_via_tuple() {
        assert_eq!(resolve_v4("localhost"), Some(Ipv4Addr::new(127, 0, 0, 1)));
    }

    #[test]
    fn pings_loopback_over_icmp() {
        let value = probe("127.0.0.1:1637").expect("loopback should answer ICMP");
        assert!(value < 100, "loopback RTT was {value} ms");
    }

    #[test]
    fn skips_blank_endpoints() {
        let empty: Vec<String> = vec![];
        assert!(measure(&empty).is_empty());
        assert!(measure(&["".into(), "   ".into()]).is_empty());
    }

    #[test]
    fn dedupes_repeated_endpoints() {
        let values = measure(&["127.0.0.1:1637".into(), "127.0.0.1:1637".into()]);
        assert_eq!(values.len(), 1);
    }
}
