//! Build the public executable and drive it as a separate process.
#[path = "../applications/beanstalkd/tests/activity.rs"]
mod activity;
#[path = "../applications/beanstalkd/tests/admission.rs"]
mod admission;
#[path = "../applications/beanstalkd/tests/blocked.rs"]
mod blocked;
#[path = "../applications/beanstalkd/tests/draining.rs"]
mod draining;
#[path = "../applications/beanstalkd/tests/endpoints.rs"]
mod endpoints;
#[path = "../applications/beanstalkd/tests/half_close.rs"]
mod half_close;
#[path = "../applications/beanstalkd/tests/held.rs"]
mod held;
#[path = "../applications/beanstalkd/tests/journal.rs"]
mod journal;
#[path = "../applications/beanstalkd/tests/observer.rs"]
mod observer;
#[path = "../applications/beanstalkd/tests/offer_order.rs"]
mod offer_order;
#[path = "../applications/beanstalkd/tests/process.rs"]
mod process;
#[path = "../applications/beanstalkd/tests/reservations.rs"]
mod reservations;
#[path = "../applications/beanstalkd/tests/retirement.rs"]
mod retirement;
#[path = "../applications/beanstalkd/tests/slow.rs"]
mod slow;
#[path = "../applications/beanstalkd/tests/stated.rs"]
mod stated;
#[path = "../applications/beanstalkd/tests/traffic.rs"]
mod traffic;
use process::Server;
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    process::Command,
};
use traffic::connect;

fn exercise(exe: &Path) {
    let usage = "usage: queue [-l 127.0.0.1|unix:path] [-p port] [-z max-job-bytes] [-b directory] [-s file-bytes] [-f milliseconds | -F]\n";
    Server::spawn(exe, &["-h"]).expect(0, usage, "");
    for args in [
        &["-l", "0.0.0.0"][..],
        &["-l", "unix:"],
        &["-lunix"],
        &["-l", "unix!/"],
        &["-l", "unix:jobs", "-p-1"],
        &["-p", "-1"],
        &["-p65536"],
        &["-p", ""],
        &["-p", "2x"],
        &["-p"],
        &["-z", "18446744073709551616"],
        &["-z", " 2"],
        &["-z"],
        &["-b"],
        &["-b", ""],
        &["-s"],
        &["-s", ""],
        &["-s+4"],
        &["-s-4"],
        &["-s", "3"],
        &["-s", "2147479553"],
        &["-s4294967300"],
        &["-s4b"],
        &["-f"],
        &["-f", ""],
        &["-f+1"],
        &["-f", " 1"],
        &["-f-1"],
        &["-f", "9223372036855"],
        &["-f18446744073709551616"],
        &["-f0s"],
        &["-F1"],
        &["-F", "1"],
        &["-x", "unused"],
        &["-"],
        &["ignored"],
    ] {
        Server::spawn(exe, args).expect(2, "", usage);
    }

    endpoints::exercise(exe);
    journal::exercise(exe);
    retirement::exercise(exe);

    // Give the server a read-only stdout. A lost announcement must
    // terminate even if no connection or signal ever arrives.
    let closed = std::fs::File::open("/dev/null").unwrap();
    Server::with_stdout(exe, &["-p0"], closed.into()).expect(
        1,
        "",
        "could not announce listener\n",
    );

    let mut idle = Server::spawn(exe, &["-l", "127.0.0.1", "-p0", "-z18446744073709551615"]);
    let address = idle.address();
    let port = address.port().to_string();
    Server::spawn(exe, &["-p", &port]).expect(1, "", "could not listen\n");
    idle.signal("-INT");
    idle.expect(0, "", "stopped after 0 connections with 0 errors\n");

    let mut busy = Server::spawn(exe, &["-p", &port, "-z", "1"]);
    assert_eq!(busy.address(), address);
    let mut peer = connect(address);
    peer.write_all(b"put 1 0 1 2\r\nxy\r\nput 1 0 1 1\r\nx\r\np")
        .unwrap();
    let expected = b"JOB_TOO_BIG\r\nINSERTED 1\r\n";
    let mut reply = vec![0; expected.len()];
    peer.read_exact(&mut reply).unwrap();
    assert_eq!(reply, expected);
    busy.signal("-TERM");
    busy.expect(0, "", "stopped after 1 connections with 0 errors\n");
    assert_eq!(peer.read(&mut [0]).unwrap(), 0);

    let mut shared = Server::spawn(exe, &["-p0"]);
    traffic::exchange(shared.address());
    shared.signal("-TERM");
    shared.expect(0, "", "stopped after 3 connections with 0 errors\n");
    let mut observed = Server::spawn(exe, &["-p0"]);
    activity::exercise(observed.address(), Some(observed.id()));
    observed.signal("-TERM");
    observed.expect(0, "", "stopped after 2 connections with 0 errors\n");
    let mut drain = Server::spawn(exe, &["-p0"]);
    draining::exercise(drain.address(), drain.id(), || drain.signal("-USR1"));
    drain.signal("-TERM");
    drain.expect(0, "", "stopped after 3 connections with 0 errors\n");
    let mut claims = Server::spawn(exe, &["-p0"]);
    reservations::exercise(claims.address());
    claims.signal("-TERM");
    claims.expect(0, "", "stopped after 3 connections with 0 errors\n");
    let mut blocked = Server::spawn(exe, &["-p0"]);
    blocked::exercise(blocked.address());
    blocked.signal("-TERM");
    blocked.expect(0, "", "stopped after 3 connections with 0 errors\n");
    let mut half = Server::spawn(exe, &["-p0"]);
    half_close::exercise(half.address());
    half.signal("-TERM");
    half.expect(0, "", "stopped after 8 connections with 0 errors\n");
    let mut waiting = Server::spawn(exe, &["-p0"]);
    offer_order::exercise(waiting.address());
    waiting.signal("-TERM");
    waiting.expect(0, "", "stopped after 4 connections with 0 errors\n");
    let mut slow = Server::spawn(exe, &["-p0", "-z", "8388608"]);
    slow::exercise(slow.address());
    slow.signal("-TERM");
    slow.expect(0, "", "stopped after 2 connections with 0 errors\n");
    admission::exercise(exe);
    let mut chosen = Server::spawn(exe, &["-p0"]);
    stated::exercise(chosen.address());
    chosen.signal("-TERM");
    chosen.expect(0, "", "stopped after 1 connections with 0 errors\n");
}

/// The two clients that `both.sh` leaves out on Linux and no module above holds.
fn lease_clients(exe: &Path, dir: &Path) {
    for (name, connections) in [("cross_lease", 3), ("copy_lifetime", 3)] {
        let client = dir.join(name);
        let build = Command::new("rustc")
            .args(["--edition", "2024", "-o"])
            .arg(&client)
            .arg(format!("applications/beanstalkd/tests/{name}.rs"))
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "{}",
            String::from_utf8_lossy(&build.stderr)
        );
        let mut server = Server::spawn(exe, &["-p0", "-z", "8388608"]);
        let run = Command::new(&client)
            .arg(server.address().to_string())
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        server.signal("-TERM");
        let end = format!("stopped after {connections} connections with 0 errors\n");
        server.expect(0, "", &end);
    }
}

#[test]
fn the_queue_process_checks_options_and_stops_with_an_unfinished_request() {
    let dir = std::env::temp_dir().join(format!("vn2_server_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let exe = dir.join("queue");
    let build = Command::new("applications/beanstalkd/host/build.sh")
        .arg(env!("CARGO_BIN_EXE_vn2"))
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    exercise(&exe);
    lease_clients(&exe, &dir);
    fs::remove_dir_all(dir).unwrap();
}

/// A server whose removal of one file is refused, and an ordinary one started on
/// what is left.
#[test]
fn a_start_removes_no_file_behind_one_that_stays() {
    let run = Command::new("sh")
        .arg("applications/beanstalkd/tests/log_retirement.sh")
        .arg(env!("CARGO_BIN_EXE_vn2"))
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn the_whole_server_checks_and_has_no_arm_that_cannot_run() {
    use villanelle_v2::{check, surface};
    let module = surface::elaborate_file("applications/beanstalkd/server.rails").unwrap();
    assert_eq!(module.warnings, []);
    let checked = check::check(&module.resolve().unwrap()).unwrap();
    checked.revalidate().unwrap();
    assert_eq!(checked.warnings, []);
}

#[test]
fn the_sender_reoffers_the_same_suffix_after_timeout_and_deletion() {
    use villanelle_v2::{codegen, surface};
    let program = surface::elaborate_file("applications/beanstalkd/server.rails")
        .unwrap()
        .resolve()
        .unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_slow_writer_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let exe = dir.join("queue");
    for bits in [32, 64] {
        let module = dir.join("module.ll");
        fs::write(&module, codegen::emit_llvm(&program, bits).unwrap()).unwrap();
        fs::write(dir.join("module.h"), codegen::emit_c_header(&program, bits)).unwrap();
        let host = "applications/beanstalkd/host";
        let sources = [
            "main",
            "connection",
            "listener",
            "incoming",
            "read",
            "events",
            "wait",
            "clock",
            "process",
            "drain",
            "alarm",
            "hangup",
            "heap",
            "directory",
            "writer",
            "append",
            "sync",
            "scan",
            "segment",
            "retire",
        ];
        let build = Command::new("clang")
            .args([
                "-std=gnu11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-Wno-override-module",
                "-O2",
                "-pthread",
                "-I",
            ])
            .arg(&dir)
            .arg(&module)
            .arg("applications/settings/host/loopback/signals.c")
            .args(sources.map(|s| format!("{host}/{s}.c")))
            .arg("tests/beanstalkd/host/paused_write.c")
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "{}",
            String::from_utf8_lossy(&build.stderr)
        );
        let mut server = Server::spawn(&exe, &["-p0", "-z", "8388608"]);
        slow::exercise(server.address());
        server.signal("-TERM");
        server.expect(
            0,
            "",
            "withdrew 8388591 body bytes\nreplacement released the write\n\
             stopped after 2 connections with 0 errors\n",
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

/// The programs beside this suite, which start servers and compare them with
/// the original, are compiled by hand or by a script. Each compiles without a
/// warning, as the README compiles them. A function that one of them does not
/// use, in a file that several include, is a warning.

#[test]
fn the_programs_beside_the_suite_compile_without_a_warning() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = std::env::temp_dir().join(format!("vn2_programs_{}", std::process::id()));
    fs::create_dir(&out).unwrap();
    // Some use the crate. Its interface is all that a check of them needs.
    let interface = out.join("libvillanelle_v2.rmeta");
    let library = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib"])
        .args(["--crate-name", "villanelle_v2", "--emit", "metadata", "-o"])
        .arg(&interface)
        .arg(root.join("src/lib.rs"))
        .output()
        .unwrap();
    assert!(
        library.status.success(),
        "{}",
        String::from_utf8_lossy(&library.stderr)
    );
    let mut programs = Vec::new();
    for entry in fs::read_dir(root.join("applications/beanstalkd/tests")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|extension| extension == "rs")
            && fs::read_to_string(&path).unwrap().contains("fn main(")
        {
            programs.push(path);
        }
    }
    programs.sort();
    assert!(programs.len() >= 35, "{programs:?}");
    let compiled = |path: &std::path::PathBuf| {
        let name = path.file_stem().unwrap();
        let result = Command::new("rustc")
            .args(["--edition", "2024", "-D", "warnings", "--emit", "metadata"])
            .arg("--extern")
            .arg(format!("villanelle_v2={}", interface.display()))
            .arg("-o")
            .arg(out.join(name))
            .arg(path)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&result.stderr).into_owned();
        (!result.status.success()).then(|| format!("{}\n{said}", path.display()))
    };
    let refused: Vec<String> = std::thread::scope(|scope| {
        let part = |programs| {
            scope.spawn(move || Vec::from_iter(<[_]>::iter(programs).filter_map(compiled)))
        };
        let parts: Vec<_> = programs
            .chunks(programs.len().div_ceil(4))
            .map(part)
            .collect();
        parts
            .into_iter()
            .flat_map(|part| part.join().unwrap())
            .collect()
    });
    fs::remove_dir_all(&out).unwrap();
    assert!(refused.is_empty(), "{}", refused.join("\n"));
}
