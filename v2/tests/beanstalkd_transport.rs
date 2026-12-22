//! Exercise the asynchronous queue transport against the host replies in
//! each script. Every case fixes the complete trace as well as the end.
use villanelle_v2::{check, codegen, differential, host, script, surface};

fn check_transport(path: &str, source: &str, count: usize) {
    let report = script::check_surface_file(path, source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (count, count));
    let cases: Vec<_> = source
        .lines()
        .filter(|s| s.starts_with("//! run "))
        .collect();
    assert_eq!(cases.len(), count);
    assert!(cases.iter().all(|s| s.contains(" trace [")));
    let module = surface::elaborate_file(path).unwrap();
    let (program, runs) = script::native_surface_runs(&module, source).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    assert_eq!(runs.len(), count);
    let mut reference = Vec::new();
    for bits in [32, 64] {
        let mut expected = Vec::new();
        for (case, run) in cases.iter().zip(&runs) {
            let mut replies = host::Scheduled::new(host::Script {
                answers: run.answers.clone().into(),
            });
            replies.turns = run.turns.clone().into();
            replies.waiting = run.waiting.clone().into();
            replies.cancel_at_turn = run.cancel_at_turn;
            let result = differential::compare(
                &program,
                &run.entry,
                run.arguments.clone(),
                &mut replies,
                &run.config(bits),
            );
            assert_eq!(result.verdict, differential::Verdict::Same, "{case}");
            assert!(replies.inner.answers.is_empty(), "{case}");
            let (end, _) = case
                .split_once(" => ")
                .unwrap()
                .1
                .split_once(" trace [")
                .unwrap();
            assert_eq!(result.oracle.end.to_string(), end, "{bits} bits, {case}");
            expected.push((result.oracle.end.to_string(), result.oracle.trace));
        }
        for level in [0, 2] {
            let native = codegen::run_native_batch(&program, &runs, bits, level).unwrap();
            assert_eq!(native.len(), count);
            for (i, ((end, trace), (want, events))) in native.iter().zip(&expected).enumerate() {
                assert_eq!(
                    (&end.to_string(), trace),
                    (want, events),
                    "case {i}, {bits} bits, -O{level}"
                );
            }
        }
        if bits == 32 {
            reference = expected;
        } else {
            assert_eq!(expected, reference, "different ends or traces by width");
        }
    }
}

#[test]
fn the_sender_retries_only_the_unsent_bytes_and_closes_once() {
    check_transport(
        "tests/beanstalkd/send.rails",
        include_str!("beanstalkd/send.rails"),
        15,
    );
}

#[test]
fn a_refill_preserves_the_unread_suffix_and_obeys_the_limit() {
    check_transport(
        "tests/beanstalkd/receive.rails",
        include_str!("beanstalkd/receive.rails"),
        20,
    );
}

#[test]
fn recovery_skips_an_entire_line_or_body_and_leaves_the_next_command() {
    check_transport(
        "tests/beanstalkd/recovery.rails",
        include_str!("beanstalkd/recovery.rails"),
        13,
    );
}

#[test]
fn the_reader_lends_one_request_or_consumes_one_rejected_frame() {
    check_transport(
        "tests/beanstalkd/pipelined.rails",
        include_str!("beanstalkd/pipelined.rails"),
        241,
    );
}

#[test]
fn pipelined_puts_and_peeks_send_every_byte_before_the_next_reply() {
    check_transport(
        "tests/beanstalkd/exchange.rails",
        include_str!("beanstalkd/exchange.rails"),
        120,
    );
}

#[test]
fn the_listener_reports_the_bound_port_and_consumes_only_a_live_socket() {
    check_transport(
        "tests/beanstalkd/listener.rails",
        include_str!("beanstalkd/listener.rails"),
        12,
    );
}

#[test]
fn an_accept_can_retry_or_be_cancelled_before_the_peer_transfers() {
    check_transport(
        "tests/beanstalkd/incoming.rails",
        include_str!("beanstalkd/incoming.rails"),
        10,
    );
}

#[test]
fn the_shared_queue_retains_a_reply_while_another_task_reuses_the_slot() {
    check_transport(
        "tests/beanstalkd/connections.rails",
        include_str!("beanstalkd/connections.rails"),
        28,
    );
}

#[test]
fn the_two_connection_tasks_share_jobs_across_pending_reads_and_writes() {
    check_transport(
        "tests/beanstalkd/peers.rails",
        include_str!("beanstalkd/peers.rails"),
        16,
    );
}

#[test]
fn the_live_clock_observes_each_sample_and_the_fixed_clock_skips_the_host() {
    check_transport(
        "tests/beanstalkd/clock.rails",
        include_str!("beanstalkd/clock.rails"),
        6,
    );
}

#[test]
fn the_shared_queue_kicks_a_single_id_or_a_bounded_batch_from_one_source() {
    check_transport(
        "tests/beanstalkd/kicks.rails",
        include_str!("beanstalkd/kicks.rails"),
        15,
    );
}

#[test]
fn an_accept_retry_keeps_the_deadline_and_a_timer_cannot_report_early() {
    check_transport(
        "tests/beanstalkd/alarm.rails",
        include_str!("beanstalkd/alarm.rails"),
        19,
    );
}

#[test]
fn the_idle_listener_runs_due_jobs_and_retains_the_accept_loop() {
    check_transport(
        "tests/beanstalkd/timed.rails",
        include_str!("beanstalkd/timed.rails"),
        18,
    );
}

#[test]
fn the_listener_reaps_workers_while_accepting_and_drains_them_on_exit() {
    check_transport(
        "tests/beanstalkd/service.rails",
        include_str!("beanstalkd/service.rails"),
        66,
    );
}

#[test]
fn the_queue_server_reports_its_bound_port_and_always_closes_the_listener() {
    check_transport(
        "tests/beanstalkd/server.rails",
        include_str!("beanstalkd/server.rails"),
        19,
    );
}

#[test]
fn the_client_spends_one_id_per_valid_header_and_returns_abandoned_slots() {
    check_transport(
        "tests/beanstalkd/queued.rails",
        include_str!("beanstalkd/queued.rails"),
        18,
    );
}

#[test]
fn the_three_tube_queries_preserve_bytes_and_wait_for_the_whole_reply() {
    check_transport(
        "tests/beanstalkd/tube_commands.rails",
        include_str!("beanstalkd/tube_commands.rails"),
        46,
    );
}

#[test]
fn a_report_uses_one_sample_and_an_owned_snapshot_before_the_next_write() {
    check_transport(
        "tests/beanstalkd/reports.rails",
        include_str!("beanstalkd/reports.rails"),
        15,
    );
}

#[test]
fn a_connection_counts_once_and_releases_the_socket_on_every_exit() {
    check_transport(
        "tests/beanstalkd/clients.rails",
        include_str!("beanstalkd/clients.rails"),
        24,
    );
}

#[test]
fn a_tube_query_reads_one_snapshot_and_sends_the_whole_document() {
    check_transport(
        "tests/beanstalkd/tube_reports.rails",
        include_str!("beanstalkd/tube_reports.rails"),
        19,
    );
}

#[test]
fn a_connection_and_its_tube_join_and_leave_together() {
    check_transport(
        "tests/beanstalkd/visitors.rails",
        include_str!("beanstalkd/visitors.rails"),
        32,
    );
}

#[test]
fn only_an_accepted_put_header_makes_the_peer_a_producer() {
    check_transport(
        "tests/beanstalkd/accounting.rails",
        include_str!("beanstalkd/accounting.rails"),
        20,
    );
}

#[test]
fn the_process_returns_a_whole_sample_or_no_fields() {
    check_transport(
        "tests/beanstalkd/process.rails",
        include_str!("beanstalkd/process.rails"),
        14,
    );
}

#[test]
fn a_server_report_counts_its_own_request_and_checks_process_data() {
    check_transport(
        "tests/beanstalkd/server_reports.rails",
        include_str!("beanstalkd/server_reports.rails"),
        18,
    );
}

#[test]
fn the_drain_flag_is_sampled_again_on_each_read() {
    check_transport(
        "tests/beanstalkd/drain.rails",
        include_str!("beanstalkd/drain.rails"),
        3,
    );
}

#[test]
fn drain_mode_returns_the_upload_slot_after_the_trailer_and_before_the_reply() {
    check_transport(
        "tests/beanstalkd/draining.rails",
        include_str!("beanstalkd/draining.rails"),
        16,
    );
}

#[test]
fn the_directory_reader_returns_one_useful_name_and_closes_on_every_path() {
    check_transport(
        "tests/beanstalkd/log_scan.rails",
        include_str!("beanstalkd/log_scan.rails"),
        25,
    );
}

#[test]
fn reading_one_segment_checks_the_filename_and_its_own_byte_limit() {
    check_transport(
        "tests/beanstalkd/log_file.rails",
        include_str!("beanstalkd/log_file.rails"),
        17,
    );
}

#[test]
fn the_replay_keeps_the_file_number_and_reports_an_offset_on_bad_data() {
    check_transport(
        "tests/beanstalkd/replay_file.rails",
        include_str!("beanstalkd/replay_file.rails"),
        25,
    );
}

#[test]
fn a_writer_checks_its_physical_limit_and_closes_on_both_paths() {
    check_transport(
        "tests/beanstalkd/log_writer.rails",
        include_str!("beanstalkd/log_writer.rails"),
        21,
    );
}

#[test]
fn a_short_update_writes_neither_body_nor_trailer() {
    check_transport(
        "tests/beanstalkd/log_append.rails",
        include_str!("beanstalkd/log_append.rails"),
        27,
    );
}

#[test]
fn a_header_outlives_the_writer_that_last_used_it() {
    check_transport(
        "tests/beanstalkd/log_reuse.rails",
        include_str!("beanstalkd/log_reuse.rails"),
        34,
    );
}

#[test]
fn a_catalog_uses_all_names_and_closes_the_stream_before_it_orders_the_numbers() {
    check_transport(
        "tests/beanstalkd/log_catalog.rails",
        include_str!("beanstalkd/log_catalog.rails"),
        59,
    );
}

#[test]
fn a_later_file_can_move_or_remove_a_job_and_stops_replay_on_the_first_error() {
    check_transport(
        "tests/beanstalkd/log_recovery.rails",
        include_str!("beanstalkd/log_recovery.rails"),
        55,
    );
}

#[test]
fn closing_the_scan_precedes_every_segment_and_only_a_full_replay_installs_the_queues() {
    check_transport(
        "tests/beanstalkd/log_start.rails",
        include_str!("beanstalkd/log_start.rails"),
        35,
    );
}

#[test]
fn expire_reservations_during_a_socket_read() {
    check_transport(
        "tests/beanstalkd/lease.rails",
        include_str!("beanstalkd/lease.rails"),
        54,
    );
}

#[test]
fn resume_the_exact_reserved_bytes_after_expiry() {
    check_transport(
        "tests/beanstalkd/lease_write.rails",
        include_str!("beanstalkd/lease_write.rails"),
        68,
    );
}

#[test]
fn a_reply_and_a_disconnect_observe_the_same_reservations() {
    check_transport(
        "tests/beanstalkd/lease_peer.rails",
        include_str!("beanstalkd/lease_peer.rails"),
        57,
    );
}

#[test]
fn the_client_reserves_a_job_by_id_across_a_pause() {
    check_transport(
        "tests/beanstalkd/claims.rails",
        include_str!("beanstalkd/claims.rails"),
        119,
    );
}

#[test]
fn a_hangup_closes_the_wait_without_consuming_the_connection() {
    check_transport(
        "tests/beanstalkd/hangup.rails",
        include_str!("beanstalkd/hangup.rails"),
        12,
    );
}

#[test]
fn the_worker_keeps_the_receiver_until_it_recovers_its_claims() {
    check_transport(
        "tests/beanstalkd/reply_wait.rails",
        include_str!("beanstalkd/reply_wait.rails"),
        100,
    );
}

#[test]
fn a_second_task_finishes_the_request_while_the_worker_waits() {
    check_transport(
        "tests/beanstalkd/waiter_task.rails",
        include_str!("beanstalkd/waiter_task.rails"),
        118,
    );
}

#[test]
fn the_client_signals_an_earlier_deadline_before_writing() {
    check_transport(
        "tests/beanstalkd/client_alarm.rails",
        include_str!("beanstalkd/client_alarm.rails"),
        61,
    );
}

#[test]
fn the_listener_observes_delays_and_pauses_while_clients_are_active() {
    check_transport(
        "tests/beanstalkd/active_alarm.rails",
        include_str!("beanstalkd/active_alarm.rails"),
        143,
    );
}

#[test]
fn each_reservation_recovers_its_ledger_before_the_worker_replies() {
    check_transport(
        "tests/beanstalkd/reserve_next.rails",
        include_str!("beanstalkd/reserve_next.rails"),
        168,
    );
}

#[test]
fn the_producer_can_post_before_or_after_the_worker_enters_the_line() {
    check_transport(
        "tests/beanstalkd/reserve_task.rails",
        include_str!("beanstalkd/reserve_task.rails"),
        124,
    );
}

#[test]
fn the_peer_keeps_its_admission_ticket_until_the_socket_closes() {
    check_transport(
        "tests/beanstalkd/client_seat.rails",
        include_str!("beanstalkd/client_seat.rails"),
        80,
    );
}

#[test]
fn the_service_counts_a_leftover_wait_alongside_worker_failures() {
    check_transport(
        "tests/beanstalkd/wait_shutdown.rails",
        include_str!("beanstalkd/wait_shutdown.rails"),
        98,
    );
}

#[test]
fn disconnect_reads_one_clock_only_for_a_possible_delivery() {
    check_transport(
        "tests/beanstalkd/wake_depart.rails",
        include_str!("beanstalkd/wake_depart.rails"),
        107,
    );
}

#[test]
fn a_stalled_transfer_stops_admission_and_closes_every_client() {
    check_transport(
        "tests/beanstalkd/transfer_failure.rails",
        include_str!("beanstalkd/transfer_failure.rails"),
        136,
    );
}

#[test]
fn expiry_hands_off_jobs_between_partial_writes_and_during_reads() {
    check_transport(
        "tests/beanstalkd/wake_io.rails",
        include_str!("beanstalkd/wake_io.rails"),
        160,
    );
}

#[test]
fn commands_offer_each_new_job_before_acknowledging_the_writer() {
    check_transport(
        "tests/beanstalkd/wake_command.rails",
        include_str!("beanstalkd/wake_command.rails"),
        96,
    );
}

#[test]
fn the_listener_offers_due_jobs_while_the_producer_is_still_writing() {
    check_transport(
        "tests/beanstalkd/service_delivery.rails",
        include_str!("beanstalkd/service_delivery.rails"),
        164,
    );
}

#[test]
fn a_tube_can_be_replaced_between_name_probes() {
    check_transport(
        "../experiments/collections_review/tube_names/churn.rails",
        include_str!("../../experiments/collections_review/tube_names/churn.rails"),
        106,
    );
}

#[test]
fn a_job_reply_keeps_its_tube_until_the_last_write_or_the_peer_closes() {
    check_transport(
        "tests/beanstalkd/writing.rails",
        include_str!("beanstalkd/writing.rails"),
        165,
    );
}

#[test]
fn a_peek_charges_the_source_tube_even_when_the_client_uses_another() {
    check_transport(
        "tests/beanstalkd/tube_peek.rails",
        include_str!("beanstalkd/tube_peek.rails"),
        110,
    );
}

#[test]
fn explicit_reservations_charge_the_tube_that_supplied_the_job() {
    check_transport(
        "tests/beanstalkd/tube_claim.rails",
        include_str!("beanstalkd/tube_claim.rails"),
        134,
    );
}

#[test]
fn disconnect_with_named_tubes_returns_claims_before_releasing_watches() {
    check_transport(
        "tests/beanstalkd/tube_close.rails",
        include_str!("beanstalkd/tube_close.rails"),
        164,
    );
}

#[test]
fn a_bounded_kick_stays_on_the_selected_tube_and_source_queue() {
    check_transport(
        "tests/beanstalkd/tube_kick.rails",
        include_str!("beanstalkd/tube_kick.rails"),
        140,
    );
}

#[test]
fn a_parked_worker_recovers_its_ledger_and_the_delivering_tube() {
    check_transport(
        "tests/beanstalkd/group_wake.rails",
        include_str!("beanstalkd/group_wake.rails"),
        207,
    );
}

#[test]
fn reserve_pins_the_delivering_tube_while_writing_and_on_disconnect() {
    check_transport(
        "tests/beanstalkd/group_work.rails",
        include_str!("beanstalkd/group_work.rails"),
        168,
    );
}

#[test]
fn returning_jobs_checks_waiters_outside_the_default_tube_before_sampling_time() {
    check_transport(
        "tests/beanstalkd/group_sample.rails",
        include_str!("beanstalkd/group_sample.rails"),
        114,
    );
}

#[test]
fn a_pause_names_its_own_tube_and_a_miss_does_not_consult_the_clock() {
    check_transport(
        "tests/beanstalkd/group_wire.rails",
        include_str!("beanstalkd/group_wire.rails"),
        194,
    );
}

#[test]
fn a_client_can_select_list_and_report_tubes_kept_by_another_client() {
    check_transport(
        "tests/beanstalkd/group_pick.rails",
        include_str!("beanstalkd/group_pick.rails"),
        156,
    );
}

#[test]
fn a_command_can_create_a_tube_and_retire_it_even_after_a_failed_reply() {
    check_transport(
        "tests/beanstalkd/group_error.rails",
        include_str!("beanstalkd/group_error.rails"),
        198,
    );
}

#[test]
fn scheduling_work_and_final_digest_use_the_same_events_with_or_without_the_meter() {
    check_transport(
        "../experiments/collections_review/tube_heads/heads.rails",
        include_str!("../../experiments/collections_review/tube_heads/heads.rails"),
        124,
    );
}

#[test]
fn crossing_the_threshold_preserves_both_observations_and_the_timing_window() {
    check_transport(
        "../experiments/collections_review/tube_heads/swing.rails",
        include_str!("../../experiments/collections_review/tube_heads/swing.rails"),
        183,
    );
}

#[test]
fn population_windows_cover_creation_or_retirement_and_preserve_the_remaining_tubes() {
    check_transport(
        "../experiments/collections_review/tube_heads/population.rails",
        include_str!("../../experiments/collections_review/tube_heads/population.rails"),
        189,
    );
}

#[test]
fn the_file_listener_announces_readiness_and_closes_after_the_workers() {
    check_transport(
        "tests/beanstalkd/local.rails",
        include_str!("beanstalkd/local.rails"),
        24,
    );
}

#[test]
fn read_named_jobs_from_ordered_files_and_stop_at_the_first_bad_frame() {
    check_transport(
        "tests/beanstalkd/log_loader.rails",
        include_str!("beanstalkd/log_loader.rails"),
        63,
    );
}

#[test]
fn discover_the_last_writer_and_recover_all_tubes_before_placing_jobs() {
    check_transport(
        "tests/beanstalkd/log_restart.rails",
        include_str!("beanstalkd/log_restart.rails"),
        60,
    );
}

#[test]
fn each_recovered_name_refers_to_its_own_queue_and_exactly_one_ready_job() {
    check_transport(
        "tests/beanstalkd/log_index.rails",
        include_str!("beanstalkd/log_index.rails"),
        37,
    );
}

#[test]
fn the_oldest_live_body_can_be_in_file_zero_and_must_precede_the_writer() {
    check_transport(
        "tests/beanstalkd/log_oldest.rails",
        include_str!("beanstalkd/log_oldest.rails"),
        79,
    );
}

#[test]
fn first_client_can_read_bodies_and_counts_across_both_log_versions() {
    check_transport(
        "tests/beanstalkd/log_session.rails",
        include_str!("beanstalkd/log_session.rails"),
        88,
    );
}

#[test]
fn each_initial_log_writer_must_fall_in_the_range_before_creation() {
    check_transport(
        "tests/beanstalkd/log_open.rails",
        include_str!("beanstalkd/log_open.rails"),
        210,
    );
}

#[test]
fn each_log_writer_slot_keeps_its_position_through_reservations() {
    check_transport(
        "tests/beanstalkd/log_slot.rails",
        include_str!("beanstalkd/log_slot.rails"),
        113,
    );
}

#[test]
fn the_log_slot_spends_only_after_a_whole_write() {
    check_transport(
        "tests/beanstalkd/log_spend.rails",
        include_str!("beanstalkd/log_spend.rails"),
        117,
    );
}

#[test]
fn a_failed_close_does_not_stop_later_writers_from_closing() {
    check_transport(
        "tests/beanstalkd/log_shutdown.rails",
        include_str!("beanstalkd/log_shutdown.rails"),
        94,
    );
}

#[test]
fn a_job_changes_its_body_source_only_after_a_full_write_succeeds() {
    check_transport(
        "tests/beanstalkd/log_publish.rails",
        include_str!("beanstalkd/log_publish.rails"),
        67,
    );
}

#[test]
fn a_second_log_writer_uses_the_same_job_and_keeps_the_first_body_for_updates() {
    check_transport(
        "tests/beanstalkd/log_history.rails",
        include_str!("beanstalkd/log_history.rails"),
        47,
    );
}

#[test]
fn only_the_current_log_writer_can_have_data_when_booking_space() {
    check_transport(
        "tests/beanstalkd/log_booking.rails",
        include_str!("beanstalkd/log_booking.rails"),
        95,
    );
}

#[test]
fn an_append_in_the_current_file_commits_the_booking_only_after_success() {
    check_transport(
        "tests/beanstalkd/log_current.rails",
        include_str!("beanstalkd/log_current.rails"),
        104,
    );
}

#[test]
fn restore_all_open_log_writers_and_close_the_prefix_on_failure() {
    check_transport(
        "tests/beanstalkd/log_writers.rails",
        include_str!("beanstalkd/log_writers.rails"),
        97,
    );
}

#[test]
fn book_the_whole_charge_at_the_tail_or_open_one_writer() {
    check_transport(
        "tests/beanstalkd/log_tail.rails",
        include_str!("beanstalkd/log_tail.rails"),
        110,
    );
}

#[test]
fn rotation_consumes_the_current_writer_only_after_moving_every_reservation() {
    check_transport(
        "tests/beanstalkd/log_rotate.rails",
        include_str!("beanstalkd/log_rotate.rails"),
        88,
    );
}

#[test]
fn move_each_short_reservation_to_the_tail_before_rotating() {
    check_transport(
        "tests/beanstalkd/log_reach.rails",
        include_str!("beanstalkd/log_reach.rails"),
        79,
    );
}

#[path = "beanstalkd/log_prefix.rs"]
mod log_prefix;

#[test]
fn choose_a_split_only_for_two_or_more_moves_on_a_long_range() {
    check_transport(
        "tests/beanstalkd/log_prefix.rails",
        &log_prefix::plans(),
        30,
    );
}

#[test]
fn finish_the_split_prefix_after_a_transfer_or_close_error() {
    check_transport(
        "tests/beanstalkd/log_split.rails",
        &log_prefix::transfers(),
        38,
    );
}

#[test]
fn repair_the_current_and_charged_files_with_a_header_only_tail() {
    check_transport(
        "tests/beanstalkd/log_repair.rails",
        include_str!("beanstalkd/log_repair.rails"),
        107,
    );
}

#[test]
fn reserve_a_change_across_log_files_and_use_the_next_deletion_charge() {
    check_transport(
        "tests/beanstalkd/log_settle.rails",
        include_str!("beanstalkd/log_settle.rails"),
        161,
    );
}

#[test]
fn write_one_job_after_rebooking_and_repairing_open_log_files() {
    check_transport(
        "tests/beanstalkd/log_commit.rails",
        include_str!("beanstalkd/log_commit.rails"),
        73,
    );
}

#[test]
fn restart_opens_every_reserved_log_writer_before_publishing_the_queue() {
    check_transport(
        "tests/beanstalkd/log_activate.rails",
        include_str!("beanstalkd/log_activate.rails"),
        146,
    );
}

#[test]
fn restart_reads_the_clock_between_the_last_segment_and_the_first_writer() {
    check_transport(
        "tests/beanstalkd/log_ready.rails",
        include_str!("beanstalkd/log_ready.rails"),
        60,
    );
}

#[test]
fn reserve_the_pending_upload_before_making_its_ticket_live() {
    check_transport(
        "tests/beanstalkd/log_upload.rails",
        include_str!("beanstalkd/log_upload.rails"),
        71,
    );
}

#[test]
fn publish_after_charging_the_log_and_report_success_only_after_the_append() {
    check_transport(
        "tests/beanstalkd/log_insert.rails",
        include_str!("beanstalkd/log_insert.rails"),
        120,
    );
}

#[test]
fn remember_the_first_writer_failure_across_a_second_upload_attempt() {
    check_transport(
        "tests/beanstalkd/log_journal.rails",
        include_str!("beanstalkd/log_journal.rails"),
        113,
    );
}

#[test]
fn two_producers_share_one_header_and_the_first_failed_append() {
    check_transport(
        "tests/beanstalkd/log_clients.rails",
        include_str!("beanstalkd/log_clients.rails"),
        80,
    );
}

#[test]
fn a_deletion_spends_one_reservation_and_writes_the_removed_record() {
    check_transport(
        "tests/beanstalkd/log_delete.rails",
        include_str!("beanstalkd/log_delete.rails"),
        77,
    );
}

#[test]
fn puts_and_deletions_keep_the_cause_of_the_first_journal_failure() {
    check_transport(
        "tests/beanstalkd/log_sequence.rails",
        include_str!("beanstalkd/log_sequence.rails"),
        56,
    );
}

#[test]
fn two_clients_share_one_journal_while_a_body_or_reservation_changes_hands() {
    check_transport(
        "tests/beanstalkd/log_delete_clients.rails",
        include_str!("beanstalkd/log_delete_clients.rails"),
        92,
    );
}

#[test]
fn a_delayed_release_or_burial_reserves_one_short_update() {
    check_transport(
        "tests/beanstalkd/log_claim_update.rails",
        include_str!("beanstalkd/log_claim_update.rails"),
        157,
    );
}

#[test]
fn a_failed_change_stops_later_touches_and_deletions() {
    check_transport(
        "tests/beanstalkd/log_alter.rails",
        include_str!("beanstalkd/log_alter.rails"),
        133,
    );
}

/// Two jobs, a change of one, a deletion and a third job in the free slot. The
/// sizes in the file are worked out by hand.
#[test]
fn each_record_of_a_server_is_charged_to_its_job_or_ends_the_charge() {
    check_transport(
        "tests/beanstalkd/log_listed.rails",
        include_str!("beanstalkd/log_listed.rails"),
        16,
    );
}

#[test]
fn a_batch_writes_only_the_kicks_from_its_selected_queue() {
    check_transport(
        "tests/beanstalkd/log_batch.rails",
        include_str!("beanstalkd/log_batch.rails"),
        81,
    );
}

#[test]
fn each_kick_is_written_before_either_waiter_gets_the_job() {
    check_transport(
        "tests/beanstalkd/log_dispatch.rails",
        include_str!("beanstalkd/log_dispatch.rails"),
        252,
    );
}

#[test]
fn a_stopped_queue_returns_claims_without_offering_another_job() {
    check_transport(
        "tests/beanstalkd/log_halt.rails",
        include_str!("beanstalkd/log_halt.rails"),
        60,
    );
}

#[test]
fn a_worker_checks_for_a_journal_failure_before_using_the_socket_again() {
    check_transport(
        "tests/beanstalkd/log_stop_io.rails",
        include_str!("beanstalkd/log_stop_io.rails"),
        52,
    );
}

#[test]
fn the_producer_offers_a_job_only_after_the_record_is_written() {
    check_transport(
        "tests/beanstalkd/log_offer.rails",
        include_str!("beanstalkd/log_offer.rails"),
        130,
    );
}

#[test]
fn the_worker_answers_a_change_after_offering_ready_jobs() {
    check_transport(
        "tests/beanstalkd/log_answers.rails",
        include_str!("beanstalkd/log_answers.rails"),
        132,
    );
}

#[test]
fn the_client_replies_only_after_the_logged_change_and_closes_on_writer_failure() {
    check_transport(
        "tests/beanstalkd/log_client.rails",
        include_str!("beanstalkd/log_client.rails"),
        243,
    );
}

#[test]
fn two_clients_share_the_same_log_until_the_last_worker_leaves() {
    check_transport(
        "tests/beanstalkd/log_service.rails",
        include_str!("beanstalkd/log_service.rails"),
        80,
    );
}

#[test]
fn the_service_gets_its_writers_and_queue_only_after_recovery() {
    check_transport(
        "tests/beanstalkd/log_live.rails",
        include_str!("beanstalkd/log_live.rails"),
        83,
    );
}

#[test]
fn the_first_client_finds_every_recovered_tube_and_vacant_slot() {
    check_transport(
        "tests/beanstalkd/log_restored_client.rails",
        include_str!("beanstalkd/log_restored_client.rails"),
        132,
    );
}

#[test]
fn the_listener_waits_for_the_journal_before_announcing_the_address() {
    check_transport(
        "tests/beanstalkd/log_listener.rails",
        include_str!("beanstalkd/log_listener.rails"),
        122,
    );
}

#[test]
fn the_diagnostic_keeps_the_file_and_offset_of_the_first_failure() {
    check_transport(
        "tests/beanstalkd/log_diagnostic.rails",
        include_str!("beanstalkd/log_diagnostic.rails"),
        41,
    );
}

#[test]
fn the_sync_clock_is_checked_only_after_a_write() {
    check_transport(
        "tests/beanstalkd/log_sync.rails",
        include_str!("beanstalkd/log_sync.rails"),
        82,
    );
}

#[test]
fn sync_intervals_include_the_exact_deadline_and_can_be_disabled() {
    check_transport(
        "tests/beanstalkd/log_interval.rails",
        include_str!("beanstalkd/log_interval.rails"),
        147,
    );
}

#[test]
fn a_deletion_from_a_damaged_queue_writes_nothing() {
    check_transport(
        "tests/beanstalkd/log_delete_damage.rails",
        include_str!("beanstalkd/log_delete_damage.rails"),
        8,
    );
}

#[test]
fn a_burial_or_a_delay_in_a_damaged_queue_is_inconsistent() {
    check_transport(
        "tests/beanstalkd/log_change_damage.rails",
        include_str!("beanstalkd/log_change_damage.rails"),
        17,
    );
}

#[test]
fn a_kick_in_a_damaged_queue_blocks_the_journal() {
    check_transport(
        "tests/beanstalkd/log_kick_damage.rails",
        include_str!("beanstalkd/log_kick_damage.rails"),
        68,
    );
}

#[test]
fn a_put_into_a_damaged_queue_is_inconsistent() {
    check_transport(
        "tests/beanstalkd/log_insert_damage.rails",
        include_str!("beanstalkd/log_insert_damage.rails"),
        5,
    );
}

#[test]
fn retire_in_order_and_retry_the_first_file_that_could_not_be_removed() {
    check_transport(
        "tests/beanstalkd/log_retire.rails",
        include_str!("beanstalkd/log_retire.rails"),
        218,
    );
}

#[test]
fn the_restart_inventory_keeps_every_canonical_file_in_replay_order() {
    check_transport(
        "tests/beanstalkd/log_inventory.rails",
        include_str!("beanstalkd/log_inventory.rails"),
        29,
    );
}

#[test]
fn keep_the_read_files_separate_from_open_writers_at_restart() {
    check_transport(
        "tests/beanstalkd/log_start_history.rails",
        include_str!("beanstalkd/log_start_history.rails"),
        31,
    );
}

#[test]
fn keep_the_startup_history_in_the_same_cell_as_the_open_log() {
    check_transport(
        "tests/beanstalkd/log_attached.rails",
        include_str!("beanstalkd/log_attached.rails"),
        16,
    );
}

#[test]
fn keep_the_first_failed_file_and_every_later_file_before_serving() {
    check_transport(
        "tests/beanstalkd/log_start_cleanup.rails",
        include_str!("beanstalkd/log_start_cleanup.rails"),
        26,
    );
}

#[test]
fn publish_a_deferred_cleanup_but_close_the_writers_on_inconsistency() {
    check_transport(
        "tests/beanstalkd/log_admit.rails",
        include_str!("beanstalkd/log_admit.rails"),
        39,
    );
}

#[test]
fn report_the_oldest_file_still_present_and_retry_only_the_suffix() {
    check_transport(
        "tests/beanstalkd/log_retire_report.rails",
        include_str!("beanstalkd/log_retire_report.rails"),
        83,
    );
}

#[test]
fn copy_the_oldest_live_body_using_its_deletion_credit() {
    check_transport(
        "tests/beanstalkd/log_migrate.rails",
        include_str!("beanstalkd/log_migrate.rails"),
        242,
    );
}

#[test]
fn count_the_surviving_prefix_and_each_writer_once_before_copying() {
    check_transport(
        "tests/beanstalkd/log_maintenance.rails",
        include_str!("beanstalkd/log_maintenance.rails"),
        192,
    );
}

#[test]
fn a_running_server_keeps_only_the_files_that_its_jobs_need() {
    check_transport(
        "tests/beanstalkd/log_upkeep.rails",
        include_str!("beanstalkd/log_upkeep.rails"),
        30,
    );
}
