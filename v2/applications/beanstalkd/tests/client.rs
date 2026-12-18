//! Drive one local test from the upstream comparison script.
mod traffic;

fn main() {
    let address = std::env::args().nth(1).expect("loopback address");
    traffic::exchange(address.parse().unwrap());
}
