use crate::model::Day;
use chrono::{DateTime, Local, NaiveDate, TimeDelta, TimeZone};

fn boundary<T: TimeZone>(zone: &T, date: NaiveDate) -> Option<i64> {
    let midnight = date.and_hms_opt(0, 0, 0)?;
    // A clock change can skip midnight or the whole next date.
    (0..=1440).find_map(|minutes| {
        let local = midnight.checked_add_signed(TimeDelta::minutes(minutes))?;
        zone.from_local_datetime(&local)
            .earliest()
            .map(|t| t.timestamp())
    })
}

pub fn day_at<T: TimeZone>(time: DateTime<T>) -> Result<Day, String> {
    let zone = time.timezone();
    let date = time.date_naive();
    let invalid = || "Не удалось определить границы текущего дня.".to_string();
    let start = boundary(&zone, date).ok_or_else(invalid)?;
    let end = boundary(&zone, date.succ_opt().ok_or_else(invalid)?).ok_or_else(invalid)?;
    let now = time.timestamp();
    if !(start..end).contains(&now) {
        return Err(invalid());
    }
    Ok(Day { start, end, now })
}

pub fn today() -> Result<Day, String> {
    day_at(Local::now())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    #[test]
    fn local_midnight_is_inclusive() {
        let zone = FixedOffset::east_opt(3 * 3600).unwrap();
        let midnight = zone.with_ymd_and_hms(2026, 12, 13, 0, 0, 0).unwrap();
        let first = day_at(midnight).unwrap();
        let last = day_at(midnight - TimeDelta::seconds(1)).unwrap();
        assert_eq!(last.end, first.start);
        assert_eq!(first.start, midnight.timestamp());
        assert_eq!(last.now, last.end - 1);
    }

    #[test]
    fn repeated_hour_is_measured_in_absolute_seconds() {
        let first = DateTime::parse_from_rfc3339("2026-10-25T02:30:00+02:00").unwrap();
        let next = DateTime::parse_from_rfc3339("2026-10-25T02:30:00+01:00").unwrap();
        assert_eq!((next - first).num_seconds(), 3600);
    }
}
