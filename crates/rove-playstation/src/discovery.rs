use std::collections::BTreeMap;
use std::io::{self, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use if_addrs::IfAddr;
use serde::Serialize;

const ROUNDS: u32 = 3;
const SMALLEST_SWEPT_PREFIX: u32 = 24;
const MOST_PER_SOCKET: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub enum Model {
    #[serde(rename = "PS4")]
    Ps4,
    #[serde(rename = "PS5")]
    Ps5,
}

impl Model {
    const ALL: [Model; 2] = [Model::Ps5, Model::Ps4];

    pub fn discovery_port(self) -> u16 {
        match self {
            Model::Ps4 => 987,
            Model::Ps5 => 9302,
        }
    }

    pub(crate) fn protocol_version(self) -> &'static str {
        match self {
            Model::Ps4 => "00020020",
            Model::Ps5 => "00030010",
        }
    }

    fn search(self) -> String {
        format!("SRCH * HTTP/1.1\ndevice-discovery-protocol-version:{}\n", self.protocol_version())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Power {
    On,
    Standby,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Console {
    pub id: String,
    pub name: String,
    pub model: Model,
    pub power: Power,
    pub address: IpAddr,
    pub system_version: Option<String>,
    pub running: Option<String>,
}

impl Console {
    pub fn parse(answer: &[u8], address: IpAddr) -> Option<Self> {
        let text = std::str::from_utf8(answer).ok()?;
        let mut lines = text.trim_end_matches('\0').lines();
        let power = match lines.next()?.strip_prefix("HTTP/1.1 ")?.split(' ').next()? {
            "200" => Power::On,
            "620" => Power::Standby,
            _ => return None,
        };
        let fields: BTreeMap<String, &str> = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim()))
            .filter(|(_, value)| !value.is_empty())
            .collect();
        let field = |name: &str| fields.get(name).map(|&value| value.to_owned());
        let model = match *fields.get("host-type")? {
            "PS4" => Model::Ps4,
            "PS5" => Model::Ps5,
            _ => return None,
        };
        Some(Self {
            id: field("host-id")?,
            name: field("host-name")?,
            model,
            power,
            address,
            system_version: field("system-version"),
            running: field("running-app-name"),
        })
    }
}

pub fn find(wait: Duration, known: &[IpAddr]) -> io::Result<Vec<Console>> {
    let mut found = BTreeMap::new();
    let networks = if_addrs::get_if_addrs()?
        .into_iter()
        .filter(|interface| !interface.is_loopback())
        .filter_map(|interface| match interface.addr {
            IfAddr::V4(v4) => Some((v4.ip, v4.netmask)),
            IfAddr::V6(_) => None,
        });
    let mut asks: Vec<(Ipv4Addr, Vec<SocketAddr>)> = Vec::new();
    for model in Model::ALL {
        let on_port = |a: Ipv4Addr| SocketAddr::from((a, model.discovery_port()));
        for (ip, mask) in networks.clone() {
            let all = addresses(ip, mask);
            asks.extend(
                all.chunks(MOST_PER_SOCKET).map(|part| (ip, part.iter().copied().map(on_port).collect())),
            );
        }
    }
    asks.extend(
        known.iter().map(|&a| (Ipv4Addr::UNSPECIFIED, vec![(a, Model::Ps5.discovery_port()).into()])),
    );
    std::thread::scope(|scope| {
        let searches: Vec<_> =
            asks.iter().map(|(from, targets)| scope.spawn(move || ask(*from, targets, wait))).collect();
        for search in searches {
            match search.join() {
                Ok(Ok(consoles)) => found.extend(consoles.into_iter().map(|c| (c.id.clone(), c))),
                Ok(Err(e)) => log::debug!("searching a network: {e}"),
                Err(_) => log::warn!("searching a network panicked"),
            }
        }
    });
    let mut consoles: Vec<_> = found.into_values().collect();
    consoles.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    Ok(consoles)
}

pub fn ask(from: Ipv4Addr, targets: &[SocketAddr], wait: Duration) -> io::Result<Vec<Console>> {
    let socket = UdpSocket::bind((from, 0))?;
    socket.set_broadcast(true)?;
    let mut found = BTreeMap::new();
    let mut answer = [0; 2048];
    for _ in 0..ROUNDS {
        let until = Instant::now() + wait / ROUNDS;
        for target in targets {
            for model in Model::ALL {
                let known = Model::ALL.iter().any(|m| m.discovery_port() == target.port());
                if !known || model.discovery_port() == target.port() {
                    if let Err(e) = socket.send_to(model.search().as_bytes(), target) {
                        log::trace!("asking {target}: {e}");
                    }
                }
            }
        }
        while let Some(left) = until.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) {
            socket.set_read_timeout(Some(left))?;
            match socket.recv_from(&mut answer) {
                Ok((length, sender)) => {
                    if let Some(console) = Console::parse(&answer[..length], sender.ip()) {
                        found.insert(console.id.clone(), console);
                        if targets.iter().all(|t| found.values().any(|c| c.address == t.ip())) {
                            return Ok(found.into_values().collect());
                        }
                    }
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => break,
                Err(e) if matches!(e.kind(), ErrorKind::ConnectionReset | ErrorKind::Interrupted) => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(found.into_values().collect())
}

fn addresses(ip: Ipv4Addr, mask: Ipv4Addr) -> Vec<Ipv4Addr> {
    let (ip, mask) = (u32::from(ip), u32::from(mask));
    let (first, last) = (ip & mask, ip | !mask);
    let mut all = vec![Ipv4Addr::from(last)];
    if mask.leading_ones() >= SMALLEST_SWEPT_PREFIX {
        all.extend((first.saturating_add(1)..last).filter(|&a| a != ip).map(Ipv4Addr::from));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 7));

    #[test]
    fn reads_a_console_that_is_on() {
        let answer = b"HTTP/1.1 200 Ok\nhost-id:0011AABBCCDD\nhost-type:PS5\nhost-name:Living room: TV\n\
            host-request-port:997\ndevice-discovery-protocol-version:00030010\nsystem-version:10000000\n\
            running-app-name:Night Circuit\nrunning-app-titleid:TEST00001\n";
        let console = Console::parse(answer, HERE).unwrap();
        assert_eq!(
            console,
            Console {
                id: "0011AABBCCDD".into(),
                name: "Living room: TV".into(),
                model: Model::Ps5,
                power: Power::On,
                address: HERE,
                system_version: Some("10000000".into()),
                running: Some("Night Circuit".into()),
            }
        );
    }

    #[test]
    fn reads_a_console_in_rest_mode() {
        let answer = b"HTTP/1.1 620 Server Standby\r\nhost-id:01\r\nhost-type:PS4\r\nhost-name:Den\r\n\0";
        let console = Console::parse(answer, HERE).unwrap();
        assert_eq!((console.model, console.power, console.running), (Model::Ps4, Power::Standby, None));
    }

    #[test]
    fn ignores_everything_else() {
        for answer in [
            &b""[..],
            b"\xff\xfe",
            b"SRCH * HTTP/1.1\ndevice-discovery-protocol-version:00030010\n",
            b"HTTP/1.1 404 Not Found\nhost-id:1\nhost-type:PS5\nhost-name:a\n",
            b"HTTP/1.1 200 Ok\nhost-id:1\nhost-type:TV\nhost-name:a\n",
            b"HTTP/1.1 200 Ok\nhost-type:PS5\nhost-name:a\n",
        ] {
            assert_eq!(Console::parse(answer, HERE), None);
        }
    }

    #[test]
    fn asks_each_address_of_small_networks_only() {
        let home = addresses([192, 0, 2, 7].into(), [255, 255, 255, 0].into());
        assert_eq!((home[0], home.len()), ([192, 0, 2, 255].into(), 254));
        assert!(!home.contains(&[192, 0, 2, 7].into()));
        let office = addresses([10, 1, 2, 3].into(), [255, 255, 0, 0].into());
        assert_eq!(office, [Ipv4Addr::new(10, 1, 255, 255)]);
    }
}
