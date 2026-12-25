//! The time spent on each project, only when the user asked for it: the
//! project shown while they use NEXORA. Nothing else is watched.

/// Without anything typed or pointed for this long, the time stops.
pub const IDLE: i64 = 5 * 60_000;

/// Some time spent on a project, without a pause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// The project.
    pub project: String,
    /// Unix milliseconds.
    pub start: i64,
    /// Unix milliseconds.
    pub end: i64,
}

/// Follows what the user does.
#[derive(Debug, Default)]
pub struct Tracker {
    current: Option<Session>,
}

impl Tracker {
    /// The user did something on `project` at `now`: the session to write,
    /// new or longer.
    pub fn touch(&mut self, project: &str, now: i64) -> Session {
        match &mut self.current {
            Some(s) if s.project == project && now >= s.end && now - s.end <= IDLE => {
                s.end = now;
                s.clone()
            }
            current => current
                .insert(Session {
                    project: project.to_string(),
                    start: now,
                    end: now,
                })
                .clone(),
        }
    }

    /// Forgets the current session: the next one is new.
    pub fn stop(&mut self) {
        self.current = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pause_or_another_project_starts_a_session() {
        let mut t = Tracker::default();
        let s = |project: &str, start, end| Session {
            project: project.into(),
            start,
            end,
        };
        assert_eq!(t.touch("a", 1000), s("a", 1000, 1000));
        assert_eq!(t.touch("a", 61_000), s("a", 1000, 61_000));
        assert_eq!(t.touch("a", 61_000 + IDLE), s("a", 1000, 61_000 + IDLE));
        // Away for longer: the pause does not count.
        let back = 61_002 + 2 * IDLE;
        assert_eq!(t.touch("a", back), s("a", back, back));
        assert_eq!(t.touch("b", back + 1), s("b", back + 1, back + 1));
        // A clock put back never makes a negative time.
        assert_eq!(t.touch("b", 5), s("b", 5, 5));
        t.stop();
        assert_eq!(t.touch("b", 6), s("b", 6, 6));
    }
}
