// SPDX-License-Identifier: MPL-2.0

use super::{storage_error, Store};
use crate::model::{Day, Entry, JournalDay};
use rusqlite::params;

// Intervals never overlap. Only the last start before the range can cross its
// left edge, so both lookups can use the start index even for old months.
const SPANS: &str = "
    SELECT id, task_id, started, COALESCE(ended, ?2)
    FROM intervals
    WHERE started >= COALESCE((SELECT MAX(started) FROM intervals WHERE started < ?1), ?1)
      AND started < ?2
    ORDER BY started, id";

impl Store {
    pub fn journal_day(&self, day: Day) -> Result<JournalDay, String> {
        let mut entries = Vec::new();
        let totals = self.read_days(&[day], |entry| entries.push(entry))?;
        Ok(JournalDay {
            day,
            entries,
            seconds: totals[0],
        })
    }

    pub fn journal_totals(&self, days: &[Day]) -> Result<Vec<i64>, String> {
        self.read_days(days, |_| {})
    }

    fn read_days(&self, days: &[Day], mut record: impl FnMut(Entry)) -> Result<Vec<i64>, String> {
        let (Some(first), Some(last)) = (days.first(), days.last()) else {
            return Ok(Vec::new());
        };
        let mut totals = vec![0; days.len()];
        let mut statement = self.db.prepare_cached(SPANS).map_err(storage_error)?;
        let spans = statement
            .query_map(params![first.start, last.end], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            })
            .map_err(storage_error)?;
        for span in spans {
            let (id, task_id, started, ended) = span.map_err(storage_error)?;
            let index = days.partition_point(|day| day.end <= started);
            for (i, day) in days.iter().enumerate().skip(index) {
                if day.start >= ended {
                    break;
                }
                let start = started.max(day.start);
                let end = ended.min(day.end);
                if start < end {
                    totals[i] += end - start;
                    record(Entry {
                        id,
                        task_id,
                        start,
                        end: Some(end),
                    });
                }
            }
        }
        Ok(totals)
    }
}
