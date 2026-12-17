//! A saved slot must stop identifying a job when that job is deleted.
#[path = "support/beanstalkd.rs"]
mod beanstalkd;

#[test]
fn jobs_own_their_data_and_reusing_a_slot_invalidates_the_old_ticket() {
    let cases = include_str!("beanstalkd/jobs.rails")
        .lines()
        .filter(|line| line.starts_with("//! run "))
        .collect::<Vec<_>>()
        .join("\n");
    beanstalkd::check_cases("tests/beanstalkd/jobs.rails", &cases, 10);
}

#[test]
fn heaps_follow_rank_then_id_and_check_the_ticket_before_removing() {
    let cases = include_str!("beanstalkd/queues.rails")
        .lines()
        .filter(|line| line.starts_with("//! run "))
        .collect::<Vec<_>>()
        .join("\n");
    beanstalkd::check_cases("tests/beanstalkd/queues.rails", &cases, 8);
}

#[test]
fn delayed_jobs_become_ready_at_the_deadline_and_only_ready_jobs_are_urgent() {
    let cases = include_str!("beanstalkd/schedule.rails")
        .lines()
        .filter(|line| line.starts_with("//! run "))
        .collect::<Vec<_>>()
        .join("\n");
    beanstalkd::check_cases("tests/beanstalkd/schedule.rails", &cases, 16);
}

#[test]
fn queued_jobs_leave_the_heap_before_their_slots_can_be_reused() {
    let cases = include_str!("beanstalkd/store.rails")
        .lines()
        .filter(|line| line.starts_with("//! run "))
        .collect::<Vec<_>>()
        .join("\n");
    beanstalkd::check_cases("tests/beanstalkd/store.rails", &cases, 10);
}

#[test]
fn reservations_follow_the_ticket_and_only_the_owner_can_touch_them() {
    let cases = include_str!("beanstalkd/reserve.rails")
        .lines()
        .filter(|line| line.starts_with("//! run "))
        .collect::<Vec<_>>()
        .join("\n");
    beanstalkd::check_cases("tests/beanstalkd/reserve.rails", &cases, 8);
}

#[test]
fn a_reservation_expires_after_its_deadline_or_ends_on_disconnect() {
    let cases = include_str!("beanstalkd/timeouts.rails")
        .lines()
        .filter(|line| line.starts_with("//! run "))
        .collect::<Vec<_>>()
        .join("\n");
    beanstalkd::check_cases("tests/beanstalkd/timeouts.rails", &cases, 8);
}

#[test]
fn only_the_owner_can_release_or_delete_a_reserved_job() {
    let cases = include_str!("beanstalkd/release.rails")
        .lines()
        .filter(|line| line.starts_with("//! run "))
        .collect::<Vec<_>>()
        .join("\n");
    beanstalkd::check_cases("tests/beanstalkd/release.rails", &cases, 11);
}

#[test]
fn a_delayed_kick_can_choose_a_ticket_or_the_earliest_deadline() {
    let cases = include_str!("beanstalkd/kick.rails")
        .lines()
        .filter(|line| line.starts_with("//! run "))
        .collect::<Vec<_>>()
        .join("\n");
    beanstalkd::check_cases("tests/beanstalkd/kick.rails", &cases, 9);
}
