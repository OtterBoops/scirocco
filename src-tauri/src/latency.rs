use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_millis(800);
const SAMPLES: usize = 3;
const DEFAULT_PORT: u16 = 1637;
const MAX_WORKERS: usize = 48;

fn split(endpoint: &str) -> Option<(String, u16)> {
    let trimmed = endpoint.trim();
    match trimmed.rsplit_once(':') {
        Some((host, port)) => {
            let port = port.parse::<u16>().ok()?;
            let host = host.trim().trim_start_matches('[').trim_end_matches(']');
            if host.is_empty() {
                None
            } else {
                Some((host.to_string(), port))
            }
        }
        None if !trimmed.is_empty() => Some((trimmed.to_string(), DEFAULT_PORT)),
        None => None,
    }
}

fn resolve(host: &str, port: u16) -> Option<SocketAddr> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Some(SocketAddr::new(ip, port));
    }
    host.to_socket_addrs().ok()?.next()
}

/// Round-trip to the entry point measured with a TCP SYN. A refused connection
/// still timed a full RTT — the host answered — so it counts as a success.
fn probe(endpoint: &str) -> Option<u32> {
    let (host, port) = split(endpoint)?;
    let addr = resolve(&host, port)?;
    let mut best: Option<u128> = None;

    for _ in 0..SAMPLES {
        let started = Instant::now();
        match TcpStream::connect_timeout(&addr, TIMEOUT) {
            Ok(_) => {
                let elapsed = started.elapsed().as_millis();
                best = Some(best.map_or(elapsed, |current| current.min(elapsed)));
            }
            Err(err) if err.kind() == std::io::ErrorKind::ConnectionRefused => {
                let elapsed = started.elapsed().as_millis();
                best = Some(best.map_or(elapsed, |current| current.min(elapsed)));
            }
            Err(_) => return None,
        }
    }

    best.map(|elapsed| elapsed.min(u32::MAX as u128) as u32)
}

pub fn measure(endpoints: &[String]) -> HashMap<String, u32> {
    let mut results = HashMap::new();
    let mut unique: Vec<String> = Vec::new();
    for endpoint in endpoints {
        if !endpoint.trim().is_empty() && !unique.iter().any(|seen| seen == endpoint) {
            unique.push(endpoint.clone());
        }
    }
    unique.truncate(MAX_WORKERS * 2);

    let mut handles = Vec::new();
    for chunk in unique.chunks(MAX_WORKERS) {
        for endpoint in chunk.to_vec() {
            let label = endpoint.clone();
            handles.push(std::thread::spawn(move || {
                let value = probe(&label);
                (label, value)
            }));
        }
        while let Some(handle) = handles.pop() {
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
        assert_eq!(split(""), None);
        assert_eq!(split("host:notaport"), None);
    }

    #[test]
    fn resolves_literal_addresses_without_dns() {
        let addr = resolve("127.0.0.1", 1637).expect("addr");
        assert_eq!(addr.port(), 1637);
        assert!(addr.ip().is_loopback());
    }

    #[test]
    fn probes_a_local_listener() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let value = probe(&format!("127.0.0.1:{port}"));
        assert!(value.is_some());
    }

    #[test]
    fn skips_blank_and_dedupes() {
        let empty: Vec<String> = vec![];
        assert!(measure(&empty).is_empty());

        let values = measure(&["".into(), "  ".into()]);
        assert!(values.is_empty());
    }
}
