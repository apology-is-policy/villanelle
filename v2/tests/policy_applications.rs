//! The policies that the two applications keep, and those of
//! `docs/v2/policies.md`. The page derives by hand what the checker says of
//! each here. For each there is a change to the program that it would catch,
//! and that nothing else finds.

use villanelle_v2::check::{self, CheckedProgram, Error};
use villanelle_v2::{script, surface};

/// Changes to a file of an application, each of a text that it has once.
type Edit<'e> = (&'e str, &'e [(&'e str, &'e str)]);

const SETTINGS: &str = "applications/settings/settings.rails";
const HTTP: &str = "applications/settings/http.rails";
const SERVER: &str = "applications/settings/server.rails";
const LOOPBACK: &str = "applications/settings/loopback_http.rails";
const QUEUE: &str = "applications/beanstalkd/server.rails";
const RETIRE: &str = "applications/beanstalkd/log_retire.rails";
const SYNC: &str = "applications/beanstalkd/log_sync.rails";
const TRANSPORT: &str = "applications/beanstalkd/transport.rails";
const CLIENT: &str = "applications/beanstalkd/client.rails";

/// A file as the changes leave it.
fn edited(path: &str, edits: &[Edit]) -> Result<String, String> {
    let mut source = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    for (_, changes) in edits.iter().filter(|(file, _)| *file == path) {
        for (from, to) in *changes {
            assert_eq!(source.matches(from).count(), 1, "{path}: {from}");
            source = source.replace(from, to);
        }
    }
    Ok(source)
}

/// The verdict on an application whose files are changed so.
fn verdict(entry: &str, edits: &[Edit]) -> Result<CheckedProgram, Error> {
    let read = surface::elaborate_with_files(entry, &mut |path| edited(path, edits));
    let read = read.unwrap_or_else(|error| panic!("{error}"));
    check::check(&read.resolve().unwrap_or_else(|error| panic!("{error}")))
}

#[track_caller]
fn accepted(entry: &str, edits: &[Edit]) {
    verdict(entry, edits).unwrap_or_else(|error| panic!("{error}"));
}

/// The refusal, without its counterexample.
#[track_caller]
fn refused(entry: &str, edits: &[Edit]) -> String {
    let error = verdict(entry, edits).expect_err("accepted though it must not be");
    let said = error.to_string();
    said.split(" — ").next().expect("a message").to_string()
}

/// The block of the page with the policy `name`.
fn on_the_page(name: &str) -> String {
    let page = include_str!("../../docs/v2/policies.md");
    let blocks = page.split("```text\n").skip(1);
    let mut blocks = blocks.map(|rest| rest.split("```").next().expect("a block"));
    let heads = [format!("policy {name}\n"), format!("policy {name}(")];
    let block = blocks.find(|block| heads.iter().any(|head| block.contains(head)));
    block.expect("the policy is on the page").to_string()
}

/// The programs have the policies as the page draws them.
#[test]
fn the_policies_of_the_page_stand_in_the_programs() {
    let requires = "require set satisfies json_file.reads_before_replacing
require remove satisfies json_file.reads_before_replacing
";
    let on = [
        (
            "applications/settings/json_file.rails",
            on_the_page("reads_before_replacing"),
        ),
        (SETTINGS, requires.to_string()),
        (LOOPBACK, on_the_page("answers_before_closing")),
        (SERVER, on_the_page("stops_accepting")),
        (
            SERVER,
            "require start satisfies json_file.reads_before_replacing\n".to_string(),
        ),
        (QUEUE, on_the_page("recovers_first")),
        (TRANSPORT, on_the_page("quiet_after_failure")),
        (RETIRE, on_the_page("stops_at_the_first_refusal")),
    ];
    for (path, text) in on {
        let source = edited(path, &[]).expect("a file");
        assert!(source.contains(&format!("\n{text}")), "{path}:\n{text}");
    }
}

/// Policy 1 for each edit: a file that could not be read is taken for one that
/// is not there.
#[test]
fn the_settings_file_is_not_replaced_unless_it_was_read() {
    let change = (
        "read_failed {message} → storage_failed {message}",
        "read_failed           → loaded {∅}",
    );
    accepted(SETTINGS, &[]);
    let set = "require set satisfies json_file.reads_before_replacing\n";
    let remove = "require remove satisfies json_file.reads_before_replacing\n";
    accepted(SETTINGS, &[(SETTINGS, &[change, (set, ""), (remove, "")])]);
    let says = "json_file.replace:42: `file_replace` may begin in the state `unread` of the policy `reads_before_replacing` of `set`, which forbids it (`set`:28 calls `replace` in the state `unread` on history [load.loaded, insert.replaced]) [PL6]";
    assert_eq!(refused(SETTINGS, &[(SETTINGS, &[change])]), says);
}

/// The edit of a setting waits for a lock that it takes after it has read the
/// file. Each control on the way there has to be `async`.
const WAITS: [Edit; 3] = [
    (
        SETTINGS,
        &[
            (
                "pub control set(",
                "extern async control file_lock(path: &string) ■ locked uses file.write

pub async control set(",
            ),
            (
                "│ Δ values.insert(key, value): inserted │ replaced
",
                "│ Δ values.insert(key, value): inserted │ replaced
│ Δ await file_lock(path): locked
",
            ),
        ],
    ),
    (
        HTTP,
        &[
            ("pub control route(", "pub async control route("),
            ("Δ dispatch(", "Δ await dispatch("),
            ("pub control dispatch(", "pub async control dispatch("),
            ("Δ handle_endpoint(", "Δ await handle_endpoint("),
            ("control handle_endpoint(", "async control handle_endpoint("),
            ("forward update_setting(", "forward await update_setting("),
            ("control update_setting(", "async control update_setting("),
            ("Δ settings.set(", "Δ await settings.set("),
        ],
    ),
    (SERVER, &[("Δ http.route(", "Δ await http.route(")]),
];

/// Policy 1 for the whole server, whose requests share one file. The change
/// makes two of them lose an update: both read the file, and the second write
/// takes nothing of the first. The policy of `set` holds in each of them.
#[test]
fn no_update_is_lost_between_two_requests() {
    let require = "require start satisfies json_file.reads_before_replacing\n";
    let request = |body: &str| {
        format!(
            "http_receive -> request {{\"PUT\", \"/settings\", {{\"host\" ↦ \"local\", \"content-type\" ↦ \"application/json\"}}, \"{body}\"}}; \
             json_decode -> decoded {{{{\"key\" ↦ \"{body}\", \"value\" ↦ \"1\"}}}}; file_read -> missing"
        )
    };
    let writes = |text: &str| {
        format!(
            "file_lock -> locked; json_encode -> encoded {{\"{text}\"}}; file_replace -> replaced"
        )
    };
    let run = |end: &str| {
        format!(
            "//! run start(\"s\", 0, 2, 1000) with [\
             http_listen -> listening {{http_listener#1, \"local\"}}; \
             http_accept -> accepted {{http_connection#2}}; http_accept -> accepted {{http_connection#3}}; \
             {}; {}; {}; {}; \
             http_send -> sent; http_send -> sent; http_finish -> closed; http_finish -> closed; \
             http_release -> released] waiting [0, 0, 1] => {end}\n",
            request("x"),
            request("y"),
            writes("x alone"),
            writes("y alone"),
        )
    };
    let runs = |edits: &[Edit], end: &str| {
        let source = edited(SERVER, edits).expect("a file");
        let source = format!("{source}\n{}", run(end));
        let report =
            script::check_surface_with_files(SERVER, &source, &mut |path| edited(path, edits));
        assert_eq!(report.failures, Vec::<String>::new());
        assert_eq!(report.runs, 1);
    };
    let [settings, http, (_, server)] = WAITS;
    let free = [server[0], (require, "")];
    let free = [settings, http, (SERVER, &free[..])];
    accepted(SERVER, &free);
    runs(&free, "done completed");
    runs(&WAITS, "stuck X11 E-Begin");
    let said = refused(SERVER, &WAITS);
    let (says, way) = said.split_once(" (`start`:").expect("the way there");
    assert_eq!(
        says,
        "json_file.replace:42: `file_replace` may begin in the state `unread` of the policy `reads_before_replacing` of `start`, which forbids it"
    );
    // Each control from the entry to the write, and the turn of the other.
    let steps: Vec<&str> = way.split('`').skip(1).step_by(2).collect();
    let on_the_way = [
        "serve",
        "serve_connection",
        "request",
        "exchange",
        "prepare",
        "http.route",
        "http.dispatch",
        "http.handle_endpoint",
        "http.update_setting",
        "settings.set",
    ];
    for control in on_the_way {
        assert!(steps.contains(&control), "{control}: {said}");
    }
    let turn = "after these turns of tasks (`exchange`:104 leads from `known` to `unread` before it waits) [PL6]";
    assert!(said.ends_with(turn), "{said}");
}

/// Policy 2, for each edit: a request that came too late ends like one whose
/// sender has gone, and a fault closes the connection without a word. The
/// boundary marks its connection, which its work and its contingency lead.
#[test]
fn a_request_is_answered_before_its_connection_is_closed() {
    accepted(SERVER, &[]);
    let free = (LOOPBACK, &[("keeps answers_before_closing ", "")][..]);
    let silent = (
        "timed_out               → ■ prepared {408, \"Request deadline exceeded\", plain, \"\"}",
        "timed_out               → ■ disconnected",
    );
    // No operation of the server faults, so its contingency has no history. It
    // has some here, with an answer owed and with none, as in `test_serve.py`.
    let route = "│ ■ Δ http.route(path, authority, method, target, headers, body)";
    let before = format!("│ ? target = \"/before-send\" → fault \"before\"\n{route}");
    let before = (route, before.as_str());
    let send = "│ ■ Δ await transport.send(~connection, status, body, media, allow): sent │ failed";
    let after = send.replacen("■ ", "", 1) + " → ■\n│ ? status = 404 → fault \"after\"\n│ ■ sent";
    let after = (send, after.as_str());
    let mute = [
        (
            "│ Δ transport.reply_failure(~connection): sent │ unavailable │ failed {message}\n",
            "",
        ),
        ("╞═ reply_failure.failed: emit(message)\n", ""),
    ];
    accepted(SERVER, &[(SERVER, &[before, after])]);
    accepted(SERVER, &[(SERVER, &mute)]);
    accepted(SERVER, &[(SERVER, &[&mute[..], &[after]].concat())]);
    let edits: [(&[(&str, &str)], &str); 2] = [
        (
            &[silent],
            "transport.finish:80: `http_finish` may begin in the state `owed` of the policy `answers_before_closing` of `http_connection`, which forbids it (`serve`:56 spawns `serve_connection` with a `http_connection` in the state `idle` on history [accept_cancellable.accepted] with idle_ms = 0, len(active) = 0, limit = 0, remaining = 1; `serve_connection`:75 supervises `request` with a `http_connection` in the state `idle` on the entry history; `request`:82 runs `finish` with a `http_connection` in the state `owed` on history [exchange.disconnected]) [PL6]",
        ),
        (
            &[&mute[..], &[before]].concat(),
            "transport.close:84: `http_close` may begin in the state `owed` of the policy `answers_before_closing` of `http_connection`, which forbids it (`serve`:56 spawns `serve_connection` with a `http_connection` in the state `idle` on history [accept_cancellable.accepted] with idle_ms = 0, len(active) = 0, limit = 0, remaining = 1; `serve_connection`:75 supervises `request contingency` with a `http_connection` in the state `owed` on the entry history; `request contingency`:90 runs `close` with a `http_connection` in the state `owed` on the entry history) [PL6]",
        ),
    ];
    for (edit, says) in edits {
        accepted(SERVER, &[(SERVER, edit), free]);
        assert_eq!(refused(SERVER, &[(SERVER, edit)]), says);
    }
}

/// Policy 3: a cancelled wait is taken for one that has to be begun again.
/// `serve` spawns a task for each connection.
#[test]
fn nobody_is_accepted_after_a_stop() {
    let again = [
        (
            "cancelled        → □ stopped",
            "cancelled        → ↑ admit(remaining)",
        ),
        ("╞═ stopped\n│ ┆ cancel active\n│\n", ""),
        ("╞═ stopped:   ■ stopped\n", ""),
    ];
    accepted(SERVER, &[]);
    let free = ("require serve satisfies stops_accepting\n", "");
    accepted(SERVER, &[(SERVER, &[&again[..], &[free]].concat())]);
    let says = "transport.accept_cancellable:59: `http_accept` may begin in the state `stopping` of the policy `stops_accepting` of `serve`, which forbids it (`serve`:51 awaits `accept_cancellable` in the state `stopping` on the entry history with idle_ms = 0, len(active) = 0, limit = 0, remaining = 1) [PL6]";
    assert_eq!(refused(SERVER, &[(SERVER, &again)]), says);
}

/// Policy 4: a server that cannot read its log begins with an empty queue. The
/// policy names a control of the program, and the controls below it spawn.
/// `beanstalkd_server.rs` checks the program as it stands.
#[test]
fn a_queue_that_is_empty_for_want_of_its_log_is_not_served() {
    let closes = "\
│   ┆ Δ listener.close(▾socket)
│   ┆ ├ closed → ■ recovery_failed {cause, true}
│   ┆ └ failed → ■ recovery_failed {cause, false}
";
    let goes_on = "\
│   ┆ Δ live.memory(max_job_bytes, 10485760): ready {common, group, limit}
│   ┆ forward await run_server(▾socket, common, ▾group, limit, address)
";
    let says = "service.serve:108: `queue_accept` may begin in the state `starting` of the policy `recovers_first` of `run_configured`, which forbids it (`run_configured`:103 awaits `run_server` in the state `starting` on history [start.failed, memory.ready] with disk = false, file_size = 0, limit = 0, max_job_bytes = 0; `run_server`:116 awaits `serve` in the state `starting` on history [emit.done] with limit = 0) [PL6]";
    assert_eq!(refused(QUEUE, &[(QUEUE, &[(closes, goes_on)])]), says);
}

/// Policy 5, for each edit: the rest of an answer is written although a part of
/// it could not be, or although nobody was there to read it. And a client reads
/// its next command after such an answer. `beanstalkd_server.rs` checks the
/// program as it stands.
#[test]
fn a_connection_that_failed_is_left_alone() {
    accepted(TRANSPORT, &[]);
    let free = ("keeps quiet_after_failure ", "");
    let edits = [
        (
            "│ ║ ├ failed       → ■ failed",
            "│ ║ ├ failed       → ↑ write",
        ),
        (
            "│ ║ ├ disconnected → ■ disconnected",
            "│ ║ ├ disconnected → ↑ write",
        ),
    ];
    let says = "send:41: `queue_write` may begin in the state `down` of the policy `quiet_after_failure` of `queue_connection`, which forbids it [PL6]";
    for edit in edits {
        accepted(TRANSPORT, &[(TRANSPORT, &[edit, free])]);
        assert_eq!(refused(TRANSPORT, &[(TRANSPORT, &[edit])]), says);
    }
    let reads_on = (
        "│ ║ ├ failed        → ■ stop {finish.failed}",
        "│ ║ ├ failed        → ↑ exchange",
    );
    let says = "leases.receive:47: `queue_read` may begin in the state `down` of the policy `transport.quiet_after_failure` of `queue_connection`, which forbids it (`talk`:429 runs `talk_with_log` with a `queue_connection` in the state `up` on the entry history with limit = 0; `talk_with_log`:444 runs `step` with a `queue_connection` in the state `down` on the entry history with limit = 0; `step`:310 runs `frames.read` with a `queue_connection` in the state `down` on the entry history with limit = 0; `frames.read`:78 runs `receive` with a `queue_connection` in the state `down` on history [accepting.running, unread.bytes_left, command_line.incomplete] with capacity = 226, limit = 0) [PL6]";
    assert_eq!(refused(CLIENT, &[(CLIENT, &[reads_on])]), says);
}

/// Policy 6: the loop goes on after a file that stayed.
#[test]
fn no_log_file_is_removed_after_one_that_stayed() {
    accepted(RETIRE, &[]);
    let goes_on = ("└ failed → ■ failed {number, count}", "└ failed");
    let free = ("require retire satisfies stops_at_the_first_refusal\n", "");
    accepted(RETIRE, &[(RETIRE, &[goes_on, free])]);
    let says = "retire:23: `queue_retire` may begin in the state `refused` of the policy `stops_at_the_first_refusal` of `retire`, which forbids it [PL6]";
    assert_eq!(refused(RETIRE, &[(RETIRE, &[goes_on])]), says);
}

/// Policy 7 holds and is refused, so the program does not have it. With the
/// change that the page describes it is accepted.
#[test]
fn a_flag_that_says_what_the_state_says_is_not_seen() {
    let end = "│ s.copies ← copied.none\n│ ■ confirmed\n╵\n";
    let with_policy = format!("{end}\n{}", on_the_page("names_after_contents"));
    let policy = (end, with_policy.as_str());
    let says = "settle:61: `queue_directory_sync` may begin in the state `doubtful` of the policy `names_after_contents` of `settle`, which forbids it [PL6]";
    assert_eq!(refused(SYNC, &[(SYNC, &[policy])]), says);
    let one_loop = "\
│ ↻ closed(at: u32 := first, ok: bool := true)
│ ║ ? waiting ∧ at < current →
│ ║ ┆ Δ queue_segment_sync(at): synced → ↑ closed(at + 1, ok) │ failed → ↑ closed(at + 1, false)
│ ║ Δ queue_writer_sync(file)
│ ║ ├ synced
│ ║ └ failed → ■ failed
│ ║ ? ok → ■ synced
│ ║ ■ failed
";
    let two_loops = "\
│ ↻ closed(at: u32 := first)
│ ║ ? waiting ∧ at < current →
│ ║ ┆ Δ queue_segment_sync(at): synced → ↑ closed(at + 1) │ failed
│ ║ ┆ from := at + 1
│ ║ ┆ □ broken {from}
│ ║ Δ queue_writer_sync(file): synced → ■ synced │ failed → ■ failed
│ ↻ rest(at: u32 := from)
│ ║ ? at < current →
│ ║ ┆ Δ queue_segment_sync(at): synced │ failed
│ ║ ┆ ↑ rest(at + 1)
│ ║ Δ queue_writer_sync(file): synced │ failed
│ ║ ■ failed
";
    accepted(SYNC, &[(SYNC, &[policy, (one_loop, two_loops)])]);
}
