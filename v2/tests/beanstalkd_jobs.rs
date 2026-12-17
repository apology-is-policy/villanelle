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
