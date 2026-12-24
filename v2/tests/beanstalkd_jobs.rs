//! Exercise job storage, scheduling and ownership from Villanelle clients.
use std::fmt::Write;

#[path = "support/beanstalkd.rs"]
mod beanstalkd;

fn check_client(name: &str, source: &str, count: usize) {
    let cases = source
        .lines()
        .filter(|line| line.starts_with("//! run "))
        .collect::<Vec<_>>()
        .join("\n");
    beanstalkd::check_cases(&format!("tests/beanstalkd/{name}.rails"), &cases, count);
}

#[test]
fn jobs_own_their_data_and_reusing_a_slot_invalidates_the_old_ticket() {
    check_client("jobs", include_str!("beanstalkd/jobs.rails"), 10);
}

#[test]
fn heaps_follow_rank_then_id_and_check_the_ticket_before_removing() {
    check_client("queues", include_str!("beanstalkd/queues.rails"), 8);
}

#[test]
fn delayed_jobs_become_ready_at_the_deadline_and_only_ready_jobs_are_urgent() {
    check_client("schedule", include_str!("beanstalkd/schedule.rails"), 16);
}

#[test]
fn queued_jobs_leave_the_heap_before_their_slots_can_be_reused() {
    check_client("store", include_str!("beanstalkd/store.rails"), 10);
}

#[test]
fn reservations_follow_the_ticket_and_only_the_owner_can_touch_them() {
    check_client("reserve", include_str!("beanstalkd/reserve.rails"), 8);
}

#[test]
fn a_reservation_expires_after_its_deadline_or_ends_on_disconnect() {
    check_client("timeouts", include_str!("beanstalkd/timeouts.rails"), 24);
}

#[test]
fn only_the_owner_can_release_or_delete_a_reserved_job() {
    check_client("release", include_str!("beanstalkd/release.rails"), 11);
}

#[test]
fn a_delayed_kick_can_choose_a_ticket_or_the_earliest_deadline() {
    check_client("kick", include_str!("beanstalkd/kick.rails"), 9);
}

#[test]
fn two_puts_leave_owned_jobs_when_the_reader_drops_its_input() {
    let mut cases = String::new();
    let mut pair = |bytes: &[u8], end: &str| {
        writeln!(cases, "//! run pair({bytes:?}) => done {end}").unwrap();
    };

    pair(
        b"put 4 0 0 4\r\n\0\xff\r\n\r\nput 5 0 4 1\r\nx\r\nquit\r\n",
        "reserved {1, 4, 1000000041, [0, 255, 13, 10], 6}",
    );
    pair(
        b"put 7 0 1 1\r\na\r\nput 2 0 3 2\r\n\xff\0\r\n",
        "reserved {2, 2, 3000000041, [255, 0], 0}",
    );
    pair(
        b"put 8 0 2 0\r\n\r\nput 8 0 1 1\r\nx\r\n",
        "reserved {1, 8, 2000000041, [], 0}",
    );
    pair(
        b"put 1 1 1 1\r\na\r\nput 9 0 1 1\r\nb\r\n",
        "reserved {2, 9, 1000000041, [98], 0}",
    );
    pair(b"put 1 1 1 0\r\n\r\nput 2 1 1 0\r\n\r\n", "empty {}");
    pair(b"put 0 0 1 1\r\nx\r\nput 2 0 1 2\r\nx", "stopped {1}");
    pair(b"put 0 0 1 1\r\nx\r\nquit\r\n", "stopped {1}");
    pair(b"put 0 0 1 5\r\nlarge\r\n", "stopped {0}");
    pair(b"put 0 0 1 1\r\nx!!", "stopped {0}");

    beanstalkd::check_cases("tests/beanstalkd/submit.rails", &cases, 9);
}

#[test]
fn a_pause_delays_waiters_but_still_allows_an_explicit_reservation() {
    check_client("pause", include_str!("beanstalkd/pause.rails"), 14);
}

#[test]
fn buried_jobs_rejoin_at_the_back_and_a_stale_ticket_cannot_unlink_a_replacement() {
    check_client("buried", include_str!("beanstalkd/buried.rails"), 27);
}

#[test]
fn the_pool_unlinks_a_buried_job_before_releasing_its_slot() {
    check_client(
        "buried_pool",
        include_str!("beanstalkd/buried_pool.rails"),
        7,
    );
}

#[test]
fn the_owner_can_bury_a_job_and_bury_it_again_after_an_explicit_claim() {
    check_client("bury", include_str!("beanstalkd/bury.rails"), 10);
}

#[test]
fn kick_by_ticket_can_pass_the_oldest_buried_job() {
    check_client(
        "buried_kick",
        include_str!("beanstalkd/buried_kick.rails"),
        11,
    );
}

#[test]
fn a_batch_of_kicks_keeps_its_original_source_between_reservations() {
    check_client(
        "kick_batch",
        include_str!("beanstalkd/kick_batch.rails"),
        12,
    );
}

#[test]
fn a_peek_owns_the_bytes_even_after_deletion_and_reuse() {
    check_client("peek", include_str!("beanstalkd/peek.rails"), 9);
}

#[test]
fn pipelined_commands_select_a_job_by_the_queue_named_in_the_peek() {
    let mut cases = String::new();
    let mut talk = |bytes: &[u8], end: &str| {
        writeln!(cases, "//! run talk({bytes:?}) => done {end}").unwrap();
    };

    talk(
        b"put 4 0 1 4\r\n\0\xff\r\n\r\nreserve-job 1\r\nbury 1 6\r\npeek-buried\r\nquit\r\n",
        "found {1, [0, 255, 13, 10], 6}",
    );
    talk(
        b"put 1 3 2 1\r\na\r\nreserve-job 1\r\nbury 1 2\r\nkick-job 1\r\npeek-ready\r\n",
        "found {1, [97], 0}",
    );
    talk(
        b"put 4 0 1 1\r\na\r\nput 8 0 1 1\r\nb\r\nreserve-job 2\r\nbury 2 0\r\nkick-job 2\r\npeek-ready\r\n",
        "found {2, [98], 0}",
    );
    talk(
        b"put 4 5 1 1\r\na\r\nput 8 2 1 1\r\nb\r\npeek-delayed\r\n!",
        "found {2, [98], 1}",
    );
    talk(
        b"put 4 5 1 1\r\na\r\nkick-job 1\r\npeek-delayed\r\n",
        "absent {}",
    );
    talk(
        b"put 4 0 1 1\r\na\r\nreserve-job 1\r\npeek-ready\r\n",
        "absent {}",
    );
    talk(b"peek-buried\r\n", "absent {}");
    talk(b"reserve-job 2\r\n", "stopped {0}");
    talk(b"put 4 0 1 1\r\na\r\nbury 1 3\r\n", "stopped {16}");
    talk(b"put 4 0 1 1\r\na\r\nkick-job 1\r\n", "stopped {16}");
    talk(b"put 4 0 1 1\r\na\r\npeek-ready\r", "stopped {16}");
    talk(b"put 4 0 1 1\r\na\r\nquit\r\n", "stopped {16}");
    beanstalkd::check_cases("tests/beanstalkd/commands_pool.rails", cases.trim_end(), 12);
}

#[test]
fn the_safety_margin_wins_even_when_a_late_tick_crosses_both_limits() {
    check_client("wait", include_str!("beanstalkd/wait.rails"), 18);
}

#[test]
fn an_accepted_header_spends_its_id_before_the_body_arrives() {
    check_client("issuing", include_str!("beanstalkd/issuing.rails"), 11);
}

#[test]
fn the_delay_begins_at_completion_and_an_earlier_id_wins_an_equal_priority() {
    check_client("intake", include_str!("beanstalkd/intake.rails"), 13);
}

#[test]
fn job_statistics_read_the_current_queue_deadline_and_counters() {
    check_client("inspect", include_str!("beanstalkd/inspect.rails"), 24);
}

#[test]
fn job_times_truncate_the_signed_difference_even_across_zero() {
    fn seconds(a: i64, b: i64) -> i128 {
        (i128::from(b) - i128::from(a)) / 1_000_000_000
    }

    let mut cases = String::new();
    let stamps = [
        i64::MIN,
        i64::MIN + 1,
        -2_000_000_000,
        -1_000_000_001,
        -1_000_000_000,
        -999_999_999,
        -1,
        0,
        1,
        999_999_999,
        1_000_000_000,
        1_000_000_001,
        2_000_000_000,
        i64::MAX - 1,
        i64::MAX,
    ];
    for a in stamps {
        for b in stamps {
            let span = seconds(a, b);
            writeln!(cases, "//! run span({a}, {b}) => done elapsed {{{span}}}").unwrap();
        }
    }

    for (created, now, until) in [
        (1, 2_000_000_000, 6_000_000_005),
        (0, 1_000_000_000, 0),
        (i64::MAX, i64::MIN, i64::MAX),
        (i64::MIN, i64::MAX, i64::MIN),
        (2_000_000_001, 999_999_999, 1_000_000_000),
    ] {
        for kind in 0..4 {
            let age = seconds(created, now);
            let remaining = if kind < 2 { 0 } else { seconds(now, until) };
            writeln!(
                cases,
                "//! run sample({kind}, {created}, {now}, {until}) => done measured {{{age}, {remaining}}}"
            )
            .unwrap();
        }
    }
    beanstalkd::check_cases("tests/beanstalkd/job_stats.rails", cases.trim_end(), 245);
}

#[test]
fn the_job_document_quotes_the_name_and_counts_every_line() {
    let mut cases = String::new();
    for tube in ["default", "$()+-./;_", &"z".repeat(200)] {
        for (kind, state) in ["ready", "buried", "reserved", "delayed"]
            .iter()
            .enumerate()
        {
            for (now, age, time) in [
                (6_000_000_009i64, 6, 4),
                (12_000_000_003, 11, -1),
                (-1_000_000_000, -1, 11),
            ] {
                let left = if kind < 2 { 0 } else { time };
                let body = format!(
                    "---\nid: 18446744073709551615\ntube: \"{tube}\"\nstate: {state}\n\
                     pri: 4294967295\nage: {age}\ndelay: 17\nttr: 18\ntime-left: {left}\n\
                     file: 0\nreserves: 123\ntimeouts: 38\nreleases: 40\nburies: 45\nkicks: 99\n"
                );
                let header = format!("OK {}\r\n", body.len());
                writeln!(
                    cases,
                    "//! run render({tube:?}, {kind}, {now}) => done reply {{{:?}, {:?}, [13, 10]}}",
                    header.as_bytes(), body.as_bytes()
                )
                .unwrap();
            }
        }
    }

    for name in [
        "",
        "-bad",
        "x ",
        "a b",
        "a\nb",
        "a\"b",
        "é",
        &"y".repeat(201),
    ] {
        writeln!(cases, "//! run render({name:?}, 0, 0) => done invalid {{}}").unwrap();
    }
    beanstalkd::check_cases("tests/beanstalkd/job_stats.rails", cases.trim_end(), 44);
}

#[test]
fn charge_completed_puts_and_successful_deletions_to_their_own_tube() {
    check_client("counters", include_str!("beanstalkd/counters.rails"), 21);
}

#[test]
fn the_jobs_in_one_tube_partition_into_queues_and_reservations() {
    check_client(
        "tube_stats",
        include_str!("beanstalkd/tube_stats.rails"),
        46,
    );
}

#[test]
fn the_tube_document_keeps_the_order_and_length_of_all_fields() {
    let mut cases = String::new();
    for tube in ["default", "$()+-./;_", "a", &"z".repeat(200)] {
        for large in [false, true] {
            let (total, deletes, users, watchers, pauses, delay, left) = if large {
                (
                    u64::MAX,
                    u64::MAX - 14,
                    u32::MAX,
                    u32::MAX - 1,
                    u64::MAX - 1,
                    u32::MAX,
                    13_518_339_331i64,
                )
            } else {
                (23, 9, 6, 8, 10, 11, 12)
            };
            let body = format!(
                "---\nname: \"{tube}\"\ncurrent-jobs-urgent: 1\ncurrent-jobs-ready: 2\n\
                 current-jobs-reserved: 3\ncurrent-jobs-delayed: 4\ncurrent-jobs-buried: 5\n\
                 total-jobs: {total}\ncurrent-using: {users}\ncurrent-watching: {watchers}\n\
                 current-waiting: 7\ncmd-delete: {deletes}\ncmd-pause-tube: {pauses}\n\
                 pause: {delay}\npause-time-left: {left}\n"
            );
            let header = format!("OK {}\r\n", body.len());
            writeln!(
                cases,
                "//! run render({tube:?}, {large}) => done reply {{{:?}, {:?}, [13, 10]}}",
                header.as_bytes(),
                body.as_bytes()
            )
            .unwrap();
        }
    }
    for name in [
        "",
        "-leading",
        "x ",
        "a b",
        "a\nb",
        "a\"b",
        "é",
        &"y".repeat(201),
    ] {
        writeln!(
            cases,
            "//! run render({name:?}, false) => done invalid {{}}"
        )
        .unwrap();
    }
    beanstalkd::check_cases("tests/beanstalkd/tube_document.rails", cases.trim_end(), 16);
}

#[test]
fn a_peer_can_keep_both_roles_and_lose_them_together() {
    check_client("activity", include_str!("beanstalkd/activity.rails"), 71);
}

#[test]
fn each_server_command_counter_wraps_without_touching_its_neighbours() {
    check_client(
        "operations",
        include_str!("beanstalkd/operations.rails"),
        46,
    );
}

#[test]
fn the_server_snapshot_outlives_the_jobs_and_connections_it_describes() {
    check_client(
        "server_stats",
        include_str!("beanstalkd/server_stats.rails"),
        34,
    );
}

#[test]
fn the_server_document_keeps_all_fifty_one_fields_between_header_and_trailer() {
    let mut cases = String::new();
    let version = env!("CARGO_PKG_VERSION");
    let id = [0u8, 1, 2, 15, 16, 222, 254, 255];
    let name = b"node\"\\";
    let os = b"os\nv";
    let platform = "cpu🦊".as_bytes();
    for draining in [false, true] {
        for (now, limit, um, sm) in [
            (7i64, 0u32, 0u32, 1u32),
            (1_000_000_006, 65_535, 10, 999_999),
            (1_000_000_007, 4, 279, 31_060),
            (-1_000_000_000, 1_073_741_824, 999_999, 19),
            (i64::MAX, 1, 100_000, 0),
        ] {
            let logs = [
                (0, 0, 0u64, 0u64, 10_485_760),
                (2, 3, 1, 2, 4096),
                (42, 123, 4_294_967_296, 4_294_967_297, 8192),
            ];
            let counts = [1u32, 2, 4, 160, 1_000_000, u32::MAX];
            for ((oldest, current, migrated, written, size), count) in
                logs.into_iter().flat_map(|log| counts.map(|n| (log, n)))
            {
                let age = ((i128::from(now) - 7) / 1_000_000_000) as u32;
                let body = format!(
                    "---\ncurrent-jobs-urgent: 1\ncurrent-jobs-ready: 2\n\
             current-jobs-reserved: 3\ncurrent-jobs-delayed: 4\ncurrent-jobs-buried: 5\n\
             cmd-put: 1\ncmd-peek: 2\ncmd-peek-ready: 3\ncmd-peek-delayed: 4\n\
             cmd-peek-buried: 5\ncmd-reserve: 6\ncmd-reserve-with-timeout: 7\n\
             cmd-delete: 8\ncmd-release: 9\ncmd-use: 10\ncmd-watch: 11\ncmd-ignore: 12\n\
             cmd-bury: 13\ncmd-kick: 14\ncmd-touch: 15\ncmd-stats: 16\ncmd-stats-job: 17\n\
             cmd-stats-tube: 18\ncmd-list-tubes: 19\ncmd-list-tube-used: 20\n\
             cmd-list-tubes-watched: 21\ncmd-pause-tube: 22\njob-timeouts: 4294967297\n\
             total-jobs: 23\nmax-job-size: {limit}\ncurrent-tubes: {count}\ncurrent-connections: 7\n\
             current-producers: 6\ncurrent-workers: 5\ncurrent-waiting: 4\n\
             total-connections: 4294967295\npid: 42\nversion: \"villanelle-v2 {version}\"\n\
             rusage-utime: 12.{um:06}\nrusage-stime: 56.{sm:06}\nuptime: {age}\n\
             binlog-oldest-index: {oldest}\nbinlog-current-index: {current}\nbinlog-records-migrated: {migrated}\n\
             binlog-records-written: {written}\nbinlog-max-size: {size}\ndraining: {draining}\n\
             id: 0001020f10defeff\nhostname: \"node\\\"\\\\\"\nos: \"os\\u000av\"\n\
             platform: \"cpu\\U0001f98a\"\n"
                );
                assert_eq!(body.lines().count(), 52);
                let header = format!("OK {}\r\n", body.len());
                let files = format!("{oldest}, {current}, {migrated}, {written}, {size}");
                writeln!(
                    cases,
                    "//! run render({now}, {limit}, {um}, {sm}, {id:?}, {name:?}, \
                     {os:?}, {platform:?}, {draining}, {files}, {count}) => done reply {{{:?}, {:?}, [13, 10]}}",
                    header.as_bytes(),
                    body.as_bytes(),
                )
                .unwrap();
            }
        }
        writeln!(
            cases,
            "//! run render(0, 4, 0, 0, {id:?}, {name:?}, {os:?}, {platform:?}, \
             {draining}, 0, 0, 0, 0, 10485760, 0) => done invalid {{}}",
        )
        .unwrap();
        for (um, sm, instance, node, system, cpu) in [
            (
                1_000_000,
                0,
                id.as_slice(),
                name.as_slice(),
                os.as_slice(),
                platform,
            ),
            (0, 1_000_000, &id, name, os, platform),
            (0, 0, &id[..7], name, os, platform),
            (0, 0, &id, &[255], os, platform),
            (0, 0, &id, name, &[128], platform),
            (0, 0, &id, name, os, &[192]),
        ] {
            writeln!(
                cases,
                "//! run render(0, 4, {um}, {sm}, {instance:?}, {node:?}, {system:?}, \
                 {cpu:?}, {draining}, 0, 0, 0, 0, 10485760, 1) => done invalid {{}}",
            )
            .unwrap();
        }
    }
    beanstalkd::check_cases("tests/beanstalkd/server_document.rails", &cases, 194);
}

#[test]
fn reservation_deadlines_use_the_original_claim_order_for_ties() {
    check_client("deadlines", include_str!("beanstalkd/deadlines.rails"), 88);
}

#[test]
fn a_touch_moves_the_deadline_and_preserves_the_claim_ordinal() {
    check_client("retime", include_str!("beanstalkd/retime.rails"), 62);
}

#[test]
fn each_slot_has_two_links_shared_between_orders() {
    check_client("links", include_str!("beanstalkd/links.rails"), 97);
}

#[test]
fn claims_cross_tubes_without_confusing_their_queue_positions() {
    check_client("held", include_str!("beanstalkd/held.rails"), 62);
}

#[test]
fn a_disconnect_uses_the_oldest_claim_and_a_timer_uses_the_earliest_deadline() {
    check_client(
        "held_order",
        include_str!("beanstalkd/held_order.rails"),
        63,
    );
}

#[test]
fn a_touch_moves_the_job_and_the_connection_deadline_together() {
    check_client(
        "held_touch",
        include_str!("beanstalkd/held_touch.rails"),
        70,
    );
}

#[test]
fn an_owner_deletes_only_after_unlinking_the_held_slot() {
    check_client(
        "held_delete",
        include_str!("beanstalkd/held_delete.rails"),
        65,
    );
}

#[test]
fn a_burial_moves_the_slot_between_the_two_orders() {
    check_client("held_bury", include_str!("beanstalkd/held_bury.rails"), 75);
}

#[test]
fn a_release_checks_the_destination_and_time_before_removing_the_claim() {
    check_client(
        "held_release",
        include_str!("beanstalkd/held_release.rails"),
        88,
    );
}

#[test]
fn the_deadline_is_inclusive_and_disconnect_does_not_count_a_timeout() {
    check_client(
        "held_expire",
        include_str!("beanstalkd/held_expire.rails"),
        112,
    );
}

#[test]
fn a_tick_drains_by_deadline_and_disconnect_drains_by_claim_order() {
    check_client(
        "held_close",
        include_str!("beanstalkd/held_close.rails"),
        134,
    );
}

#[test]
fn a_waiter_claims_the_ready_head_only_when_its_tube_is_active() {
    check_client("held_next", include_str!("beanstalkd/held_next.rails"), 74);
}

#[test]
fn the_wait_warning_and_the_first_expired_instant_use_the_same_reservation() {
    check_client("held_wait", include_str!("beanstalkd/held_wait.rails"), 104);
}

#[test]
fn a_reservation_reply_keeps_its_bytes_after_expiry_and_slot_reuse() {
    check_client(
        "held_payload",
        include_str!("beanstalkd/held_payload.rails"),
        67,
    );
}

#[test]
fn an_explicit_claim_returns_a_reserved_message_even_during_a_pause() {
    check_client("delivery", include_str!("beanstalkd/delivery.rails"), 82);
}

#[test]
fn ordinary_delivery_observes_priority_id_and_the_end_of_a_pause() {
    check_client(
        "delivery_next",
        include_str!("beanstalkd/delivery_next.rails"),
        73,
    );
}

#[test]
fn ordinary_delivery_returns_a_job_if_the_receiving_task_has_left() {
    check_client("offer", include_str!("beanstalkd/offer.rails"), 66);
}

#[test]
fn a_reply_survives_reuse_and_a_lost_race_returns_the_job() {
    check_client("send_task", include_str!("beanstalkd/send_task.rails"), 50);
}

#[test]
fn a_reservation_owner_never_wraps_with_the_connection_statistics() {
    check_client("owners", include_str!("beanstalkd/owners.rails"), 42);
}

#[test]
fn a_tick_and_a_disconnect_return_only_their_owners_jobs() {
    check_client(
        "close_owned",
        include_str!("beanstalkd/close_owned.rails"),
        34,
    );
}

#[test]
fn only_an_explicit_claim_that_succeeds_counts_a_worker() {
    check_client("mine", include_str!("beanstalkd/mine.rails"), 64);
}

#[test]
fn a_ready_job_is_taken_by_its_order_and_behind_the_worker_of_its_tube() {
    check_client("prompt", include_str!("beanstalkd/prompt.rails"), 238);
}

#[test]
fn a_long_body_that_is_alone_in_the_window_keeps_its_storage() {
    check_client("long_body", include_str!("beanstalkd/long_body.rails"), 15);
}

#[test]
fn deletion_distinguishes_a_free_job_from_a_foreign_reservation() {
    check_client(
        "delete_owned",
        include_str!("beanstalkd/delete_owned.rails"),
        40,
    );
}

#[test]
fn only_the_owner_can_change_a_reservation_in_the_shared_queue() {
    check_client("ownership", include_str!("beanstalkd/ownership.rails"), 64);
}

#[test]
fn a_task_draws_the_selected_sender_from_a_shared_cell() {
    check_client(
        "send_shared",
        include_str!("beanstalkd/send_shared.rails"),
        75,
    );
}

#[test]
fn ordinary_reservations_mark_workers_before_the_warning() {
    check_client(
        "waiting_job",
        include_str!("beanstalkd/waiting_job.rails"),
        113,
    );
}

#[test]
fn a_wait_moves_both_orders_and_refuses_a_foreign_return() {
    check_client("park", include_str!("beanstalkd/park.rails"), 96);
}

#[test]
fn withdrawal_gives_back_prior_claims_and_abandons_the_link() {
    check_client("post", include_str!("beanstalkd/post.rails"), 84);
}

#[test]
fn delivery_finishes_the_request_or_retains_its_sender_and_ledger() {
    check_client(
        "post_offer",
        include_str!("beanstalkd/post_offer.rails"),
        78,
    );
}

#[test]
fn a_finished_wait_returns_the_same_ledger_to_its_owner_once() {
    check_client("waiter", include_str!("beanstalkd/waiter.rails"), 47);
}

#[test]
fn workers_detect_earlier_delays_and_pauses_without_ticking() {
    check_client("next_tick", include_str!("beanstalkd/next_tick.rails"), 140);
}

#[test]
fn the_service_takes_only_the_first_earlier_wake_and_rearms() {
    check_client(
        "clock_wake",
        include_str!("beanstalkd/clock_wake.rails"),
        82,
    );
}

#[test]
fn the_listener_reads_the_live_tube_after_a_worker_sends() {
    check_client(
        "service_alarm",
        include_str!("beanstalkd/service_alarm.rails"),
        107,
    );
}

#[test]
fn each_watch_records_its_own_position_in_the_tube() {
    check_client(
        "waiting_lines",
        include_str!("beanstalkd/waiting_lines.rails"),
        90,
    );
}

#[test]
fn a_withdrawal_repairs_each_last_member_without_advancing_the_cursors() {
    check_client("withdraw", include_str!("beanstalkd/withdraw.rails"), 100);
}

#[test]
fn only_the_tube_that_delivers_advances_its_waiting_cursor() {
    check_client("rotate", include_str!("beanstalkd/rotate.rails"), 112);
}

#[test]
fn a_new_owner_reuses_the_slot_but_cannot_reuse_the_ticket() {
    check_client("wait_room", include_str!("beanstalkd/wait_room.rails"), 100);
}

#[test]
fn moving_the_last_request_repairs_its_seat_even_after_the_send() {
    check_client(
        "waiting_rows",
        include_str!("beanstalkd/waiting_rows.rails"),
        105,
    );
}

#[test]
fn joining_all_watches_and_registering_a_request_is_one_turn() {
    check_client("enroll", include_str!("beanstalkd/enroll.rails"), 123);
}

#[test]
fn collecting_a_finished_request_leaves_the_other_clients_in_place() {
    check_client(
        "collect_rows",
        include_str!("beanstalkd/collect_rows.rails"),
        109,
    );
}

#[test]
fn a_waiter_can_collect_its_ledger_after_its_slot_moves_during_an_offer() {
    check_client("row_offer", include_str!("beanstalkd/row_offer.rails"), 46);
}

#[test]
fn only_a_delivered_job_advances_the_selected_tube_cursor() {
    check_client("dispatch", include_str!("beanstalkd/dispatch.rails"), 100);
}

#[test]
fn drain_can_skip_a_failed_receiver_and_give_the_same_job_to_the_next_worker() {
    check_client(
        "dispatch_many",
        include_str!("beanstalkd/dispatch_many.rails"),
        96,
    );
}

#[test]
fn a_count_without_a_waiting_client_is_not_an_idle_tube() {
    check_client(
        "dispatch_damage",
        include_str!("beanstalkd/dispatch_damage.rails"),
        4,
    );
}

#[test]
fn two_rounds_assign_the_same_jobs_whether_puts_arrive_together_or_singly() {
    check_client("turns", include_str!("beanstalkd/turns.rails"), 32);
}

#[test]
fn shutdown_releases_pending_and_finished_requests_even_after_a_bad_ledger() {
    check_client("wait_hall", include_str!("beanstalkd/wait_hall.rails"), 64);
}

#[test]
fn a_reused_seat_has_a_new_owner_and_a_failed_admission_leaves_no_member() {
    check_client("wait_join", include_str!("beanstalkd/wait_join.rails"), 29);
}

#[test]
fn a_wait_moves_the_reservations_or_restores_them_on_refusal() {
    check_client(
        "wait_request",
        include_str!("beanstalkd/wait_request.rails"),
        143,
    );
}

#[test]
fn the_worker_takes_back_the_right_ledger_after_a_send_or_withdrawal() {
    check_client("retrieve", include_str!("beanstalkd/retrieve.rails"), 78);
}

#[test]
fn a_waiter_can_take_each_promoted_job_before_the_next_one_wakes() {
    check_client(
        "wake_delay",
        include_str!("beanstalkd/wake_delay.rails"),
        123,
    );
}

#[test]
fn a_kick_offers_each_job_without_switching_from_buried_to_delayed() {
    check_client("wake_kick", include_str!("beanstalkd/wake_kick.rails"), 120);
}

#[test]
fn each_returned_job_reaches_a_waiter_in_claim_or_deadline_order() {
    check_client(
        "wake_disconnect",
        include_str!("beanstalkd/wake_disconnect.rails"),
        132,
    );
}

#[test]
fn each_tube_keeps_its_pause_and_its_position_in_all_three_layouts() {
    check_client(
        "tube_slots",
        include_str!("beanstalkd/tube_slots.rails"),
        79,
    );
}

#[test]
fn reusing_a_tube_slot_clears_its_past_without_clearing_its_neighbour() {
    check_client(
        "tube_reuse",
        include_str!("beanstalkd/tube_reuse.rails"),
        147,
    );
}

#[test]
fn the_tube_index_survives_removal_and_tracks_the_listing() {
    check_client(
        "tube_directory",
        include_str!("beanstalkd/tube_directory.rails"),
        76,
    );
}

#[test]
fn ignoring_a_watch_swaps_the_last_rank_and_preserves_a_sole_watch() {
    check_client("ignore", include_str!("beanstalkd/ignore.rails"), 101);
}

#[test]
fn retiring_a_client_hands_over_its_watches_in_disconnect_order() {
    check_client("retire", include_str!("beanstalkd/retire.rails"), 114);
}

#[test]
fn a_tube_survives_while_any_job_watch_user_or_copy_still_needs_it() {
    check_client(
        "tube_lifetime",
        include_str!("beanstalkd/tube_lifetime.rails"),
        108,
    );
}

#[test]
fn a_reply_releases_only_its_own_reference_even_with_another_copy_in_flight() {
    check_client(
        "tube_copies",
        include_str!("beanstalkd/tube_copies.rails"),
        110,
    );
}

#[test]
fn the_name_and_the_job_number_reach_the_same_tube_after_a_listing_move() {
    check_client("tubes", include_str!("beanstalkd/tubes.rails"), 108);
}

#[test]
fn the_first_tube_index_includes_the_old_order_and_the_new_slot() {
    check_client(
        "create_tube",
        include_str!("beanstalkd/create_tube.rails"),
        89,
    );
}

#[test]
fn reclaim_only_unused_tubes_and_repair_the_moved_listing_position() {
    check_client(
        "remove_tube",
        include_str!("beanstalkd/remove_tube.rails"),
        120,
    );
}

#[test]
fn reset_the_waiting_turn_only_when_the_slot_changes_name() {
    check_client(
        "tube_lines",
        include_str!("beanstalkd/tube_lines.rails"),
        100,
    );
}

#[test]
fn use_takes_the_new_name_before_dropping_the_old_one() {
    check_client("use_tube", include_str!("beanstalkd/use_tube.rails"), 120);
}

#[test]
fn count_a_watch_once_even_when_the_tube_is_full() {
    check_client(
        "watch_tube",
        include_str!("beanstalkd/watch_tube.rails"),
        110,
    );
}

#[test]
fn ignoring_a_tube_repairs_the_watch_and_listing_orders_separately() {
    check_client(
        "ignore_tube",
        include_str!("beanstalkd/ignore_tube.rails"),
        104,
    );
}

#[test]
fn disconnect_drops_watch_zero_repeatedly_then_the_selected_tube() {
    check_client(
        "leave_tubes",
        include_str!("beanstalkd/leave_tubes.rails"),
        96,
    );
}

#[test]
fn return_the_global_watched_and_selected_names_in_wire_order() {
    check_client("tube_list", include_str!("beanstalkd/tube_list.rails"), 138);
}

#[test]
fn inspect_the_default_and_lend_its_pool_and_state_together() {
    check_client(
        "default_access",
        include_str!("beanstalkd/default_access.rails"),
        20,
    );
}

#[test]
fn pausing_a_damaged_tube_keeps_the_old_deadline_and_count() {
    check_client(
        "missing_pause",
        include_str!("beanstalkd/missing_pause.rails"),
        64,
    );
}

#[test]
fn the_default_lookup_agrees_with_its_owned_name_before_a_change() {
    check_client(
        "tube_start",
        include_str!("beanstalkd/tube_start.rails"),
        60,
    );
}

#[test]
fn upload_and_live_tickets_use_the_same_tube_after_a_listing_move() {
    check_client(
        "default_job",
        include_str!("beanstalkd/default_job.rails"),
        120,
    );
}

#[test]
fn the_last_reply_releases_its_tube_or_restores_the_receipt_on_error() {
    check_client(
        "reply_tube",
        include_str!("beanstalkd/reply_tube.rails"),
        106,
    );
}

#[test]
fn the_first_slot_requires_both_positions_to_be_zero() {
    check_client(
        "tube_access",
        include_str!("beanstalkd/tube_access.rails"),
        90,
    );
}

#[test]
fn a_bad_tube_cannot_change_the_service_alarm() {
    check_client(
        "alarm_binding",
        include_str!("beanstalkd/alarm_binding.rails"),
        56,
    );
}

#[test]
fn admission_checks_the_tube_before_spending_an_owner_number() {
    check_client(
        "join_binding",
        include_str!("beanstalkd/join_binding.rails"),
        70,
    );
}

#[test]
fn the_default_shares_a_slot_across_its_name_and_queues() {
    check_client(
        "tube_admission",
        include_str!("beanstalkd/tube_admission.rails"),
        62,
    );
}

#[test]
fn a_damaged_directory_is_refused_by_every_operation() {
    check_client(
        "tube_damage",
        include_str!("beanstalkd/tube_damage.rails"),
        46,
    );
}

#[test]
fn an_upload_and_its_report_follow_the_slot_through_a_listing_change() {
    check_client(
        "tube_upload",
        include_str!("beanstalkd/tube_upload.rails"),
        108,
    );
}

#[test]
fn check_the_listing_before_deleting_the_last_job() {
    check_client("last_job", include_str!("beanstalkd/last_job.rails"), 156);
}

#[test]
fn last_job_delete_retires_its_tube_only_after_all_references_are_gone() {
    check_client(
        "tube_delete",
        include_str!("beanstalkd/tube_delete.rails"),
        188,
    );
}

#[test]
fn reservations_return_to_their_own_tubes_in_time_or_claim_order() {
    check_client("tube_held", include_str!("beanstalkd/tube_held.rails"), 191);
}

#[test]
fn the_last_step_of_a_deletion_reports_damage_that_the_checks_before_it_passed() {
    check_client(
        "delete_damage",
        include_str!("beanstalkd/delete_damage.rails"),
        11,
    );
}

#[test]
fn a_retired_client_releases_the_watches_after_returning_its_jobs() {
    check_client(
        "tube_depart",
        include_str!("beanstalkd/tube_depart.rails"),
        133,
    );
}

#[test]
fn completed_puts_and_deletes_outlive_retired_tube_names() {
    check_client(
        "job_totals",
        include_str!("beanstalkd/job_totals.rails"),
        126,
    );
}

#[test]
fn tube_totals_cover_the_live_index_and_exclude_pending_uploads() {
    check_client(
        "tube_totals",
        include_str!("beanstalkd/tube_totals.rails"),
        174,
    );
}

#[test]
fn one_client_can_contribute_a_wait_on_each_watched_tube() {
    check_client(
        "people_totals",
        include_str!("beanstalkd/people_totals.rails"),
        189,
    );
}

#[test]
fn a_wait_is_counted_once_even_when_a_paused_offer_retries() {
    check_client(
        "worker_counts",
        include_str!("beanstalkd/worker_counts.rails"),
        214,
    );
}

#[test]
fn the_server_keeps_retired_totals_and_counts_each_waiting_worker_once() {
    check_client(
        "server_totals",
        include_str!("beanstalkd/server_totals.rails"),
        192,
    );
}

#[test]
fn a_named_pause_and_report_follow_the_slot_after_listing_order_changes() {
    check_client(
        "named_pause",
        include_str!("beanstalkd/named_pause.rails"),
        223,
    );
}

#[test]
fn a_tube_choice_updates_the_admitted_peer_and_owns_its_reply() {
    check_client(
        "tube_choice",
        include_str!("beanstalkd/tube_choice.rails"),
        152,
    );
}

#[test]
fn an_offer_returns_the_source_tube_even_with_an_earlier_lease_elsewhere() {
    check_client(
        "offer_tube",
        include_str!("beanstalkd/offer_tube.rails"),
        160,
    );
}

#[test]
fn a_waiter_checks_each_reverse_link_and_sees_ready_jobs_on_watched_tubes() {
    check_client(
        "watch_counts",
        include_str!("beanstalkd/watch_counts.rails"),
        196,
    );
}

#[test]
fn one_worker_joins_every_watched_tube_unless_its_warning_is_due() {
    check_client(
        "many_waits",
        include_str!("beanstalkd/many_waits.rails"),
        220,
    );
}

#[test]
fn remove_all_wait_counts_once_even_after_the_last_entry_moved() {
    check_client(
        "group_withdraw",
        include_str!("beanstalkd/group_withdraw.rails"),
        176,
    );
}

#[test]
fn withdraw_a_wait_on_two_tubes_and_recover_its_earlier_reservation() {
    check_client(
        "group_request",
        include_str!("beanstalkd/group_request.rails"),
        176,
    );
}

#[test]
fn a_tube_checks_the_turn_and_other_lines_before_spending_the_wait() {
    check_client(
        "group_line",
        include_str!("beanstalkd/group_line.rails"),
        184,
    );
}

#[test]
fn a_damaged_ledger_leaves_a_new_request_out_of_every_count() {
    check_client(
        "ledger_damage",
        include_str!("beanstalkd/ledger_damage.rails"),
        2,
    );
}

#[test]
fn a_retry_can_deliver_on_either_watch_and_returns_the_actual_tube() {
    check_client(
        "group_delivery",
        include_str!("beanstalkd/group_delivery.rails"),
        176,
    );
}

#[test]
fn the_owner_collects_a_sent_or_withdrawn_request_once_across_all_watches() {
    check_client(
        "group_collect",
        include_str!("beanstalkd/group_collect.rails"),
        176,
    );
}

#[test]
fn the_packed_table_keeps_the_workers_place_across_a_named_tube_retry() {
    check_client(
        "group_offer",
        include_str!("beanstalkd/group_offer.rails"),
        168,
    );
}

#[test]
fn enrollment_tracks_every_tube_and_unwinds_all_entries_on_refusal() {
    check_client(
        "group_join",
        include_str!("beanstalkd/group_join.rails"),
        210,
    );
}

#[test]
fn pickup_and_shutdown_remove_every_membership_and_return_uncollected_claims() {
    check_client(
        "group_return",
        include_str!("beanstalkd/group_return.rails"),
        119,
    );
}

#[test]
fn only_the_selected_tube_spends_a_turn_when_the_worker_watches_several() {
    check_client(
        "group_select",
        include_str!("beanstalkd/group_select.rails"),
        224,
    );
}

#[test]
fn a_side_tube_withdrawal_preserves_the_next_turn_on_the_default_line() {
    check_client(
        "group_turns",
        include_str!("beanstalkd/group_turns.rails"),
        110,
    );
}

#[test]
fn tube_heads_break_ready_and_delay_ties_in_different_orders() {
    check_client(
        "head_order",
        include_str!("beanstalkd/head_order.rails"),
        183,
    );
}

#[test]
fn a_worsening_winner_invalidates_the_cached_tube_heads() {
    check_client(
        "head_cache",
        include_str!("beanstalkd/head_cache.rails"),
        300,
    );
}

#[test]
fn indexed_tube_heads_keep_both_order_keys_and_positions() {
    check_client("head_rank", include_str!("beanstalkd/head_rank.rails"), 94);
}

#[test]
fn indexed_scheduling_replays_the_same_initial_and_updated_heads() {
    check_client(
        "head_index",
        include_str!("beanstalkd/head_index.rails"),
        453,
    );
}

#[test]
fn a_damaged_index_or_directory_is_reported_by_every_update() {
    check_client(
        "index_damage",
        include_str!("beanstalkd/index_damage.rails"),
        21,
    );
}

#[test]
fn all_scheduling_candidates_follow_tube_removal_reuse_and_growth() {
    check_client(
        "head_policy",
        include_str!("beanstalkd/head_policy.rails"),
        174,
    );
}

#[test]
fn tube_workloads_begin_with_the_same_heads_and_retained_slots() {
    check_client("head_work", include_str!("beanstalkd/head_work.rails"), 134);
}

#[test]
fn each_tube_event_reports_its_three_winners_before_the_next_update() {
    check_client(
        "head_events",
        include_str!("beanstalkd/head_events.rails"),
        96,
    );
}

#[test]
fn tube_selection_keeps_the_right_winners_across_size_changes() {
    check_client(
        "head_switch",
        include_str!("beanstalkd/head_switch.rails"),
        167,
    );
}

#[test]
fn tube_scheduling_indexes_the_third_live_tube_and_retains_all_three_heaps() {
    check_client(
        "tube_heads",
        include_str!("beanstalkd/tube_heads.rails"),
        160,
    );
}

#[test]
fn a_gap_in_the_listing_changes_the_delay_tie_even_when_a_reply_kept_the_tube_alive() {
    check_client(
        "tube_changes",
        include_str!("beanstalkd/tube_changes.rails"),
        211,
    );
}

#[test]
fn membership_refreshes_pause_positions_on_use_ignore_and_departure() {
    check_client(
        "member_heads",
        include_str!("beanstalkd/member_heads.rails"),
        198,
    );
}

#[test]
fn removing_a_job_refreshes_its_head_even_when_a_copy_holds_the_tube() {
    check_client(
        "delete_heads",
        include_str!("beanstalkd/delete_heads.rails"),
        60,
    );
}

#[test]
fn new_jobs_and_kicks_refresh_the_ready_and_delayed_heads_before_the_next_operation() {
    check_client(
        "posted_heads",
        include_str!("beanstalkd/posted_heads.rails"),
        135,
    );
}

#[test]
fn pause_replacement_and_an_expiring_default_job_refresh_the_scheduled_heads() {
    check_client(
        "timed_heads",
        include_str!("beanstalkd/timed_heads.rails"),
        156,
    );
}

#[test]
fn claims_displace_tube_heads_and_release_or_expiry_restores_the_original_tube() {
    check_client(
        "reserved_heads",
        include_str!("beanstalkd/reserved_heads.rails"),
        171,
    );
}

#[test]
fn a_tube_joins_the_ready_heads_on_its_first_waiter_and_leaves_on_its_last() {
    check_client(
        "wait_heads",
        include_str!("beanstalkd/wait_heads.rails"),
        78,
    );
}

#[test]
fn a_waiter_that_finds_no_job_retires_only_the_pause_it_polled() {
    check_client(
        "retry_heads",
        include_str!("beanstalkd/retry_heads.rails"),
        138,
    );
}

#[test]
fn an_offer_refreshes_the_actual_tube_after_claim_retry_or_a_lost_reply() {
    check_client(
        "offer_heads",
        include_str!("beanstalkd/offer_heads.rails"),
        168,
    );
}

#[test]
fn ready_jobs_across_all_watches_compete_by_priority_then_id_before_selecting_a_worker() {
    check_client(
        "global_heads",
        include_str!("beanstalkd/global_heads.rails"),
        252,
    );
}

#[test]
fn a_turn_promotes_one_due_job_in_listing_order_then_resumes_all_due_pauses() {
    check_client(
        "global_clock",
        include_str!("beanstalkd/global_clock.rails"),
        274,
    );
}

#[test]
fn an_earlier_deadline_on_another_tube_wakes_the_listener_once() {
    check_client(
        "global_alarm",
        include_str!("beanstalkd/global_alarm.rails"),
        200,
    );
}

#[test]
fn a_waiter_can_take_the_first_job_due_before_a_higher_priority_job_is_ready() {
    check_client(
        "global_tick",
        include_str!("beanstalkd/global_tick.rails"),
        360,
    );
}

#[test]
fn the_kept_heads_equal_a_new_scan_after_every_operation_of_forty_scripts() {
    check_client("head_sync", include_str!("beanstalkd/head_sync.rails"), 40);
}

#[test]
fn a_delete_under_one_borrow_cannot_reuse_a_stale_ticket() {
    check_client(
        "delete_ticket",
        include_str!("beanstalkd/delete_ticket.rails"),
        60,
    );
}

#[test]
fn a_reservation_change_checks_the_ticket_and_the_scheduled_tube() {
    check_client(
        "alter_ticket",
        include_str!("beanstalkd/alter_ticket.rails"),
        70,
    );
}

#[test]
fn an_operation_reports_a_head_that_the_tracker_refuses() {
    check_client(
        "heads_damage",
        include_str!("beanstalkd/heads_damage.rails"),
        66,
    );
}

#[test]
fn a_wrong_index_is_not_an_idle_queue() {
    check_client(
        "next_damage",
        include_str!("beanstalkd/next_damage.rails"),
        11,
    );
}
