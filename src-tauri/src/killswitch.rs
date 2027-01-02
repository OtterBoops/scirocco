use std::net::{IpAddr, SocketAddr, ToSocketAddrs};

pub const NFT_TABLE: &str = "scirocco_lock";

pub const LAN_V4_CIDRS: [([u8; 4], u8); 6] = [
    ([10, 0, 0, 0], 8),
    ([172, 16, 0, 0], 12),
    ([192, 168, 0, 0], 16),
    ([169, 254, 0, 0], 16),
    ([224, 0, 0, 0], 4),
    ([255, 255, 255, 255], 32),
];

pub const LAN_V6_CIDRS: [([u8; 16], u8); 3] = [
    ([0xfc, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], 7),
    ([0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], 10),
    ([0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointTarget {
    pub ip: IpAddr,
    pub port: Option<u16>,
}

pub fn parse_and_resolve_endpoint(raw: &str) -> Result<Vec<EndpointTarget>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("kill switch allow_endpoint cannot be empty".into());
    }
    if trimmed.chars().any(char::is_control) {
        return Err("kill switch allow_endpoint contains invalid control characters".into());
    }

    if let Ok(sock) = trimmed.parse::<SocketAddr>() {
        return Ok(vec![EndpointTarget {
            ip: sock.ip(),
            port: Some(sock.port()),
        }]);
    }

    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        return Ok(vec![EndpointTarget { ip, port: None }]);
    }

    let valid = crate::config::validate_endpoint(trimmed)?;
    let (host, port_str) = valid
        .rsplit_once(':')
        .ok_or_else(|| "Endpoint must look like host:port".to_string())?;
    let port = port_str
        .parse::<u16>()
        .map_err(|_| "Endpoint port is not a number".to_string())?;

    let addrs = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("Could not resolve kill switch endpoint {host}: {e}"))?;

    let mut out = Vec::new();
    for addr in addrs {
        let target = EndpointTarget {
            ip: addr.ip(),
            port: Some(port),
        };
        if !out.contains(&target) {
            out.push(target);
        }
    }

    if out.is_empty() {
        return Err(format!("No addresses resolved for kill switch endpoint {host}"));
    }
    Ok(out)
}

pub fn render_nft_ruleset(endpoints: &[EndpointTarget], allow_lan: bool, iface: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!("table inet {NFT_TABLE}\n"));
    out.push_str(&format!("delete table inet {NFT_TABLE}\n"));
    out.push_str(&format!("table inet {NFT_TABLE} {{\n"));

    out.push_str("    chain output {\n");
    out.push_str("        type filter hook output priority 0; policy drop;\n");
    out.push_str("        oifname \"lo\" accept\n");
    out.push_str(&format!("        oifname \"{iface}\" accept\n"));
    out.push_str("        udp sport 68 udp dport 67 accept\n");
    out.push_str("        udp sport 546 udp dport 547 accept\n");
    if allow_lan {
        out.push_str(
            "        ip daddr { 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, 169.254.0.0/16, 224.0.0.0/4, 255.255.255.255/32 } accept\n",
        );
        out.push_str("        ip6 daddr { fc00::/7, fe80::/10, ff00::/8 } accept\n");
    }
    for ep in endpoints {
        match (ep.ip, ep.port) {
            (IpAddr::V4(v4), Some(port)) => {
                out.push_str(&format!("        ip daddr {v4} udp dport {port} accept\n"));
            }
            (IpAddr::V4(v4), None) => {
                out.push_str(&format!("        ip daddr {v4} accept\n"));
            }
            (IpAddr::V6(v6), Some(port)) => {
                out.push_str(&format!("        ip6 daddr {v6} udp dport {port} accept\n"));
            }
            (IpAddr::V6(v6), None) => {
                out.push_str(&format!("        ip6 daddr {v6} accept\n"));
            }
        }
    }
    out.push_str("    }\n");

    out.push_str("    chain input {\n");
    out.push_str("        type filter hook input priority 0; policy drop;\n");
    out.push_str("        iifname \"lo\" accept\n");
    out.push_str(&format!("        iifname \"{iface}\" accept\n"));
    out.push_str("        udp sport 67 udp dport 68 accept\n");
    out.push_str("        udp sport 547 udp dport 546 accept\n");
    if allow_lan {
        out.push_str(
            "        ip saddr { 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, 169.254.0.0/16 } accept\n",
        );
        out.push_str("        ip6 saddr { fc00::/7, fe80::/10 } accept\n");
    }
    for ep in endpoints {
        match (ep.ip, ep.port) {
            (IpAddr::V4(v4), Some(port)) => {
                out.push_str(&format!("        ip saddr {v4} udp sport {port} accept\n"));
            }
            (IpAddr::V4(v4), None) => {
                out.push_str(&format!("        ip saddr {v4} accept\n"));
            }
            (IpAddr::V6(v6), Some(port)) => {
                out.push_str(&format!("        ip6 saddr {v6} udp sport {port} accept\n"));
            }
            (IpAddr::V6(v6), None) => {
                out.push_str(&format!("        ip6 saddr {v6} accept\n"));
            }
        }
    }
    out.push_str("    }\n");

    out.push_str("}\n");
    out
}

pub fn set(enabled: bool, allow_endpoint: Option<&str>, allow_lan: bool) -> Result<(), String> {
    set_with_options(enabled, allow_endpoint, allow_lan, false)
}

pub fn set_with_options(
    enabled: bool,
    allow_endpoint: Option<&str>,
    allow_lan: bool,
    require_tunnel: bool,
) -> Result<(), String> {
    if !enabled {
        return clear();
    }

    let endpoints = match allow_endpoint.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => parse_and_resolve_endpoint(raw)?,
        None => Vec::new(),
    };

    apply_platform(&endpoints, allow_lan, require_tunnel)
}

pub fn resolve_endpoint_ip(endpoint: &str) -> Result<String, String> {
    let targets = parse_and_resolve_endpoint(endpoint)?;
    let preferred = targets
        .iter()
        .find(|t| t.ip.is_ipv4())
        .or_else(|| targets.first())
        .ok_or_else(|| format!("No addresses resolved for endpoint {endpoint}"))?;
    match (preferred.ip, preferred.port) {
        (IpAddr::V4(v4), Some(port)) => Ok(format!("{v4}:{port}")),
        (IpAddr::V6(v6), Some(port)) => Ok(format!("[{v6}]:{port}")),
        (ip, None) => Ok(ip.to_string()),
    }
}

pub fn clear() -> Result<(), String> {
    clear_platform()
}

pub fn is_active() -> bool {
    is_active_platform()
}

#[cfg(target_os = "linux")]
fn apply_platform(
    endpoints: &[EndpointTarget],
    allow_lan: bool,
    require_tunnel: bool,
) -> Result<(), String> {
    linux::apply(endpoints, allow_lan, require_tunnel)
}

#[cfg(target_os = "linux")]
fn clear_platform() -> Result<(), String> {
    linux::clear()
}

#[cfg(target_os = "linux")]
fn is_active_platform() -> bool {
    linux::is_active()
}

#[cfg(windows)]
fn apply_platform(
    endpoints: &[EndpointTarget],
    allow_lan: bool,
    require_tunnel: bool,
) -> Result<(), String> {
    win::apply(endpoints, allow_lan, require_tunnel)
}

#[cfg(windows)]
fn clear_platform() -> Result<(), String> {
    win::clear()
}

#[cfg(windows)]
fn is_active_platform() -> bool {
    win::is_active()
}

#[cfg(all(not(windows), not(target_os = "linux")))]
fn apply_platform(
    _endpoints: &[EndpointTarget],
    _allow_lan: bool,
    _require_tunnel: bool,
) -> Result<(), String> {
    Err("Kill switch is only supported on Windows and Linux.".into())
}

#[cfg(all(not(windows), not(target_os = "linux")))]
fn clear_platform() -> Result<(), String> {
    Ok(())
}

#[cfg(all(not(windows), not(target_os = "linux")))]
fn is_active_platform() -> bool {
    false
}

#[cfg(target_os = "linux")]
mod linux {
    use std::io::Write;
    use std::process::{Command, Stdio};

    use super::{render_nft_ruleset, EndpointTarget, NFT_TABLE};

    pub fn apply(
        endpoints: &[EndpointTarget],
        allow_lan: bool,
        _require_tunnel: bool,
    ) -> Result<(), String> {
        let ruleset = render_nft_ruleset(endpoints, allow_lan, crate::config::TUNNEL_NAME);
        let mut child = Command::new("nft")
            .args(["-f", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Could not start nft (install nftables): {e}"))?;

        let write_err = child
            .stdin
            .take()
            .and_then(|mut stdin| stdin.write_all(ruleset.as_bytes()).err());

        let output = child
            .wait_with_output()
            .map_err(|e| format!("Could not wait for nft: {e}"))?;

        if output.status.success() {
            if let Some(e) = write_err {
                return Err(format!("Could not send nftables ruleset: {e}"));
            }
            return Ok(());
        }

        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        Err(if detail.is_empty() {
            format!("nft exited with {}", output.status)
        } else {
            format!("Could not apply kill switch rules: {detail}")
        })
    }

    pub fn clear() -> Result<(), String> {
        let output = match Command::new("nft")
            .args(["delete", "table", "inet", NFT_TABLE])
            .output()
        {
            Ok(output) => output,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(err) => return Err(format!("Could not start nft: {err}")),
        };

        if output.status.success() {
            return Ok(());
        }

        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let lower = stderr.to_ascii_lowercase();
        if lower.contains("no such file") || lower.contains("does not exist") {
            return Ok(());
        }

        Err(if stderr.is_empty() {
            format!("nft delete exited with {}", output.status)
        } else {
            format!("Could not clear kill switch rules: {stderr}")
        })
    }

    pub fn is_active() -> bool {
        Command::new("nft")
            .args(["list", "table", "inet", NFT_TABLE])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }
}

#[cfg(windows)]
mod win {
    use std::net::IpAddr;
    use std::sync::Mutex;

    use windows_sys::core::GUID;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::NetworkManagement::IpHelper::ConvertInterfaceAliasToLuid;
    use windows_sys::Win32::NetworkManagement::Ndis::NET_LUID_LH;
    use windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::{
        FwpmEngineClose0, FwpmEngineOpen0, FwpmFilterAdd0, FwpmFilterDeleteById0,
        FwpmProviderAdd0, FwpmSubLayerAdd0, FwpmTransactionAbort0, FwpmTransactionBegin0,
        FwpmTransactionCommit0, FWPM_ACTION0, FWPM_ACTION0_0, FWPM_CONDITION_FLAGS,
        FWPM_CONDITION_IP_LOCAL_INTERFACE, FWPM_CONDITION_IP_LOCAL_PORT,
        FWPM_CONDITION_IP_PROTOCOL, FWPM_CONDITION_IP_REMOTE_ADDRESS,
        FWPM_CONDITION_IP_REMOTE_PORT, FWPM_DISPLAY_DATA0, FWPM_FILTER0,
        FWPM_FILTER_CONDITION0, FWPM_LAYER_ALE_AUTH_CONNECT_V4,
        FWPM_LAYER_ALE_AUTH_CONNECT_V6, FWPM_PROVIDER0, FWPM_SESSION0,
        FWPM_SESSION_FLAG_DYNAMIC, FWPM_SUBLAYER0, FWP_ACTION_BLOCK, FWP_ACTION_PERMIT,
        FWP_ACTION_TYPE, FWP_CONDITION_FLAG_IS_LOOPBACK, FWP_CONDITION_VALUE0,
        FWP_CONDITION_VALUE0_0, FWP_MATCH_EQUAL, FWP_MATCH_FLAGS_ALL_SET, FWP_UINT16,
        FWP_UINT32, FWP_UINT64, FWP_UINT8, FWP_V4_ADDR_AND_MASK, FWP_V4_ADDR_MASK,
        FWP_V6_ADDR_AND_MASK, FWP_V6_ADDR_MASK, FWP_VALUE0, FWP_VALUE0_0,
    };
    use windows_sys::Win32::System::Rpc::RPC_C_AUTHN_DEFAULT;

    use super::{EndpointTarget, LAN_V4_CIDRS, LAN_V6_CIDRS};

    const ERROR_SUCCESS: u32 = 0;
    const FWP_E_ALREADY_EXISTS: u32 = 0x8032_0009;
    const IPPROTO_UDP: u8 = 17;
    const WEIGHT_BLOCK: u8 = 1;
    const WEIGHT_PERMIT: u8 = 10;

    const PROVIDER_KEY: GUID = GUID::from_u128(0x9f2e_7a41_3c8b_4d12_8e5a_1b6c_4d9e_2f01);
    const SUBLAYER_KEY: GUID = GUID::from_u128(0x9f2e_7a41_3c8b_4d12_8e5a_1b6c_4d9e_2f02);

    struct WfpSession {
        engine: HANDLE,
        filter_ids: Vec<u64>,
    }

    // SAFETY: WFP engine handles are thread-safe kernel handles serialized behind WFP_SESSION.
    unsafe impl Send for WfpSession {}

    impl Drop for WfpSession {
        fn drop(&mut self) {
            if !self.engine.is_null() {
                unsafe {
                    FwpmEngineClose0(self.engine);
                }
                self.engine = std::ptr::null_mut();
            }
        }
    }

    static WFP_SESSION: Mutex<Option<WfpSession>> = Mutex::new(None);

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn prefix_to_v4_mask(prefix: u8) -> u32 {
        if prefix == 0 {
            0
        } else if prefix >= 32 {
            u32::MAX
        } else {
            u32::MAX << (32 - prefix)
        }
    }

    fn wireguard_luid(alias: &str) -> Option<u64> {
        let wide_alias = wide(alias);
        let mut luid = NET_LUID_LH::default();
        let status = unsafe { ConvertInterfaceAliasToLuid(wide_alias.as_ptr(), &mut luid) };
        if status == ERROR_SUCCESS {
            Some(unsafe { luid.Value })
        } else {
            None
        }
    }

    unsafe fn add_filter(
        engine: HANDLE,
        layer: GUID,
        action_type: FWP_ACTION_TYPE,
        weight_val: u8,
        name: &str,
        conditions: &mut [FWPM_FILTER_CONDITION0],
    ) -> Result<u64, String> {
        let mut wide_name = wide(name);
        let mut provider_key = PROVIDER_KEY;
        let filter = FWPM_FILTER0 {
            displayData: FWPM_DISPLAY_DATA0 {
                name: wide_name.as_mut_ptr(),
                description: std::ptr::null_mut(),
            },
            providerKey: &mut provider_key,
            layerKey: layer,
            subLayerKey: SUBLAYER_KEY,
            weight: FWP_VALUE0 {
                r#type: FWP_UINT8,
                Anonymous: FWP_VALUE0_0 { uint8: weight_val },
            },
            numFilterConditions: conditions.len() as u32,
            filterCondition: if conditions.is_empty() {
                std::ptr::null_mut()
            } else {
                conditions.as_mut_ptr()
            },
            action: FWPM_ACTION0 {
                r#type: action_type,
                Anonymous: FWPM_ACTION0_0::default(),
            },
            ..Default::default()
        };

        let mut id: u64 = 0;
        let status = FwpmFilterAdd0(engine, &filter, std::ptr::null_mut(), &mut id);
        if status != ERROR_SUCCESS {
            return Err(format!("FwpmFilterAdd0 ({name}) failed with 0x{status:08x}"));
        }
        Ok(id)
    }

    unsafe fn install_provider_and_sublayer(engine: HANDLE) -> Result<(), String> {
        let mut provider_name = wide("Scirocco Kill Switch");
        let provider = FWPM_PROVIDER0 {
            providerKey: PROVIDER_KEY,
            displayData: FWPM_DISPLAY_DATA0 {
                name: provider_name.as_mut_ptr(),
                description: std::ptr::null_mut(),
            },
            ..Default::default()
        };
        let status = FwpmProviderAdd0(engine, &provider, std::ptr::null_mut());
        if status != ERROR_SUCCESS && status != FWP_E_ALREADY_EXISTS {
            return Err(format!("FwpmProviderAdd0 failed with 0x{status:08x}"));
        }

        let mut sublayer_name = wide("Scirocco Kill Switch Sublayer");
        let mut provider_key = PROVIDER_KEY;
        let sublayer = FWPM_SUBLAYER0 {
            subLayerKey: SUBLAYER_KEY,
            displayData: FWPM_DISPLAY_DATA0 {
                name: sublayer_name.as_mut_ptr(),
                description: std::ptr::null_mut(),
            },
            providerKey: &mut provider_key,
            weight: u16::MAX,
            ..Default::default()
        };
        let status = FwpmSubLayerAdd0(engine, &sublayer, std::ptr::null_mut());
        if status != ERROR_SUCCESS && status != FWP_E_ALREADY_EXISTS {
            return Err(format!("FwpmSubLayerAdd0 failed with 0x{status:08x}"));
        }

        Ok(())
    }

    fn wireguard_luid_with_retry(alias: &str, require_tunnel: bool) -> Result<Option<u64>, String> {
        if let Some(luid) = wireguard_luid(alias) {
            return Ok(Some(luid));
        }
        if !require_tunnel {
            return Ok(None);
        }
        for _ in 0..15 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if let Some(luid) = wireguard_luid(alias) {
                return Ok(Some(luid));
            }
        }
        Err(format!(
            "Could not resolve WireGuard interface LUID for '{alias}' to permit tunnel traffic"
        ))
    }

    unsafe fn install_filters(
        engine: HANDLE,
        endpoints: &[EndpointTarget],
        allow_lan: bool,
        require_tunnel: bool,
    ) -> Result<Vec<u64>, String> {
        let mut ids = Vec::new();

        // 1. Default block all outbound IPv4 and IPv6
        ids.push(add_filter(
            engine,
            FWPM_LAYER_ALE_AUTH_CONNECT_V4,
            FWP_ACTION_BLOCK,
            WEIGHT_BLOCK,
            "Scirocco block outbound v4",
            &mut [],
        )?);
        ids.push(add_filter(
            engine,
            FWPM_LAYER_ALE_AUTH_CONNECT_V6,
            FWP_ACTION_BLOCK,
            WEIGHT_BLOCK,
            "Scirocco block outbound v6",
            &mut [],
        )?);

        // 2. Permit loopback on IPv4 and IPv6
        let mut loopback_cond = [FWPM_FILTER_CONDITION0 {
            fieldKey: FWPM_CONDITION_FLAGS,
            matchType: FWP_MATCH_FLAGS_ALL_SET,
            conditionValue: FWP_CONDITION_VALUE0 {
                r#type: FWP_UINT32,
                Anonymous: FWP_CONDITION_VALUE0_0 {
                    uint32: FWP_CONDITION_FLAG_IS_LOOPBACK,
                },
            },
        }];
        ids.push(add_filter(
            engine,
            FWPM_LAYER_ALE_AUTH_CONNECT_V4,
            FWP_ACTION_PERMIT,
            WEIGHT_PERMIT,
            "Scirocco permit loopback v4",
            &mut loopback_cond,
        )?);
        ids.push(add_filter(
            engine,
            FWPM_LAYER_ALE_AUTH_CONNECT_V6,
            FWP_ACTION_PERMIT,
            WEIGHT_PERMIT,
            "Scirocco permit loopback v6",
            &mut loopback_cond,
        )?);

        // 3. Permit DHCPv4 (UDP 68 -> 67) and DHCPv6 (UDP 546 -> 547)
        let mut dhcp4_cond = [
            FWPM_FILTER_CONDITION0 {
                fieldKey: FWPM_CONDITION_IP_PROTOCOL,
                matchType: FWP_MATCH_EQUAL,
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: FWP_UINT8,
                    Anonymous: FWP_CONDITION_VALUE0_0 { uint8: IPPROTO_UDP },
                },
            },
            FWPM_FILTER_CONDITION0 {
                fieldKey: FWPM_CONDITION_IP_LOCAL_PORT,
                matchType: FWP_MATCH_EQUAL,
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: FWP_UINT16,
                    Anonymous: FWP_CONDITION_VALUE0_0 { uint16: 68 },
                },
            },
            FWPM_FILTER_CONDITION0 {
                fieldKey: FWPM_CONDITION_IP_REMOTE_PORT,
                matchType: FWP_MATCH_EQUAL,
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: FWP_UINT16,
                    Anonymous: FWP_CONDITION_VALUE0_0 { uint16: 67 },
                },
            },
        ];
        ids.push(add_filter(
            engine,
            FWPM_LAYER_ALE_AUTH_CONNECT_V4,
            FWP_ACTION_PERMIT,
            WEIGHT_PERMIT,
            "Scirocco permit DHCPv4",
            &mut dhcp4_cond,
        )?);

        let mut dhcp6_cond = [
            FWPM_FILTER_CONDITION0 {
                fieldKey: FWPM_CONDITION_IP_PROTOCOL,
                matchType: FWP_MATCH_EQUAL,
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: FWP_UINT8,
                    Anonymous: FWP_CONDITION_VALUE0_0 { uint8: IPPROTO_UDP },
                },
            },
            FWPM_FILTER_CONDITION0 {
                fieldKey: FWPM_CONDITION_IP_LOCAL_PORT,
                matchType: FWP_MATCH_EQUAL,
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: FWP_UINT16,
                    Anonymous: FWP_CONDITION_VALUE0_0 { uint16: 546 },
                },
            },
            FWPM_FILTER_CONDITION0 {
                fieldKey: FWPM_CONDITION_IP_REMOTE_PORT,
                matchType: FWP_MATCH_EQUAL,
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: FWP_UINT16,
                    Anonymous: FWP_CONDITION_VALUE0_0 { uint16: 547 },
                },
            },
        ];
        ids.push(add_filter(
            engine,
            FWPM_LAYER_ALE_AUTH_CONNECT_V6,
            FWP_ACTION_PERMIT,
            WEIGHT_PERMIT,
            "Scirocco permit DHCPv6",
            &mut dhcp6_cond,
        )?);

        // 4. Permit traffic on the WireGuard tunnel interface if present (required once tunnel is up)
        if let Some(mut luid) = wireguard_luid_with_retry(crate::config::TUNNEL_NAME, require_tunnel)?
        {
            let mut iface_cond = [FWPM_FILTER_CONDITION0 {
                fieldKey: FWPM_CONDITION_IP_LOCAL_INTERFACE,
                matchType: FWP_MATCH_EQUAL,
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: FWP_UINT64,
                    Anonymous: FWP_CONDITION_VALUE0_0 { uint64: &mut luid },
                },
            }];
            ids.push(add_filter(
                engine,
                FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                FWP_ACTION_PERMIT,
                WEIGHT_PERMIT,
                "Scirocco permit WireGuard v4",
                &mut iface_cond,
            )?);
            ids.push(add_filter(
                engine,
                FWPM_LAYER_ALE_AUTH_CONNECT_V6,
                FWP_ACTION_PERMIT,
                WEIGHT_PERMIT,
                "Scirocco permit WireGuard v6",
                &mut iface_cond,
            )?);
        }

        // 5. Permit optional LAN ranges
        if allow_lan {
            for (octets, prefix) in LAN_V4_CIDRS {
                let mut addr_mask = FWP_V4_ADDR_AND_MASK {
                    addr: u32::from_be_bytes(octets),
                    mask: prefix_to_v4_mask(prefix),
                };
                let mut cond = [FWPM_FILTER_CONDITION0 {
                    fieldKey: FWPM_CONDITION_IP_REMOTE_ADDRESS,
                    matchType: FWP_MATCH_EQUAL,
                    conditionValue: FWP_CONDITION_VALUE0 {
                        r#type: FWP_V4_ADDR_MASK,
                        Anonymous: FWP_CONDITION_VALUE0_0 {
                            v4AddrMask: &mut addr_mask,
                        },
                    },
                }];
                ids.push(add_filter(
                    engine,
                    FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                    FWP_ACTION_PERMIT,
                    WEIGHT_PERMIT,
                    "Scirocco permit LAN v4",
                    &mut cond,
                )?);
            }

            for (octets, prefix) in LAN_V6_CIDRS {
                let mut addr_mask = FWP_V6_ADDR_AND_MASK {
                    addr: octets,
                    prefixLength: prefix,
                };
                let mut cond = [FWPM_FILTER_CONDITION0 {
                    fieldKey: FWPM_CONDITION_IP_REMOTE_ADDRESS,
                    matchType: FWP_MATCH_EQUAL,
                    conditionValue: FWP_CONDITION_VALUE0 {
                        r#type: FWP_V6_ADDR_MASK,
                        Anonymous: FWP_CONDITION_VALUE0_0 {
                            v6AddrMask: &mut addr_mask,
                        },
                    },
                }];
                ids.push(add_filter(
                    engine,
                    FWPM_LAYER_ALE_AUTH_CONNECT_V6,
                    FWP_ACTION_PERMIT,
                    WEIGHT_PERMIT,
                    "Scirocco permit LAN v6",
                    &mut cond,
                )?);
            }
        }

        // 6. Permit active WireGuard entry endpoint(s)
        for ep in endpoints {
            match ep.ip {
                IpAddr::V4(v4) => {
                    let mut addr_mask = FWP_V4_ADDR_AND_MASK {
                        addr: u32::from_be_bytes(v4.octets()),
                        mask: u32::MAX,
                    };
                    let mut conds = vec![
                        FWPM_FILTER_CONDITION0 {
                            fieldKey: FWPM_CONDITION_IP_REMOTE_ADDRESS,
                            matchType: FWP_MATCH_EQUAL,
                            conditionValue: FWP_CONDITION_VALUE0 {
                                r#type: FWP_V4_ADDR_MASK,
                                Anonymous: FWP_CONDITION_VALUE0_0 {
                                    v4AddrMask: &mut addr_mask,
                                },
                            },
                        },
                        FWPM_FILTER_CONDITION0 {
                            fieldKey: FWPM_CONDITION_IP_PROTOCOL,
                            matchType: FWP_MATCH_EQUAL,
                            conditionValue: FWP_CONDITION_VALUE0 {
                                r#type: FWP_UINT8,
                                Anonymous: FWP_CONDITION_VALUE0_0 { uint8: IPPROTO_UDP },
                            },
                        },
                    ];
                    if let Some(port) = ep.port {
                        conds.push(FWPM_FILTER_CONDITION0 {
                            fieldKey: FWPM_CONDITION_IP_REMOTE_PORT,
                            matchType: FWP_MATCH_EQUAL,
                            conditionValue: FWP_CONDITION_VALUE0 {
                                r#type: FWP_UINT16,
                                Anonymous: FWP_CONDITION_VALUE0_0 { uint16: port },
                            },
                        });
                    }
                    ids.push(add_filter(
                        engine,
                        FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                        FWP_ACTION_PERMIT,
                        WEIGHT_PERMIT,
                        "Scirocco permit endpoint v4",
                        &mut conds,
                    )?);
                }
                IpAddr::V6(v6) => {
                    let mut addr_mask = FWP_V6_ADDR_AND_MASK {
                        addr: v6.octets(),
                        prefixLength: 128,
                    };
                    let mut conds = vec![
                        FWPM_FILTER_CONDITION0 {
                            fieldKey: FWPM_CONDITION_IP_REMOTE_ADDRESS,
                            matchType: FWP_MATCH_EQUAL,
                            conditionValue: FWP_CONDITION_VALUE0 {
                                r#type: FWP_V6_ADDR_MASK,
                                Anonymous: FWP_CONDITION_VALUE0_0 {
                                    v6AddrMask: &mut addr_mask,
                                },
                            },
                        },
                        FWPM_FILTER_CONDITION0 {
                            fieldKey: FWPM_CONDITION_IP_PROTOCOL,
                            matchType: FWP_MATCH_EQUAL,
                            conditionValue: FWP_CONDITION_VALUE0 {
                                r#type: FWP_UINT8,
                                Anonymous: FWP_CONDITION_VALUE0_0 { uint8: IPPROTO_UDP },
                            },
                        },
                    ];
                    if let Some(port) = ep.port {
                        conds.push(FWPM_FILTER_CONDITION0 {
                            fieldKey: FWPM_CONDITION_IP_REMOTE_PORT,
                            matchType: FWP_MATCH_EQUAL,
                            conditionValue: FWP_CONDITION_VALUE0 {
                                r#type: FWP_UINT16,
                                Anonymous: FWP_CONDITION_VALUE0_0 { uint16: port },
                            },
                        });
                    }
                    ids.push(add_filter(
                        engine,
                        FWPM_LAYER_ALE_AUTH_CONNECT_V6,
                        FWP_ACTION_PERMIT,
                        WEIGHT_PERMIT,
                        "Scirocco permit endpoint v6",
                        &mut conds,
                    )?);
                }
            }
        }

        Ok(ids)
    }

    pub fn apply(
        endpoints: &[EndpointTarget],
        allow_lan: bool,
        require_tunnel: bool,
    ) -> Result<(), String> {
        let mut guard = WFP_SESSION.lock().unwrap_or_else(|e| e.into_inner());
        let freshly_opened = guard.is_none();

        let engine = if let Some(existing) = guard.as_ref() {
            existing.engine
        } else {
            let mut session_name = wide("Scirocco Kill Switch Session");
            let session = FWPM_SESSION0 {
                displayData: FWPM_DISPLAY_DATA0 {
                    name: session_name.as_mut_ptr(),
                    description: std::ptr::null_mut(),
                },
                flags: FWPM_SESSION_FLAG_DYNAMIC,
                ..Default::default()
            };
            let mut handle: HANDLE = std::ptr::null_mut();
            let status = unsafe {
                FwpmEngineOpen0(
                    std::ptr::null(),
                    RPC_C_AUTHN_DEFAULT as u32,
                    std::ptr::null(),
                    &session,
                    &mut handle,
                )
            };
            if status != ERROR_SUCCESS {
                return Err(format!("FwpmEngineOpen0 failed with 0x{status:08x}"));
            }
            handle
        };

        let begin = unsafe { FwpmTransactionBegin0(engine, 0) };
        if begin != ERROR_SUCCESS {
            if freshly_opened {
                unsafe {
                    FwpmEngineClose0(engine);
                }
            }
            return Err(format!("FwpmTransactionBegin0 failed with 0x{begin:08x}"));
        }

        let old_ids: Vec<u64> = guard
            .as_ref()
            .map(|session| session.filter_ids.clone())
            .unwrap_or_default();

        let result: Result<Vec<u64>, String> = (|| unsafe {
            if freshly_opened {
                install_provider_and_sublayer(engine)?;
            }
            for id in old_ids {
                let _ = FwpmFilterDeleteById0(engine, id);
            }
            install_filters(engine, endpoints, allow_lan, require_tunnel)
        })();

        match result {
            Ok(new_ids) => {
                let commit = unsafe { FwpmTransactionCommit0(engine) };
                if commit != ERROR_SUCCESS {
                    unsafe {
                        FwpmTransactionAbort0(engine);
                        if freshly_opened {
                            FwpmEngineClose0(engine);
                        }
                    }
                    return Err(format!("FwpmTransactionCommit0 failed with 0x{commit:08x}"));
                }
                if let Some(existing) = guard.as_mut() {
                    existing.filter_ids = new_ids;
                } else {
                    *guard = Some(WfpSession {
                        engine,
                        filter_ids: new_ids,
                    });
                }
                Ok(())
            }
            Err(err) => {
                unsafe {
                    FwpmTransactionAbort0(engine);
                    if freshly_opened {
                        FwpmEngineClose0(engine);
                    }
                }
                Err(err)
            }
        }
    }

    pub fn clear() -> Result<(), String> {
        let mut guard = WFP_SESSION.lock().unwrap_or_else(|e| e.into_inner());
        *guard = None;
        Ok(())
    }

    pub fn is_active() -> bool {
        WFP_SESSION
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, Ipv6Addr};

    #[test]
    fn parses_ipv4_ipv6_and_port_endpoints() {
        let v4_port = parse_and_resolve_endpoint("198.44.159.133:1637").expect("v4:port");
        assert_eq!(
            v4_port,
            vec![EndpointTarget {
                ip: IpAddr::V4(Ipv4Addr::new(198, 44, 159, 133)),
                port: Some(1637),
            }]
        );

        let v4_bare = parse_and_resolve_endpoint("198.44.159.133").expect("v4");
        assert_eq!(
            v4_bare,
            vec![EndpointTarget {
                ip: IpAddr::V4(Ipv4Addr::new(198, 44, 159, 133)),
                port: None,
            }]
        );

        let v6_port = parse_and_resolve_endpoint("[2001:db8::1]:443").expect("v6:port");
        assert_eq!(
            v6_port,
            vec![EndpointTarget {
                ip: IpAddr::V6("2001:db8::1".parse::<Ipv6Addr>().unwrap()),
                port: Some(443),
            }]
        );

        assert!(parse_and_resolve_endpoint("").is_err());
        assert!(parse_and_resolve_endpoint("1.2.3.4:1637\nflush ruleset").is_err());
    }

    #[test]
    fn renders_nftables_ruleset_atomically_with_and_without_lan() {
        let endpoints = vec![EndpointTarget {
            ip: IpAddr::V4(Ipv4Addr::new(185, 156, 175, 66)),
            port: Some(1637),
        }];

        let with_lan = render_nft_ruleset(&endpoints, true, "scirocco");
        assert!(with_lan.starts_with("table inet scirocco_lock\ndelete table inet scirocco_lock\n"));
        assert!(with_lan.contains("oifname \"lo\" accept"));
        assert!(with_lan.contains("oifname \"scirocco\" accept"));
        assert!(with_lan.contains("udp sport 68 udp dport 67 accept"));
        assert!(with_lan.contains("udp sport 546 udp dport 547 accept"));
        assert!(with_lan.contains("192.168.0.0/16"));
        assert!(with_lan.contains("fe80::/10"));
        assert!(with_lan.contains("ip daddr 185.156.175.66 udp dport 1637 accept"));
        assert!(with_lan.contains("ip saddr 185.156.175.66 udp sport 1637 accept"));

        let without_lan = render_nft_ruleset(&endpoints, false, "scirocco");
        assert!(!without_lan.contains("192.168.0.0/16"));
        assert!(!without_lan.contains("fe80::/10"));
        assert!(without_lan.contains("ip daddr 185.156.175.66 udp dport 1637 accept"));
    }

    #[test]
    fn renders_locked_ruleset_with_no_endpoint() {
        let locked = render_nft_ruleset(&[], false, "scirocco");
        assert!(locked.contains("policy drop;"));
        assert!(locked.contains("oifname \"lo\" accept"));
        assert!(locked.contains("oifname \"scirocco\" accept"));
        assert!(!locked.contains("ip daddr "));
    }
}
