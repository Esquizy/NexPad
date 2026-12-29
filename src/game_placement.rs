use std::time::{Duration, Instant};

const RETRY_DELAY: Duration = Duration::from_millis(1100);
const SETTLE_TIME: Duration = Duration::from_millis(1800);
const TIMEOUT: Duration = Duration::from_secs(8);
const MAX_REQUESTS: u8 = 3;

pub struct Placement {
    started: Instant,
    next_request: Instant,
    on_target_since: Option<Instant>,
    previous: Option<(usize, Option<u32>)>,
    requests: u8,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Wait,
    Move(u8),
    Verified,
    TimedOut,
    Cancelled,
}

impl Placement {
    pub fn new(now: Instant) -> Self {
        Self {
            started: now,
            next_request: now,
            on_target_since: None,
            previous: None,
            requests: 0,
        }
    }

    pub fn poll(
        &mut self,
        now: Instant,
        monitor: usize,
        target: usize,
        input: Option<u32>,
        user_moving: bool,
    ) -> Step {
        let on_target = monitor == target;
        let moved_with_input = !on_target
            && self.previous.is_some_and(|(previous, previous_input)| {
                monitor != 0 && previous != 0 && monitor != previous
                    && matches!((previous_input, input), (Some(before), Some(after)) if before != after)
            });
        self.previous = Some((monitor, input));
        if user_moving || moved_with_input {
            return Step::Cancelled;
        }

        if on_target {
            let since = *self.on_target_since.get_or_insert(now);
            if now.duration_since(since) >= SETTLE_TIME {
                return Step::Verified;
            }
        } else {
            self.on_target_since = None;
        }
        if now.duration_since(self.started) >= TIMEOUT {
            return Step::TimedOut;
        }
        if !on_target && now >= self.next_request && self.requests < MAX_REQUESTS {
            self.requests += 1;
            self.next_request = now + RETRY_DELAY;
            return Step::Move(self.requests);
        }
        Step::Wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const TARGET: usize = 1;
    const SECONDARY: usize = 2;

    #[test]
    fn retries_wrong_monitor_until_position_is_observed_and_stable() {
        let start = Instant::now();
        let mut placement = Placement::new(start);
        let mut poll = |ms, monitor| {
            placement.poll(
                start + Duration::from_millis(ms),
                monitor,
                TARGET,
                Some(1),
                false,
            )
        };
        assert_eq!(poll(0, SECONDARY), Step::Move(1));
        assert_eq!(poll(450, SECONDARY), Step::Wait);
        assert_eq!(poll(1200, SECONDARY), Step::Move(2));
        assert_eq!(poll(1650, TARGET), Step::Wait);
        assert_eq!(poll(2400, SECONDARY), Step::Move(3));
        assert_eq!(poll(2850, TARGET), Step::Wait);
        assert_eq!(poll(4650, TARGET), Step::Verified);
    }

    #[test]
    fn already_on_target_does_not_move() {
        let now = Instant::now();
        let mut placement = Placement::new(now);
        assert_eq!(placement.poll(now, TARGET, TARGET, None, false), Step::Wait);
        assert_eq!(
            placement.poll(now + SETTLE_TIME, TARGET, TARGET, None, false),
            Step::Verified
        );
    }

    #[test]
    fn manual_drag_and_monitor_change_with_input_cancel_placement() {
        let start = Instant::now();
        let mut by_drag = Placement::new(start);
        assert_eq!(
            by_drag.poll(start, SECONDARY, TARGET, None, true),
            Step::Cancelled
        );

        let mut by_input = Placement::new(start);
        assert_eq!(
            by_input.poll(start, TARGET, TARGET, Some(1), false),
            Step::Wait
        );
        assert_eq!(
            by_input.poll(
                start + Duration::from_millis(450),
                SECONDARY,
                TARGET,
                Some(2),
                false
            ),
            Step::Cancelled
        );
    }

    #[test]
    fn limits_requests_and_times_out_even_with_an_offscreen_window() {
        let start = Instant::now();
        let mut placement = Placement::new(start);
        for i in 0..MAX_REQUESTS {
            assert_eq!(
                placement.poll(start + RETRY_DELAY * i.into(), 0, TARGET, None, false),
                Step::Move(i + 1)
            );
        }
        assert_eq!(
            placement.poll(start + RETRY_DELAY * 3, 0, TARGET, None, false),
            Step::Wait
        );
        assert_eq!(
            placement.poll(start + TIMEOUT, 0, TARGET, None, false),
            Step::TimedOut
        );
    }
}
