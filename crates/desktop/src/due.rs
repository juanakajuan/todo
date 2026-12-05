use std::fmt;

use chrono::{Datelike, Days, NaiveDate, Weekday};

#[derive(Debug, PartialEq, Eq)]
pub struct DueError;

impl fmt::Display for DueError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Try today, tmr, fri, +3, 2w, 12/24 or 2026-12-24")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Urgency {
    Overdue,
    Today,
    Later,
}

/// Empty input clears the date. Weekdays mean the next one strictly after today.
pub fn parse_due(text: &str, today: NaiveDate) -> Result<Option<NaiveDate>, DueError> {
    let text = text.trim().to_lowercase();
    if text.is_empty() {
        return Ok(None);
    }
    let plus_days = |n: u64| {
        today
            .checked_add_days(Days::new(n))
            .map(Some)
            .ok_or(DueError)
    };
    match text.as_str() {
        "today" | "tod" => return Ok(Some(today)),
        "tomorrow" | "tmr" | "tom" => return plus_days(1),
        _ => {}
    }
    if let Ok(weekday) = text.parse::<Weekday>() {
        let ahead =
            (weekday.num_days_from_monday() + 7 - today.weekday().num_days_from_monday()) % 7;
        return plus_days(if ahead == 0 { 7 } else { ahead }.into());
    }
    if let Some(n) = text.strip_prefix('+').and_then(|n| n.parse::<u64>().ok()) {
        return plus_days(n);
    }
    if let Some(n) = text.strip_suffix('d').and_then(|n| n.parse::<u64>().ok()) {
        return plus_days(n);
    }
    if let Some(n) = text.strip_suffix('w').and_then(|n| n.parse::<u64>().ok()) {
        return plus_days(n.checked_mul(7).ok_or(DueError)?);
    }
    if let Ok(date) = NaiveDate::parse_from_str(&text, "%Y-%m-%d") {
        return Ok(Some(date));
    }
    if let Some((m, d)) = text.split_once('/')
        && let (Ok(m), Ok(d)) = (m.parse::<u32>(), d.parse::<u32>())
    {
        return match NaiveDate::from_ymd_opt(today.year(), m, d) {
            Some(date) if date >= today => Ok(Some(date)),
            _ => NaiveDate::from_ymd_opt(today.year() + 1, m, d)
                .map(Some)
                .ok_or(DueError),
        };
    }
    Err(DueError)
}

pub fn label(due: NaiveDate, today: NaiveDate) -> (String, Urgency) {
    let date = if due.year() == today.year() {
        due.format("%b %-d").to_string()
    } else {
        due.format("%b %-d, %Y").to_string()
    };
    match (due - today).num_days() {
        ..0 => (format!("Overdue · {date}"), Urgency::Overdue),
        0 => ("Today".to_owned(), Urgency::Today),
        1 => ("Tomorrow".to_owned(), Urgency::Later),
        2..=6 => (due.format("%a").to_string(), Urgency::Later),
        _ => (date, Urgency::Later),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    /// A Saturday.
    fn today() -> NaiveDate {
        d(2026, 12, 5)
    }

    fn parse(text: &str) -> Result<Option<NaiveDate>, DueError> {
        parse_due(text, today())
    }

    #[test]
    fn empty_clears_and_words_are_case_and_space_insensitive() {
        assert_eq!(parse(""), Ok(None));
        assert_eq!(parse("   "), Ok(None));
        assert_eq!(parse(" Today "), Ok(Some(today())));
        assert_eq!(parse("TOD"), Ok(Some(today())));
        for word in ["tomorrow", "tmr", "tom"] {
            assert_eq!(parse(word), Ok(Some(d(2026, 12, 6))));
        }
    }

    #[test]
    fn weekdays_mean_the_next_one_strictly_after_today() {
        assert_eq!(parse("sat"), Ok(Some(d(2026, 12, 12))));
        assert_eq!(parse("Saturday"), Ok(Some(d(2026, 12, 12))));
        assert_eq!(parse("sun"), Ok(Some(d(2026, 12, 6))));
        assert_eq!(parse("mon"), Ok(Some(d(2026, 12, 7))));
        assert_eq!(parse("fri"), Ok(Some(d(2026, 12, 11))));
    }

    #[test]
    fn relative_offsets() {
        assert_eq!(parse("+3"), Ok(Some(d(2026, 12, 8))));
        assert_eq!(parse("3d"), Ok(Some(d(2026, 12, 8))));
        assert_eq!(parse("0d"), Ok(Some(today())));
        assert_eq!(parse("2w"), Ok(Some(d(2026, 12, 19))));
        assert_eq!(parse("+30"), Ok(Some(d(2027, 1, 4))));
    }

    #[test]
    fn absolute_dates() {
        assert_eq!(parse("2027-02-03"), Ok(Some(d(2027, 2, 3))));
        assert_eq!(parse("12/24"), Ok(Some(d(2026, 12, 24))));
        assert_eq!(parse("12/5"), Ok(Some(today())));
        assert_eq!(parse("12/4"), Ok(Some(d(2027, 12, 4))));
        assert_eq!(parse("1/2"), Ok(Some(d(2027, 1, 2))));
    }

    #[test]
    fn anything_else_is_an_error() {
        for bad in [
            "nope",
            "13/1",
            "2/30",
            "+x",
            "-1",
            "d",
            "w",
            "2026-13-01",
            "12/",
            "/5",
            "1/2/3",
            "+99999999999999999999",
        ] {
            assert_eq!(parse(bad), Err(DueError), "{bad:?}");
        }
    }

    #[test]
    fn leap_day_needs_a_leap_year() {
        assert_eq!(parse_due("2/29", d(2028, 3, 1)), Err(DueError));
        assert_eq!(parse_due("2/29", d(2027, 12, 1)), Ok(Some(d(2028, 2, 29))));
    }

    #[test]
    fn labels() {
        let l = |due| label(due, today());
        assert_eq!(l(today()), ("Today".into(), Urgency::Today));
        assert_eq!(l(d(2026, 12, 6)), ("Tomorrow".into(), Urgency::Later));
        assert_eq!(
            l(d(2026, 12, 3)),
            ("Overdue · Dec 3".into(), Urgency::Overdue)
        );
        assert_eq!(l(d(2026, 12, 8)), ("Tue".into(), Urgency::Later));
        assert_eq!(l(d(2026, 12, 11)), ("Fri".into(), Urgency::Later));
        assert_eq!(l(d(2026, 12, 12)), ("Dec 12".into(), Urgency::Later));
        assert_eq!(l(d(2026, 12, 18)), ("Dec 18".into(), Urgency::Later));
        assert_eq!(l(d(2027, 1, 4)), ("Jan 4, 2027".into(), Urgency::Later));
        assert_eq!(
            l(d(2025, 12, 30)),
            ("Overdue · Dec 30, 2025".into(), Urgency::Overdue)
        );
    }
}
