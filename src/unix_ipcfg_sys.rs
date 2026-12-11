use std::process::Command;

#[cfg(target_os = "linux")]
use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::fs;

#[derive(Debug, Clone, Default)]
pub struct NetInterface {
    pub name: String,
    pub status: String,
    pub ipv4: Vec<(String, u8)>,
    pub ipv6: Vec<String>,
    pub gateway: Option<String>,
    pub dns: Vec<String>,
    pub mac: Option<String>,
    pub mtu: Option<u32>,
    pub description: Option<String>,
    pub is_loopback: bool,
    pub is_virtual: bool,
}

impl NetInterface {
    pub fn is_up(&self) -> bool {
        self.status.eq_ignore_ascii_case("UP")
    }

    pub fn is_primary(&self) -> bool {
        self.is_up() && !self.is_loopback && !self.is_virtual && (!self.ipv4.is_empty() || !self.ipv6.is_empty())
    }
}

pub fn prefix_to_netmask(prefix: u8) -> String {
    let bits: u32 = if prefix == 0 {
        0
    } else if prefix >= 32 {
        u32::MAX
    } else {
        !0u32 << (32 - prefix)
    };
    let octets = bits.to_be_bytes();
    format!("{}.{}.{}.{}", octets[0], octets[1], octets[2], octets[3])
}

#[cfg(any(unix, test))]
fn is_virtual_iface_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("docker")
        || lower.starts_with("veth")
        || lower.starts_with("br-")
        || lower.starts_with("virbr")
        || lower.starts_with("podman")
        || lower.starts_with("cni")
        || lower.starts_with("flannel")
        || lower.starts_with("utun")
        || lower.starts_with("awdl")
        || lower.starts_with("llw")
        || lower.starts_with("bridge")
}

#[cfg(target_os = "linux")]
pub fn collect_interfaces() -> Result<Vec<NetInterface>, String> {
    let link_out = Command::new("ip")
        .args(["-o", "link", "show"])
        .output()
        .map_err(|e| format!("failed to run 'ip link': {e}"))?;
    let addr_out = Command::new("ip")
        .args(["-o", "addr", "show"])
        .output()
        .map_err(|e| format!("failed to run 'ip addr': {e}"))?;

    let mut by_name: HashMap<String, NetInterface> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    for line in String::from_utf8_lossy(&link_out.stdout).lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let raw_name = parts[1].trim_end_matches(':');
        let name = raw_name.split('@').next().unwrap_or(raw_name).to_string();
        let flags = parts[2];
        let is_loopback = flags.contains("LOOPBACK") || name == "lo";
        let status = extract_after(&parts, "state").unwrap_or_else(|| {
            if flags.contains("UP") {
                "UP".to_string()
            } else {
                "DOWN".to_string()
            }
        });
        let mtu = extract_after(&parts, "mtu").and_then(|s| s.parse::<u32>().ok());
        let mac = extract_after(&parts, "link/ether");
        let is_virtual = is_virtual_iface_name(&name);

        order.push(name.clone());
        by_name.insert(
            name.clone(),
            NetInterface {
                name,
                status,
                mac,
                mtu,
                is_loopback,
                is_virtual,
                ..NetInterface::default()
            },
        );
    }

    for line in String::from_utf8_lossy(&addr_out.stdout).lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 {
            continue;
        }
        let name = parts[1];
        let family = parts[2];
        let cidr = parts[3];
        let Some(iface) = by_name.get_mut(name) else {
            continue;
        };
        if family == "inet" {
            let mut split = cidr.split('/');
            if let (Some(ip), Some(pref_s)) = (split.next(), split.next())
                && let Ok(pref) = pref_s.parse::<u8>()
            {
                iface.ipv4.push((ip.to_string(), pref));
            }
        } else if family == "inet6" {
            let ip = cidr.split('/').next().unwrap_or(cidr).to_string();
            iface.ipv6.push(ip);
        }
    }

    let gateways = collect_linux_gateways();
    let (dns_by_iface, global_dns) = collect_linux_dns();

    let mut result = Vec::new();
    for name in order {
        if let Some(mut iface) = by_name.remove(&name) {
            iface.gateway = gateways.get(&iface.name).cloned();
            iface.dns = dns_by_iface
                .get(&iface.name)
                .cloned()
                .filter(|d| !d.is_empty())
                .unwrap_or_else(|| {
                    if iface.is_primary() {
                        global_dns.clone()
                    } else {
                        Vec::new()
                    }
                });
            result.push(iface);
        }
    }
    Ok(result)
}

#[cfg(target_os = "linux")]
fn extract_after(parts: &[&str], key: &str) -> Option<String> {
    parts
        .windows(2)
        .find(|w| w[0] == key)
        .map(|w| w[1].to_string())
}

#[cfg(target_os = "linux")]
fn collect_linux_gateways() -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(out) = Command::new("ip").args(["route", "show", "default"]).output() else {
        return map;
    };
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if let (Some(gw), Some(dev)) = (extract_after(&parts, "via"), extract_after(&parts, "dev")) {
            map.entry(dev).or_insert(gw);
        }
    }
    map
}

#[cfg(target_os = "linux")]
fn collect_linux_dns() -> (HashMap<String, Vec<String>>, Vec<String>) {
    let mut by_iface: HashMap<String, Vec<String>> = HashMap::new();
    let mut global = Vec::new();

    if let Ok(out) = Command::new("resolvectl").arg("dns").output()
        && out.status.success()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let Some((left, right)) = line.split_once(':') else {
                continue;
            };
            let servers: Vec<String> = right
                .split_whitespace()
                .map(|s| s.split('%').next().unwrap_or(s).to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if servers.is_empty() {
                continue;
            }
            if left.trim() == "Global" {
                global.extend(servers);
            } else if let Some(start) = left.find('(')
                && let Some(end) = left.find(')')
            {
                let dev = left[start + 1..end].trim().to_string();
                by_iface.insert(dev, servers);
            }
        }
    }

    if global.is_empty()
        && let Ok(content) = fs::read_to_string("/etc/resolv.conf")
    {
        for line in content.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("nameserver") {
                let ip = rest.trim();
                if !ip.is_empty() && !global.contains(&ip.to_string()) {
                    global.push(ip.to_string());
                }
            }
        }
    }

    (by_iface, global)
}

#[cfg(target_os = "macos")]
pub fn collect_interfaces() -> Result<Vec<NetInterface>, String> {
    let out = Command::new("ifconfig")
        .output()
        .map_err(|e| format!("failed to run ifconfig: {e}"))?;
    let mut result = Vec::new();
    let mut current: Option<NetInterface> = None;

    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if !line.starts_with('\t') && !line.starts_with(' ') && line.contains(':') {
            if let Some(prev) = current.take() {
                result.push(prev);
            }
            let name = line.split(':').next().unwrap_or("").to_string();
            let is_loopback = line.contains("LOOPBACK") || name.starts_with("lo");
            let status = if line.contains("<UP") || line.contains(",UP") {
                "UP".to_string()
            } else {
                "DOWN".to_string()
            };
            let mtu = line
                .split_whitespace()
                .collect::<Vec<_>>()
                .windows(2)
                .find(|w| w[0] == "mtu")
                .and_then(|w| w[1].parse::<u32>().ok());
            let is_virtual = is_virtual_iface_name(&name);
            current = Some(NetInterface {
                name,
                status,
                mtu,
                is_loopback,
                is_virtual,
                ..NetInterface::default()
            });
        } else if let Some(ref mut iface) = current {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 && parts[0] == "ether" {
                iface.mac = Some(parts[1].to_string());
            } else if parts.len() >= 4 && parts[0] == "inet" {
                let ip = parts[1].to_string();
                let prefix = parts
                    .windows(2)
                    .find(|w| w[0] == "netmask")
                    .and_then(|w| u32::from_str_radix(w[1].trim_start_matches("0x"), 16).ok())
                    .map(|m| m.count_ones() as u8)
                    .unwrap_or(24);
                iface.ipv4.push((ip, prefix));
            } else if parts.len() >= 2 && parts[0] == "inet6" {
                let ip = parts[1].split('%').next().unwrap_or(parts[1]).to_string();
                iface.ipv6.push(ip);
            }
        }
    }
    if let Some(last) = current {
        result.push(last);
    }

    let (default_dev, default_gw) = collect_macos_default_route();
    let dns = collect_macos_dns();
    for iface in &mut result {
        if default_dev.as_deref() == Some(iface.name.as_str()) {
            iface.gateway = default_gw.clone();
        }
        if iface.is_primary() {
            iface.dns = dns.clone();
        }
    }
    Ok(result)
}

#[cfg(target_os = "macos")]
fn collect_macos_default_route() -> (Option<String>, Option<String>) {
    let Ok(out) = Command::new("route").args(["-n", "get", "default"]).output() else {
        return (None, None);
    };
    let mut dev = None;
    let mut gw = None;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("gateway:") {
            gw = Some(rest.trim().to_string());
        } else if let Some(rest) = trimmed.strip_prefix("interface:") {
            dev = Some(rest.trim().to_string());
        }
    }
    (dev, gw)
}

#[cfg(target_os = "macos")]
fn collect_macos_dns() -> Vec<String> {
    let mut dns = Vec::new();
    let Ok(out) = Command::new("scutil").arg("--dns").output() else {
        return dns;
    };
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("nameserver[")
            && let Some((_, val)) = trimmed.split_once(':')
        {
            let ip = val.trim().to_string();
            if !ip.is_empty() && !dns.contains(&ip) {
                dns.push(ip);
            }
        }
    }
    dns
}

#[cfg(windows)]
pub fn collect_interfaces() -> Result<Vec<NetInterface>, String> {
    let shell = if Command::new("pwsh").arg("-Version").output().is_ok() {
        "pwsh"
    } else {
        "powershell"
    };
    let script = r#"
Get-NetIPConfiguration -Detailed -ErrorAction SilentlyContinue | ForEach-Object {
    $alias = $_.InterfaceAlias
    $adapter = $_.NetAdapter
    $status = if ($adapter -and $adapter.Status -eq 'Up') { 'UP' } else { 'DOWN' }
    $mac = if ($adapter) { $adapter.MacAddress } else { '' }
    $desc = if ($adapter) { $adapter.InterfaceDescription } else { '' }
    $v4 = ($_.IPv4Address | ForEach-Object { "$($_.IPAddress)/$($_.PrefixLength)" }) -join ','
    $v6 = ($_.IPv6Address | ForEach-Object { $_.IPAddress }) -join ','
    $gw = if ($_.IPv4DefaultGateway) { $_.IPv4DefaultGateway.NextHop } else { '' }
    $dns = ($_.DNSServer | ForEach-Object { $_.ServerAddresses } | Select-Object -Unique) -join ','
    "$alias|$status|$v4|$v6|$gw|$dns|$mac|$desc"
}
"#;
    let out = Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .map_err(|e| format!("failed to query network interfaces via {shell}: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let mut result = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let parts: Vec<&str> = line.split('|').collect();
        if parts.len() < 8 {
            continue;
        }
        let name = parts[0].to_string();
        let status = parts[1].to_string();
        let ipv4: Vec<(String, u8)> = parts[2]
            .split(',')
            .filter_map(|s| {
                let (ip, pref) = s.split_once('/')?;
                Some((ip.to_string(), pref.parse::<u8>().ok()?))
            })
            .collect();
        let ipv6: Vec<String> = parts[3]
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| s.split('%').next().unwrap_or(s).to_string())
            .collect();
        let gateway = (!parts[4].is_empty()).then(|| parts[4].to_string());
        let dns: Vec<String> = parts[5]
            .split(',')
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect();
        let mac = (!parts[6].is_empty()).then(|| parts[6].to_string());
        let description = (!parts[7].is_empty()).then(|| parts[7].to_string());
        let is_loopback = name.to_ascii_lowercase().contains("loopback");
        let is_virtual = name.to_ascii_lowercase().contains("vethernet")
            || name.to_ascii_lowercase().contains("wsl");

        result.push(NetInterface {
            name,
            status,
            ipv4,
            ipv6,
            gateway,
            dns,
            mac,
            mtu: None,
            description,
            is_loopback,
            is_virtual,
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_cidr_prefix_to_subnet_mask() {
        assert_eq!(prefix_to_netmask(24), "255.255.255.0");
        assert_eq!(prefix_to_netmask(16), "255.255.0.0");
        assert_eq!(prefix_to_netmask(8), "255.0.0.0");
        assert_eq!(prefix_to_netmask(32), "255.255.255.255");
    }
}
