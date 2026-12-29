//! Switching the computer off at a time that was chosen before. Times are seconds of local time, as on the clock.
//! The rule: never without a warning that can be answered, and never at a moment nobody chose.

/// The last seconds are counted down in the pill.
pub const LAST: i64 = 60;
/// This long before there is a word about it.
pub const SOON: i64 = 5 * 60;
/// If it is later than this, the computer was asleep, and whoever woke it up wants to use it.
const LATE: i64 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub at: i64,
    /// The word about it has been said.
    pub told: bool,
    /// What the pill counts, in the last minute.
    pub last: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Look again after so many seconds.
    Wait(i64),
    /// Say that it is soon.
    Tell,
    /// So many seconds are left.
    Count(i64),
    Now,
    Missed,
}

impl Plan {
    /// Never so near that there is no time to change one's mind.
    pub fn new(at: i64, now: i64) -> Plan {
        let at = at.max(now + LAST);
        Plan { at, told: at - now <= SOON, last: None }
    }
    pub fn step(&self, now: i64) -> Step {
        match self.at - now {
            l if l < -LATE => Step::Missed,
            // After a sleep that ended just in time nobody has seen the countdown yet.
            l if l <= 0 && self.last.is_none() => Step::Missed,
            l if l <= 0 => Step::Now,
            l if l <= LAST => Step::Count(l),
            l if l <= SOON && !self.told => Step::Tell,
            l if l <= SOON => Step::Wait(l - LAST),
            // The clock can be changed meanwhile, so it is looked at now and then.
            l => Step::Wait((l - SOON).min(600)),
        }
    }
    pub fn later(&self, secs: i64, now: i64) -> Plan {
        Plan::new(self.at.max(now) + secs, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_warns_counts_and_goes() {
        let mut p = Plan::new(10_000, 0);
        assert_eq!(p.step(0), Step::Wait(600));
        assert_eq!(p.step(9_600), Step::Wait(100));
        assert_eq!(p.step(9_700), Step::Tell);
        p.told = true;
        assert_eq!(p.step(9_700), Step::Wait(240));
        assert_eq!(p.step(9_940), Step::Count(60));
        p.last = Some(1);
        assert_eq!(p.step(10_000), Step::Now);
    }
    #[test]
    fn it_does_not_go_off_when_the_computer_wakes_up() {
        let mut p = Plan::new(10_000, 0);
        assert_eq!(p.step(10_005), Step::Missed, "the countdown was never seen");
        p.last = Some(20);
        assert_eq!(p.step(10_500), Step::Missed, "asleep in the last minute");
    }
    #[test]
    fn there_is_always_a_minute_to_change_ones_mind() {
        assert_eq!(Plan::new(5, 0).step(0), Step::Count(60));
        assert!(Plan::new(200, 0).told, "whoever asked a moment ago knows");
        assert_eq!(Plan::new(1000, 0).later(900, 990).at, 1900);
    }
}
