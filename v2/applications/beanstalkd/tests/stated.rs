//! Replies that differ from the original server by choice. The README
//! lists them under "Parsing a command". The original replies `KICKED`
//! to both kicks refused here and counts the refused put.
use super::observer::{Peer, field};
use std::net::SocketAddr;

pub fn exercise(address: SocketAddr) {
    let mut peer = Peer::new(address);
    peer.exchange(b"put 1 0 60 1\na\r\n", "BAD_FORMAT");
    field(&peer.document(b"stats\r\n"), "cmd-put", 0);

    peer.exchange(b"put 1 0 60 1\r\nx\r\n", "INSERTED 1");
    peer.exchange(b"reserve-with-timeout 0\r\n", "RESERVED 1 1");
    assert_eq!(peer.line(), "x");
    peer.exchange(b"bury 1 0\r\n", "BURIED");
    peer.exchange(b"kick 4294967296\r\n", "BAD_FORMAT");
    peer.exchange(b"kick 4294967297\r\n", "BAD_FORMAT");
    let report = peer.document(b"stats\r\n");
    field(&report, "cmd-put", 1);
    field(&report, "cmd-kick", 0);
    field(&report, "current-jobs-buried", 1);
    peer.exchange(b"kick 4294967295\r\n", "KICKED 1");
    peer.quit();
}
