//! Notices a connection that stopped working, and paces the attempts to bring it back.
use std::time::{Duration, Instant};

const FIRST_CHECK: Duration = Duration::from_secs(5);
const IDLE_CHECK: Duration = Duration::from_secs(30);
const RETRY_CHECK: Duration = Duration::from_secs(4);
/// Data was sent, but nothing has come back for this long.
const SILENCE: Duration = Duration::from_secs(10);
const FAILURES: u8 = 3;

/// Watches a running session. A core that keeps running can still have a dead server.
pub struct Health {
    /// The test address worked once. Until then, a failure may only mean that it is blocked.
    proven: bool,
    failures: u8,
    next: Instant,
    bytes: (u64, u64),
}

impl Health {
    pub fn new(now: Instant) -> Self {
        Self {
            proven: false,
            failures: 0,
            next: now + FIRST_CHECK,
            bytes: (0, 0),
        }
    }

    /// Call with the session's total traffic. Returns true when a check is due.
    pub fn due(&mut self, now: Instant, up: u64, down: u64) -> bool {
        let (sent, received) = (up > self.bytes.0, down > self.bytes.1);
        self.bytes = (up, down);
        if self.proven && received {
            // Incoming data already shows that the server answers.
            self.failures = 0;
            self.next = now + IDLE_CHECK;
        } else if self.proven && sent {
            self.next = self.next.min(now + SILENCE);
        }
        if now < self.next {
            return false;
        }
        // Keep the next one away until this result is in.
        self.next = now + IDLE_CHECK;
        true
    }

    /// The computer may have slept or changed networks.
    pub fn check_soon(&mut self, now: Instant) {
        self.next = now;
    }

    /// Returns true when the connection has to be considered lost.
    pub fn result(&mut self, now: Instant, ok: bool) -> bool {
        if ok {
            self.proven = true;
            self.failures = 0;
        } else if self.proven {
            self.failures += 1;
            self.next = now + RETRY_CHECK;
        }
        self.failures >= FAILURES
    }

    pub fn proven(&self) -> bool {
        self.proven
    }
}

/// Runs from a lost connection until it is back, or the user steps in.
pub struct Recovery {
    pub attempt: u32,
    next: Instant,
    /// The core was started again, but a check still has to confirm the connection.
    pub confirming: bool,
    /// Whether checks worked before the loss, so they can confirm the return.
    pub checked: bool,
}

impl Recovery {
    pub fn new(now: Instant, checked: bool) -> Self {
        Self {
            attempt: 0,
            next: now + Duration::from_secs(1),
            confirming: false,
            checked,
        }
    }

    pub fn due(&self, now: Instant) -> bool {
        !self.confirming && now >= self.next
    }

    pub fn failed(&mut self, now: Instant) {
        self.attempt += 1;
        self.confirming = false;
        self.next = now + delay(self.attempt);
    }

    /// Give the same server two attempts before moving on, if it may be retried at all.
    pub fn other_server(&self, reconnect: bool) -> bool {
        !reconnect || self.attempt >= 2
    }
}

fn delay(attempt: u32) -> Duration {
    Duration::from_secs(match attempt {
        0 | 1 => 2,
        2 => 5,
        3 => 10,
        4 => 20,
        5 => 30,
        _ => 60,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_connection_that_worked_can_be_lost() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut health = Health::new(start);
        assert!(!health.due(at(4), 0, 0));
        assert!(health.due(at(5), 0, 0));
        for _ in 0..5 {
            assert!(
                !health.result(at(6), false),
                "The test address may be blocked"
            );
        }
        assert!(health.due(at(35), 0, 0));
        assert!(!health.result(at(36), true));

        // Incoming data postpones checks. Sending into silence brings them forward.
        assert!(!health.due(at(60), 10, 10));
        assert!(!health.due(at(89), 10, 10));
        assert!(health.due(at(90), 10, 10));
        assert!(!health.result(at(91), true));
        assert!(!health.due(at(92), 20, 10));
        assert!(!health.due(at(101), 30, 10));
        assert!(health.due(at(102), 40, 10));

        assert!(!health.result(at(103), false));
        assert!(health.due(at(107), 40, 10));
        assert!(!health.result(at(108), false));
        assert!(health.result(at(113), false));
    }

    #[test]
    fn attempts_slow_down_and_then_try_other_servers() {
        let start = Instant::now();
        let mut recovery = Recovery::new(start, true);
        assert!(!recovery.due(start));
        assert!(recovery.due(start + Duration::from_secs(1)));
        assert!(recovery.other_server(false) && !recovery.other_server(true));
        let mut waits = Vec::new();
        for _ in 0..8 {
            recovery.failed(start);
            waits.push((recovery.next - start).as_secs());
        }
        assert_eq!(waits, [2, 5, 10, 20, 30, 60, 60, 60]);
        assert!(recovery.other_server(true));
        recovery.confirming = true;
        assert!(!recovery.due(start + Duration::from_secs(600)));
    }
}
