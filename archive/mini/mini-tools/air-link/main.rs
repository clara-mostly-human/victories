//! victris-air-link: carries foot-soldier's connection from this Mac to the MacBook Air.
//! Listens on this Mac only (127.0.0.1:8796) and connects only to the Air's brain, by name first and number second.
//! It is a program of its own, started by launchd, so that macOS asks for the local network under its own name.
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs};
use std::time::Duration;

const TO: [&str; 2] = ["macbook-air:8795", "AIR_ADDRESS:8795"];

extern "C" { fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32; }

fn first() { unsafe { pthread_set_qos_class_self_np(0x21, 0); } }

fn air() -> Result<TcpStream, String> {
    let mut why = String::new();
    for name in TO {
        match name.to_socket_addrs() {
            Err(e) => why = format!("{name}: {e}"),
            Ok(all) => for a in all.filter(|a| a.is_ipv4()) {
                match TcpStream::connect_timeout(&a, Duration::from_secs(3)) {
                    Ok(s) => { let _ = s.set_nodelay(true); return Ok(s) }
                    Err(e) => why = format!("{a}: {e}"),
                }
            },
        }
    }
    Err(why)
}

fn carry(mut from: TcpStream, mut to: TcpStream) {
    first();
    let mut b = [0u8; 65536];
    while let Ok(n) = from.read(&mut b) {
        if n == 0 || to.write_all(&b[..n]).is_err() { break }
    }
    let _ = from.shutdown(Shutdown::Both);
    let _ = to.shutdown(Shutdown::Both);
}

fn main() {
    // asks for the permission at the start, before a game needs it: tries until the Air has answered once
    std::thread::spawn(|| {
        let mut last = String::new();
        loop {
            match air() {
                Ok(_) => { eprintln!("the Air answers"); return }
                Err(why) => if why != last { eprintln!("the Air is not there: {why}"); last = why },
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
    let l = TcpListener::bind("127.0.0.1:8796").expect("port 8796 on this Mac");
    for c in l.incoming().flatten() {
        std::thread::spawn(move || {
            first();
            let _ = c.set_nodelay(true);
            match air() {
                Ok(a) => {
                    eprintln!("carrying");
                    let (c2, a2) = (c.try_clone().unwrap(), a.try_clone().unwrap());
                    std::thread::spawn(move || carry(a2, c2));
                    carry(c, a);
                    eprintln!("over");
                }
                Err(why) => { eprintln!("no way to the Air: {why}"); let _ = c.shutdown(Shutdown::Both); }
            }
        });
    }
}
