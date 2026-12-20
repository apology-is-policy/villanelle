//! Run the slow reader on either server with tests/upstream.sh and --large.
mod observer;
mod slow;

fn main() {
    let mut args = std::env::args().skip(1);
    let addr = args
        .next()
        .expect("usage: reader LOOPBACK_ADDRESS")
        .parse()
        .unwrap();
    assert!(args.next().is_none());
    slow::exercise(addr);
}
