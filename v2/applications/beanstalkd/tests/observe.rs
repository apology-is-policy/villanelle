//! Run the two-client activity test against an already listening server.
mod activity;
mod observer;

fn main() {
    let address = std::env::args().nth(1).expect("loopback address");
    activity::exercise(address.parse().unwrap(), None);
}
