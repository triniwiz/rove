//! Sockets and ICE candidates.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

use str0m::Candidate;

use crate::Result;

const MAX_SOCKETS: usize = 6;
const STUN_COOKIE: [u8; 4] = 0x2112_A442u32.to_be_bytes();

/// Binds a socket on every usable address, the default route's first.
pub fn bind_sockets(include_loopback: bool) -> Result<Vec<UdpSocket>> {
    let mut ips: Vec<IpAddr> = default_route_ip().into_iter().collect();
    for interface in if_addrs::get_if_addrs()? {
        let ip = interface.ip();
        if (include_loopback || !ip.is_loopback()) && !is_link_local(ip) && !ips.contains(&ip) {
            ips.push(ip);
        }
    }
    // An address can go away between listing and binding, so a failure only costs that address.
    let sockets: Vec<_> =
        ips.into_iter().filter_map(|ip| UdpSocket::bind((ip, 0)).ok()).take(MAX_SOCKETS).collect();
    if sockets.is_empty() {
        return Err(crate::Error::Network("no network connection".into()));
    }
    Ok(sockets)
}

/// The address the system would use to reach the internet. Connecting a UDP socket sends nothing.
fn default_route_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(1, 1, 1, 1), 53)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then_some(ip)
}

fn is_link_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_unicast_link_local(),
    }
}

/// Asks a STUN server for the socket's public address, which the console needs when it's on another
/// network. `None` when the server can't be reached: the local addresses may still be enough.
pub fn public_address(socket: &UdpSocket, server: &str) -> Option<SocketAddr> {
    let server = server.to_socket_addrs().ok()?.find(SocketAddr::is_ipv4)?;
    let mut request = [0u8; 20];
    request[1] = 1; // binding request
    request[4..8].copy_from_slice(&STUN_COOKIE);
    getrandom::fill(&mut request[8..]).ok()?;

    let mut buf = [0u8; 512];
    for wait_ms in [250, 500] {
        socket.send_to(&request, server).ok()?;
        let deadline = Instant::now() + Duration::from_millis(wait_ms);
        while let Some(left) = deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) {
            socket.set_read_timeout(Some(left)).ok()?;
            let Ok((n, from)) = socket.recv_from(&mut buf) else { break };
            if from == server && n >= 20 && buf[8..20] == request[8..20] {
                return mapped_address(&buf[..n]);
            }
        }
    }
    None
}

/// Reads the IPv4 XOR-MAPPED-ADDRESS of a STUN binding response.
fn mapped_address(message: &[u8]) -> Option<SocketAddr> {
    if message.get(..2)? != [1, 1] {
        return None;
    }
    let mut rest = message.get(20..)?;
    while rest.len() >= 4 {
        let kind = u16::from_be_bytes([rest[0], rest[1]]);
        let len = u16::from_be_bytes([rest[2], rest[3]]) as usize;
        let value = rest.get(4..4 + len)?;
        if kind == 0x0020 && len == 8 && value[1] == 1 {
            let port = u16::from_be_bytes([value[2] ^ STUN_COOKIE[0], value[3] ^ STUN_COOKIE[1]]);
            let ip: [u8; 4] = std::array::from_fn(|i| value[4 + i] ^ STUN_COOKIE[i]);
            return Some((Ipv4Addr::from(ip), port).into());
        }
        rest = rest.get(4 + len.next_multiple_of(4)..)?;
    }
    None
}

/// Parses the console's candidates, skipping any this client can't use.
///
/// A console behind NAT offers a Teredo IPv6 address, which few networks route. The console's
/// public IPv4 address and port are encoded in it, so offer those as well.
pub fn remote_candidates(lines: &[String]) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = Vec::new();
    let mut add = |candidate: Candidate| {
        if !out.iter().any(|c| c.addr() == candidate.addr()) {
            out.push(candidate);
        }
    };
    for line in lines {
        match Candidate::from_sdp_string(line) {
            Ok(candidate) => {
                let addr = candidate.addr();
                add(candidate);
                if let IpAddr::V6(ip) = addr.ip() {
                    for public in teredo_ipv4(ip, addr.port()) {
                        if let Ok(candidate) = Candidate::host(public, "udp") {
                            add(candidate);
                        }
                    }
                }
            }
            Err(e) => log::debug!("skipped a candidate: {e}"),
        }
    }
    out
}

/// The mapped port, and the port remote play listens on for networks that forward it.
fn teredo_ipv4(ip: Ipv6Addr, port: u16) -> Vec<SocketAddr> {
    let o = ip.octets();
    if o[..4] != [0x20, 0x01, 0, 0] {
        return Vec::new();
    }
    let v4 = Ipv4Addr::new(!o[12], !o[13], !o[14], !o[15]);
    let mapped = !u16::from_be_bytes([o[10], o[11]]);
    let mut out = vec![(v4, mapped).into()];
    if port != mapped {
        out.push((v4, port).into());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_mapped_address() {
        // RFC 5769's sample IPv4 response, reduced to a SOFTWARE and the address attribute.
        let mut m = vec![1, 1, 0, 28];
        m.extend(STUN_COOKIE);
        m.extend([0; 12]);
        m.extend([0x80, 0x22, 0, 11]);
        m.extend(b"test vector\x20");
        m.extend([0, 0x20, 0, 8, 0, 1, 0xa1, 0x47, 0xe1, 0x12, 0xa6, 0x43]);
        assert_eq!(mapped_address(&m), Some("192.0.2.1:32853".parse().unwrap()));
        for n in 0..m.len() {
            assert_eq!(mapped_address(&m[..n]), None);
        }
    }

    #[test]
    fn expands_teredo_candidates() {
        // RFC 4380's example: client port 40000 on 192.0.2.45.
        let line = "candidate:1 1 UDP 100 2001:0:4136:e378:8000:63bf:3fff:fdd2 9002 typ host".to_owned();
        let addrs: Vec<_> = remote_candidates(&[line.clone(), line]).iter().map(|c| c.addr()).collect();
        assert_eq!(addrs.len(), 3);
        assert_eq!(addrs[1], "192.0.2.45:40000".parse().unwrap());
        assert_eq!(addrs[2], "192.0.2.45:9002".parse().unwrap());
        assert!(remote_candidates(&["nonsense".into()]).is_empty());
    }
}
