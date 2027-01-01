use std::net::{Ipv4Addr, UdpSocket};
use std::time::Duration;

use rove_playstation::discovery::{ask, Model, Power};

#[test]
fn finds_each_console_once() {
    let console = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = console.local_addr().unwrap();
    std::thread::spawn(move || {
        let mut request = [0; 256];
        while let Ok((length, app)) = console.recv_from(&mut request) {
            let text = std::str::from_utf8(&request[..length]).unwrap();
            assert!(text.starts_with("SRCH * HTTP/1.1\n"));
            if text.contains("00030010") {
                let answer = "HTTP/1.1 620 Server Standby\nhost-id:A1\nhost-type:PS5\nhost-name:Den\n";
                console.send_to(b"noise", app).unwrap();
                console.send_to(answer.as_bytes(), app).unwrap();
            }
        }
    });
    let found = ask(Ipv4Addr::LOCALHOST, &[address], Duration::from_millis(300)).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].name.as_str(), found[0].model, found[0].power), ("Den", Model::Ps5, Power::Standby));
    assert_eq!(found[0].address, address.ip());
}
