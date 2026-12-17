//! A member stopped at a single await of an operation of the host that is
//! given a view it may change (oracle section 16.238): where the operation
//! is complete and the member ready, the stop writes back what the host
//! wrote behind the view, into the place of the entry's caller that the
//! member was lent; where the member waits, the host withdraws it and the
//! place is as the task had it. Only a C host shows it: the host of the
//! native harness writes nothing behind a view.

#[path = "support/c_host.rs"]
mod c_host;

#[test]
fn a_member_stopped_where_it_is_ready_writes_its_view_back() {
    c_host::run(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/host_stop_view/stop.rails"
        ),
        include_str!("host_stop_view/host.c"),
        "stop_view",
        |_, _, header, ir| {
            assert!(header.contains("void vn2_withdraw_mark_soon("), "{header}");
            assert!(ir.contains("@vn2_member_host("), "the member awaits once");
        },
    );
}
