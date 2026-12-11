//! Saved snooze menu choices for the environment and individual projects.
use super::*;
use bruhs_time::{Resolved, Time, Zoned};

pub(super) const MAX_OPTIONS: usize = 8;

const DAYS: &[(&str, &str)] = &[
    ("after", "In"),
    ("today", "Today"),
    ("tomorrow", "Tomorrow"),
    ("monday", "Monday"),
    ("tuesday", "Tuesday"),
    ("wednesday", "Wednesday"),
    ("thursday", "Thursday"),
    ("friday", "Friday"),
    ("saturday", "Saturday"),
    ("sunday", "Sunday"),
    ("week", "Next week"),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub(super) enum Choice {
    After { minutes: u32 },
    At { day: String, time: Time },
}

impl Choice {
    pub(super) fn label(&self) -> String {
        match self {
            Self::After { minutes } => {
                let (amount, unit) = if minutes.is_multiple_of(1440) {
                    (minutes / 1440, "day")
                } else if minutes.is_multiple_of(60) {
                    (minutes / 60, "hour")
                } else {
                    (*minutes, "minute")
                };
                format!("In {amount} {unit}{}", if amount == 1 { "" } else { "s" })
            }
            Self::At { day, time } => format!(
                "{} at {}",
                DAYS.iter()
                    .find(|(k, _)| *k == day)
                    .map_or(day.as_str(), |(_, d)| *d),
                time.format(crate::clock_format::pattern())
            ),
        }
    }
    pub(super) fn until(&self, now_ms: i64) -> Option<i64> {
        self.until_in(Timestamp::from_millis(now_ms).map(Timestamp::to_local)?)
    }
    fn until_in(&self, now: Zoned) -> Option<i64> {
        match self {
            Self::After { minutes } if *minutes > 0 => {
                now.as_millis().checked_add(i64::from(*minutes) * 60_000)
            }
            Self::After { .. } => None,
            Self::At { day, time } => {
                let days = match day.as_str() {
                    "today" => 0,
                    "tomorrow" => 1,
                    "week" => 7,
                    weekday => {
                        let offset =
                            u32::try_from(DAYS[3..10].iter().position(|(key, _)| *key == weekday)?)
                                .ok()?;
                        (offset + 6 - now.weekday().num_days_from_monday()) % 7 + 1
                    }
                };
                let local = now.date().checked_add_days(days.into())?.at(*time);
                // For a skipped local time, use the first valid minute after it.
                // At a repeated hour, choose the first occurrence still in the future.
                for offset in 0..=180 {
                    let candidate = local.checked_add(bruhs_time::Span::minutes(offset))?;
                    let (first, last) = match now.zone().resolve(candidate) {
                        Resolved::Gap => continue,
                        Resolved::Single(date) => (date.as_millis(), date.as_millis()),
                        Resolved::Ambiguous(early, late) => (early.as_millis(), late.as_millis()),
                    };
                    return [first, last]
                        .into_iter()
                        .filter(|ms| *ms > now.as_millis())
                        .min();
                }
                None
            }
        }
    }
}

impl Workspace {
    pub(super) fn snooze_choices(&self, path: &str) -> Option<&[Choice]> {
        self.project_defaults
            .get(path)
            .and_then(|p| p.snooze_choices.as_deref())
            .or(self.snooze_options.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::Choice;
    use bruhs_time::{DateTime, Time, Zone, Zoned};

    fn utc(year: i32, month: u32, day: u32, hour: u32) -> Zoned {
        DateTime::new(year, month, day, hour, 0, 0)
            .unwrap()
            .assume_utc()
            .to_zone(&Zone::UTC)
    }

    #[test]
    fn same_weekday_means_next_week_and_elapsed_today_is_omitted() {
        let monday = utc(2026, 11, 16, 10);
        let at = |day: &str| Choice::At {
            day: day.into(),
            time: Time::new(9, 0, 0).unwrap(),
        };
        assert_eq!(
            at("monday").until_in(monday),
            Some(utc(2026, 11, 23, 9).as_millis())
        );
        assert_eq!(at("today").until_in(monday), None);
        assert_eq!(
            Choice::After { minutes: 30 }.until_in(monday),
            Some(monday.as_millis() + 1_800_000)
        );
    }
}
