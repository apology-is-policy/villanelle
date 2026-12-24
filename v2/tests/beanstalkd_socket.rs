//! Exercise the connection host on local stream sockets. Each C fixture
//! includes the declarations emitted for the corresponding Rails program.
use std::{fs, process::Command};
use villanelle_v2::{check, codegen, surface};

fn host_test(name: &str, sources: &[&str], expected: &str) {
    fixture(name, sources, None, expected);
}

fn fixture(name: &str, sources: &[&str], link: Option<&str>, expected: &str) {
    let path = link.unwrap_or("applications/beanstalkd/transport.rails");
    let program = surface::elaborate_file(path).unwrap().resolve().unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_queue_{name}_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let exe = dir.join("test");
    for bits in [32, 64] {
        let header = codegen::emit_c_header(&program, bits);
        fs::write(dir.join("module.h"), header).unwrap();
        let module = dir.join("module.ll");
        if link.is_some() {
            fs::write(&module, codegen::emit_llvm(&program, bits).unwrap()).unwrap();
        }
        for opt in ["-O0", "-O2"] {
            let mut compiler = Command::new("clang");
            if link.is_some() {
                compiler
                    .arg("-pthread")
                    .arg("-Wno-override-module")
                    .arg(&module);
            }
            let build = compiler
                .args(["-std=gnu11", "-Wall", "-Wextra", "-Werror", opt, "-I"])
                .arg(&dir)
                .args(["-I", "applications/beanstalkd/host"])
                .arg("applications/settings/host/loopback/signals.c")
                .arg("applications/beanstalkd/host/events.c")
                .args(
                    sources
                        .iter()
                        .map(|file| format!("applications/beanstalkd/host/{file}.c")),
                )
                .arg(format!("tests/beanstalkd/host/{name}_test.c"))
                .arg("-o")
                .arg(&exe)
                .output()
                .unwrap();
            assert!(
                build.status.success(),
                "{}",
                String::from_utf8_lossy(&build.stderr)
            );
            let out = Command::new(&exe).output().unwrap();
            assert!(
                out.status.success(),
                "{name} usize{bits} {opt} {}\n{}",
                out.status,
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(String::from_utf8(out.stdout).unwrap(), expected);
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_connection_closes_once_on_return_unwind_or_refusal() {
    host_test(
        "connection",
        &[],
        "four retirements, eight refusals and two departed peers\n",
    );
}

#[test]
fn withdrawing_a_read_leaves_the_next_byte_for_a_later_request() {
    host_test(
        "read",
        &["connection"],
        "withdrawal, sixteen reads, EOF and eight refusals\n",
    );
}

#[test]
fn the_socket_writes_a_prefix_of_the_three_views_only_on_completion() {
    host_test(
        "write",
        &["connection"],
        "withdrawal, five writes, one wait for room and ten refusals\n",
    );
}

#[test]
fn the_host_selects_a_ready_socket_without_using_the_other_stream() {
    host_test(
        "wait",
        &["connection", "read", "write"],
        "reads, writes, precedence, departures, nested runs and a thousand timers\n",
    );
}

#[test]
fn the_compiled_client_exchanges_binary_jobs_and_errors_with_a_real_peer() {
    fixture(
        "exchange",
        &[
            "connection",
            "read",
            "write",
            "wait",
            "clock",
            "process",
            "drain",
            "alarm",
            "hangup",
            "directory",
            "writer",
            "append",
            "sync",
            "retire",
        ],
        Some("tests/beanstalkd/exchange.rails"),
        "twenty-seven socket exchanges\n",
    );
}

#[test]
fn the_listener_binds_only_loopback_and_releases_a_failed_setup() {
    fixture(
        "listener",
        &[],
        Some("applications/beanstalkd/listener.rails"),
        "loopback bind, collision, reuse, an error of each call and four rests\n",
    );
}

#[test]
fn the_listener_keeps_a_ready_peer_when_a_wait_is_withdrawn() {
    fixture(
        "incoming",
        &["connection", "read", "write", "wait", "listener"],
        Some("tests/beanstalkd/incoming.rails"),
        "three peers, three leavers, withdrawal, cancellation, six rests, retries and refusals\n",
    );
}

#[test]
fn the_producer_can_finish_while_a_peer_is_idle_or_has_not_connected() {
    fixture(
        "peers",
        &[
            "connection",
            "read",
            "write",
            "wait",
            "listener",
            "incoming",
            "clock",
            "process",
            "drain",
            "alarm",
            "hangup",
            "directory",
            "writer",
            "append",
            "sync",
            "retire",
        ],
        Some("tests/beanstalkd/peers.rails"),
        "three two-client exchanges over loopback\n",
    );
}

#[test]
fn the_heap_keeps_the_storage_of_a_large_job_for_the_next_one() {
    host_test(
        "heap",
        &["heap"],
        "the storage of a large job stays for the next one\n",
    );
}

#[test]
fn the_clock_keeps_the_epoch_and_rejects_an_unrepresentable_time() {
    fixture(
        "clock",
        &[],
        Some("tests/beanstalkd/clock.rails"),
        "fixed time, three pairs and eight refusals\n",
    );
}

#[test]
fn the_queue_timer_rechecks_the_clock_and_withdraws_without_completing() {
    fixture(
        "alarm",
        &["connection", "read", "write", "listener", "incoming"],
        Some("tests/beanstalkd/alarm.rails"),
        "six single waits, six groups and two listener races\n",
    );
}

#[test]
fn the_listener_waits_for_a_real_deadline_and_leaves_a_peer_in_the_backlog() {
    fixture(
        "timed",
        &[
            "connection",
            "read",
            "write",
            "wait",
            "listener",
            "incoming",
            "clock",
            "process",
            "drain",
            "alarm",
            "hangup",
            "directory",
            "writer",
            "append",
            "sync",
            "retire",
        ],
        Some("tests/beanstalkd/timed.rails"),
        "a timed poll, two withdrawals and three accepted peers\n",
    );
}

#[test]
fn the_service_collects_completed_clients_and_closes_all_peers_on_admission_failure() {
    fixture(
        "service",
        &[
            "read",
            "write",
            "wait",
            "listener",
            "clock",
            "process",
            "drain",
            "alarm",
            "hangup",
            "directory",
            "writer",
            "append",
            "sync",
            "retire",
        ],
        Some("tests/beanstalkd/service.rails"),
        "five service runs, nine connections closed once\n",
    );
}

#[test]
fn the_queue_cancels_ready_operations_without_transferring_their_payloads() {
    fixture(
        "shutdown",
        &["connection", "wait", "listener", "alarm"],
        Some("tests/beanstalkd/alarm.rails"),
        "two shutdown signals, eight ready operations and six interruptions\n",
    );
}

#[test]
fn the_queue_wakes_if_a_signal_arrives_just_before_poll() {
    fixture(
        "wake",
        &[
            "connection",
            "read",
            "write",
            "listener",
            "incoming",
            "alarm",
        ],
        Some("tests/beanstalkd/alarm.rails"),
        "two stop signals at four points of a wait with and without a timer, one with an answer left\n",
    );
}

#[test]
fn the_process_report_owns_each_field_and_defers_publication_until_the_last_allocation() {
    fixture(
        "process",
        &[],
        Some("applications/beanstalkd/process.rails"),
        "seven startup failures, seven usage failures, four allocation failures and five samples\n",
    );
}

#[test]
fn the_drain_signal_is_sticky_and_independent_of_shutdown() {
    fixture(
        "drain",
        &[],
        Some("applications/beanstalkd/drain.rails"),
        "drain at install, two shutdown signals and three handler failures\n",
    );
}

#[test]
fn the_queue_entry_restores_both_handlers_even_when_one_call_fails() {
    fixture(
        "entry",
        &[
            "connection",
            "read",
            "write",
            "wait",
            "listener",
            "incoming",
            "clock",
            "alarm",
            "process",
            "drain",
            "hangup",
            "directory",
            "writer",
            "append",
            "sync",
            "scan",
            "segment",
            "retire",
        ],
        Some("applications/beanstalkd/server.rails"),
        "seven failed entries and a clean start and stop\n",
    );
}

#[test]
fn the_log_directory_excludes_a_second_writer_until_shutdown() {
    host_test(
        "directory",
        &[],
        "two writers take turns, failed opens and both close errors release their descriptors\n",
    );
}

#[test]
fn the_compiled_scan_reads_an_independent_stream_of_owned_names() {
    fixture(
        "scan",
        &["directory"],
        Some("tests/beanstalkd/log_scan.rails"),
        "two independent scans, four file spellings, fault release and five injected failures\n",
    );
}

#[test]
fn the_log_host_returns_a_whole_segment_only_after_a_successful_close() {
    fixture(
        "segment",
        &["directory"],
        Some("tests/beanstalkd/log_file.rails"),
        "empty, binary, interrupted and short reads, a size limit and failed transfers\n",
    );
}

#[test]
fn the_log_writer_reserves_blocks_and_never_replaces_a_file() {
    fixture(
        "writer",
        &["directory"],
        Some("tests/beanstalkd/log_writer.rails"),
        "exclusive creation, block rounding, trimming, release and failed writes\n",
    );
}

#[test]
fn the_log_writer_keeps_the_prefix_after_a_torn_append() {
    fixture(
        "append",
        &["directory", "writer"],
        Some("tests/beanstalkd/log_append.rails"),
        "full and short appends, capacity checks and 97 cuts before a failed write\n",
    );
}

#[test]
fn the_log_catalog_rescans_the_locked_directory_and_discards_partial_reads() {
    fixture(
        "catalog",
        &["directory"],
        Some("applications/beanstalkd/log_catalog.rails"),
        "13 catalog reads, up to 68 segments, no stream left open\n",
    );
}

#[test]
fn a_half_close_wakes_the_wait_and_leaves_every_input_byte() {
    fixture(
        "end_wait",
        &["connection", "read", "write", "wait", "hangup"],
        Some("tests/beanstalkd/hangup.rails"),
        "six half closes, retained input, one refusal and one complete close\n",
    );
}

#[test]
fn the_worker_withdraws_only_the_losing_operations_in_a_reply_wait() {
    fixture(
        "reply_race",
        &["connection", "read", "write"],
        Some("tests/beanstalkd/reply_wait.rails"),
        "ten ready links, two half closes, three timers and five stops\n",
    );
}

#[test]
fn the_alarm_is_replaced_once_and_quiet_peers_have_no_timer() {
    fixture(
        "live_alarm",
        &[
            "connection",
            "read",
            "write",
            "listener",
            "incoming",
            "process",
            "drain",
            "hangup",
            "directory",
            "writer",
            "append",
            "sync",
            "retire",
        ],
        Some("tests/beanstalkd/active_alarm.rails"),
        "two listener runs, six timers, two withdrawals, four expiries\n",
    );
}

#[test]
fn the_local_listener_keeps_its_name_and_releases_only_its_own_socket() {
    fixture(
        "local",
        &[],
        Some("applications/beanstalkd/listener.rails"),
        "local listener, name limits, collisions, replacement, abandoned names and seventeen fault cases\n",
    );
}

#[test]
fn a_restart_can_hold_four_writers_and_clean_up_every_prefix() {
    fixture(
        "range",
        &["directory"],
        Some("tests/beanstalkd/log_open.rails"),
        "six writer ranges and twelve failures with every descriptor closed\n",
    );
}

#[test]
fn spent_bytes_follow_the_last_complete_record_at_every_interruption() {
    fixture(
        "spend",
        &["directory", "writer"],
        Some("tests/beanstalkd/log_spend.rails"),
        "one put and deletion, 183 interrupted writes and every last complete prefix\n",
    );
}

#[test]
fn the_writer_close_loop_keeps_going_after_real_descriptor_errors() {
    fixture(
        "log_shutdown",
        &["directory"],
        Some("tests/beanstalkd/log_shutdown.rails"),
        "78 shutdowns with every writer closed, counted and checked on disk\n",
    );
}

#[test]
fn two_writes_from_a_live_job_survive_a_directory_restart() {
    fixture(
        "log_history_read",
        &["directory", "writer", "append", "scan", "segment"],
        Some("tests/beanstalkd/log_history_read.rails"),
        "27 two-file histories and 81 recovered clients under a fresh lock\n",
    );
}

#[test]
fn one_log_file_books_both_writes_and_keeps_the_last_complete_record() {
    fixture(
        "log_same_file",
        &["directory", "writer"],
        Some("tests/beanstalkd/log_same_file.rails"),
        "567 histories checked at seven file limits with either final byte refused\n",
    );
}

#[test]
fn job_writes_rotate_real_files_and_trim_to_the_last_complete_record() {
    fixture(
        "log_real_rotate",
        &["directory", "writer"],
        Some("tests/beanstalkd/log_real_rotate.rails"),
        "1071 histories checked on disk with rotation, transfer and deletion after either\n",
    );
}

#[test]
fn rotating_log_recovers_the_last_published_job_after_either_transfer() {
    fixture(
        "log_real_restart",
        &["directory", "writer", "scan", "segment"],
        Some("tests/beanstalkd/log_real_restart.rails"),
        "765 restarts after real bookings, 2295 clients under a fresh lock\n",
    );
}

#[test]
fn real_writers_cross_the_split_threshold_and_rebook_every_deletion() {
    fixture(
        "log_real_advance",
        &["directory", "append"],
        Some("tests/beanstalkd/log_real_advance.rails"),
        "475 advances including 24 open failures with errors throughout cleanup\n",
    );
}

#[test]
fn the_first_writer_is_opened_only_after_a_locked_replay_and_one_clock_sample() {
    fixture(
        "log_real_start",
        &["directory", "writer", "segment", "scan"],
        Some("tests/beanstalkd/log_ready.rails"),
        "168 locked starts with replay, deadlines, reservations and open failures\n",
    );
}

#[test]
fn recover_and_append_the_first_job_then_reopen_both_generations() {
    fixture(
        "log_real_put",
        &["directory", "writer", "segment", "scan", "clock"],
        Some("tests/beanstalkd/log_real_put.rails"),
        "70 first puts after replay and 266 fresh views of the files\n",
    );
}

#[test]
fn write_two_uploads_under_both_scheduler_choices_and_both_spawn_orders() {
    fixture(
        "log_clients_disk",
        &["directory", "writer", "clock", "sync", "retire"],
        Some("tests/beanstalkd/log_clients.rails"),
        "132 two-client histories with both task choices and both spawn orders\n",
    );
}

#[test]
fn a_failed_deletion_reappears_only_when_a_new_reader_reopens_the_files() {
    fixture(
        "log_real_delete",
        &["directory", "writer", "segment", "scan", "clock"],
        Some("tests/beanstalkd/log_real_delete.rails"),
        "290 deletions after replay and 1130 fresh views of the files\n",
    );
}

#[test]
fn the_last_client_can_delete_first_without_moving_another_owners_ledger() {
    fixture(
        "log_delete_clients",
        &["directory", "writer", "clock", "sync", "retire"],
        Some("tests/beanstalkd/log_delete_clients.rails"),
        "160 deletion races with both task choices and both spawn orders\n",
    );
}

#[test]
fn a_held_job_keeps_its_claim_when_an_update_cannot_be_booked() {
    fixture(
        "log_alter",
        &["directory", "writer", "clock", "sync", "retire"],
        Some("tests/beanstalkd/log_alter.rails"),
        "148 changes of a held job with booking and append failures\n",
    );
}

#[test]
fn a_kick_has_a_record_before_a_waiter_receives_the_job() {
    fixture(
        "log_dispatch",
        &["directory", "writer", "sync", "retire"],
        Some("tests/beanstalkd/log_dispatch.rails"),
        "400 kicks with two waiting clients and a guard on each record\n",
    );
}

#[test]
fn the_listener_shares_one_journal_across_a_producer_and_a_waiting_worker() {
    fixture(
        "log_service",
        &[
            "wait",
            "listener",
            "process",
            "drain",
            "alarm",
            "hangup",
            "directory",
            "sync",
            "retire",
        ],
        Some("tests/beanstalkd/log_service.rails"),
        "16 runs with two clients and a shared journal, 32 sockets closed\n",
    );
}

#[test]
fn a_failed_restart_reports_the_cause_and_every_cleanup_error() {
    fixture(
        "log_entry",
        &[
            "connection",
            "read",
            "write",
            "wait",
            "incoming",
            "clock",
            "alarm",
            "process",
            "drain",
            "hangup",
            "heap",
            "directory",
            "writer",
            "append",
            "sync",
            "scan",
            "segment",
            "retire",
        ],
        Some("applications/beanstalkd/server.rails"),
        "80 queue entries kept the launch and cleanup results in order\n",
    );
}

#[test]
fn a_failed_sync_keeps_the_interrupted_calls_and_the_selected_file_distinct() {
    fixture(
        "log_sync",
        &["directory", "writer"],
        Some("tests/beanstalkd/log_sync.rails"),
        "120 pairs of sync decisions across two open files\n",
    );
}

#[test]
fn the_listener_syncs_after_the_selected_interval_on_both_sockets() {
    fixture(
        "log_interval",
        &[
            "listener",
            "read",
            "write",
            "incoming",
            "alarm",
            "process",
            "drain",
            "hangup",
            "heap",
            "directory",
            "writer",
            "scan",
            "segment",
            "retire",
        ],
        Some("applications/beanstalkd/server.rails"),
        "32 listener runs checked the sync calls after five writes\n",
    );
}

#[test]
fn stop_removing_files_at_the_first_failed_unlink() {
    fixture(
        "log_retire",
        &["directory"],
        Some("tests/beanstalkd/log_retire.rails"),
        "22 file histories, 15 retries, one gap and rejected names\n",
    );
}
