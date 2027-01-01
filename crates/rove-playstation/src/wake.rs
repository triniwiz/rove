use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use crate::discovery::{ask, Console, Model, Power};
use crate::pairing::Pairing;
use crate::{Error, Result};

const LONGEST: Duration = Duration::from_secs(40);
const ROUND: Duration = Duration::from_secs(1);
const PAUSE: Duration = Duration::from_millis(250);

pub fn wake(address: IpAddr, pairing: &Pairing) -> Result<Console> {
    wake_at((address, Model::Ps5.discovery_port()).into(), pairing, LONGEST)
}

pub fn wake_at(console: SocketAddr, pairing: &Pairing, longest: Duration) -> Result<Console> {
    let request = request(pairing)?;
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    let until = Instant::now() + longest;
    let mut asked = None;
    loop {
        let found = ask(Ipv4Addr::UNSPECIFIED, &[console], ROUND)?;
        if let Some(console) = found.into_iter().find(|c| c.id == pairing.id && c.power == Power::On) {
            return Ok(console);
        }
        if Instant::now() >= until {
            return Err(Error::Asleep);
        }
        if asked.is_some_and(|asked: Instant| asked.elapsed() < ROUND) {
            std::thread::sleep(PAUSE);
            continue;
        }
        asked = Some(Instant::now());
        if let Err(e) = socket.send_to(request.as_bytes(), console) {
            log::debug!("waking {console}: {e}");
        }
    }
}

fn request(pairing: &Pairing) -> Result<String> {
    let credential = std::str::from_utf8(pairing.registration_text())
        .ok()
        .and_then(|text| u64::from_str_radix(text, 16).ok())
        .ok_or(Error::NotPaired)?;
    Ok(format!(
        "WAKEUP * HTTP/1.1\nclient-type:vr\nauth-type:R\nmodel:w\napp-type:r\nuser-credential:{credential}\n\
         device-discovery-protocol-version:{}\n",
        Model::Ps5.protocol_version()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairing(registration: &[u8; 16]) -> Pairing {
        Pairing {
            id: "0A0B0C0D0E0F".into(),
            name: "Den".into(),
            registration: *registration,
            secret: [0; 16],
        }
    }

    fn console(wakes: bool) -> SocketAddr {
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = socket.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut status = "620 Server Standby";
            let mut data = [0; 512];
            while let Ok((length, app)) = socket.recv_from(&mut data) {
                let text = std::str::from_utf8(&data[..length]).unwrap();
                if text.starts_with("WAKEUP * HTTP/1.1\n") {
                    assert!(text.contains("\nuser-credential:439041101\n"));
                    if wakes {
                        status = "200 Ok";
                    }
                    continue;
                }
                let answer =
                    format!("HTTP/1.1 {status}\nhost-id:0A0B0C0D0E0F\nhost-type:PS5\nhost-name:Den\n");
                socket.send_to(answer.as_bytes(), app).unwrap();
            }
        });
        address
    }

    #[test]
    fn wakes_a_console() {
        let found = wake_at(console(true), &pairing(b"1a2b3c4d\0\0\0\0\0\0\0\0"), LONGEST).unwrap();
        assert_eq!((found.name.as_str(), found.power), ("Den", Power::On));
    }

    #[test]
    fn gives_up_when_it_stays_asleep() {
        let result = wake_at(console(false), &pairing(b"1a2b3c4d\0\0\0\0\0\0\0\0"), Duration::ZERO);
        assert!(matches!(result, Err(Error::Asleep)));
        assert!(matches!(request(&pairing(b"not hex\0\0\0\0\0\0\0\0\0")), Err(Error::NotPaired)));
    }
}
