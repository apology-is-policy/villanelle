//! Test real SIGUSR1 delivery in a child started by this driver.
mod draining;
mod observer;
mod process;
use process::Server;
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().expect("upstream or port");
    let path = args.next().expect("server executable");
    assert!(args.next().is_none());
    let exe = Path::new(&path);
    match mode.as_str() {
        "upstream" => {
            // The original executable needs a port number at startup.
            let address = TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap();
            let port = address.port().to_string();
            let child = Server::spawn(exe, &["-l", "127.0.0.1", "-p", &port]);
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                if let Ok(ready) = TcpStream::connect_timeout(&address, Duration::from_secs(1)) {
                    drop(ready);
                    break;
                }
                assert!(Instant::now() < deadline, "upstream did not listen");
                std::thread::sleep(Duration::from_millis(5));
            }
            draining::exercise(address, child.id(), || child.signal("-USR1"));
        }
        "port" => {
            let mut child = Server::spawn(exe, &["-p0"]);
            draining::exercise(child.address(), child.id(), || child.signal("-USR1"));
            child.signal("-TERM");
            child.expect(0, "", "stopped after 3 connections with 0 errors\n");
        }
        _ => panic!("upstream or port"),
    }
}
