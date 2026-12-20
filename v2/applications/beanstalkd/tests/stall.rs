//! Run the blocked reads on either server with tests/upstream.sh.
mod blocked;
mod observer;

fn main() {
    let mut args = std::env::args().skip(1);
    let addr = args
        .next()
        .expect("usage: stall LOOPBACK_ADDRESS")
        .parse()
        .unwrap();
    assert!(args.next().is_none());
    blocked::exercise(addr);
}
