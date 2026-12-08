use std::fmt;

use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Weekday};
use todo_core::Due;

#[derive(Debug, PartialEq, Eq)]
pub struct DueError;

impl fmt::Display for DueError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Try today, tmr, fri, +3, 2w, 12/24 or 2026-12-24, then 1pm or 13:00")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Urgency {
    Overdue,
    Today,
    Later,
}

/// Empty input clears the date. A trailing time (`1pm`, `9:30 am`, `13:00`) sets the time of
/// day; a time alone means today. Weekdays mean the next one strictly after today.
pub fn parse_due(text: &str, today: NaiveDate) -> Result<Option<Due>, DueError> {
    let text = text.trim().to_lowercase();
    let mut words: Vec<&str> = text.split_whitespace().collect();
    let Some(&last) = words.last() else {
        return Ok(None);
    };
    let joined;
    let mut tail = last;
    if matches!(last, "am" | "pm") && words.len() >= 2 {
        words.pop();
        joined = format!("{}{last}", words[words.len() - 1]);
        tail = &joined;
    }
    let Some(time) = parse_time(tail) else {
        return parse_date(&text, today).map(|date| Some(Due::on(date)));
    };
    words.pop();
    let date = if words.is_empty() {
        today
    } else {
        parse_date(&words.join(" "), today)?
    };
    Ok(Some(Due::at(date, time)))
}

/// `1pm`, `12:30am`, or 24-hour `13:00`. A bare number is not a time, so it can't be
/// mistaken for part of a date.
fn parse_time(text: &str) -> Option<NaiveTime> {
    let (clock, pm) = match (text.strip_suffix("am"), text.strip_suffix("pm")) {
        (Some(clock), _) => (clock, Some(false)),
        (_, Some(clock)) => (clock, Some(true)),
        _ => (text, None),
    };
    let (hour, minute) = match clock.split_once(':') {
        Some((h, m)) if m.len() == 2 => (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?),
        None if pm.is_some() => (clock.parse::<u32>().ok()?, 0),
        _ => return None,
    };
    let hour = match pm {
        None => hour,
        Some(_) if !(1..=12).contains(&hour) => return None,
        Some(pm) => hour % 12 + if pm { 12 } else { 0 },
    };
    NaiveTime::from_hms_opt(hour, minute, 0)
}

fn parse_date(text: &str, today: NaiveDate) -> Result<NaiveDate, DueError> {
    let plus_days = |n: u64| today.checked_add_days(Days::new(n)).ok_or(DueError);
    match text {
        "today" | "tod" => return Ok(today),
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
    if let Ok(date) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        return Ok(date);
    }
    if let Some((m, d)) = text.split_once('/')
        && let (Ok(m), Ok(d)) = (m.parse::<u32>(), d.parse::<u32>())
    {
        return match NaiveDate::from_ymd_opt(today.year(), m, d) {
            Some(date) if date >= today => Ok(date),
            _ => NaiveDate::from_ymd_opt(today.year() + 1, m, d).ok_or(DueError),
        };
    }
    Err(DueError)
}

/// The text the due input starts with, in a form `parse_due` reads back.
pub fn edit_text(due: Due) -> String {
    match due.time {
        None => due.date.to_string(),
        Some(time) => format!("{} {}", due.date, time.format("%H:%M")),
    }
}

/// `1 PM`, or `1:30 PM` when the minutes aren't zero.
pub fn time_label(time: NaiveTime) -> String {
    if time.minute() == 0 {
        time.format("%-I %p").to_string()
    } else {
        time.format("%-I:%M %p").to_string()
    }
}

/// A timed task is overdue once its time passes; a date-only one once its day does.
pub fn is_overdue(due: Due, now: NaiveDateTime) -> bool {
    match due.time {
        Some(time) => due.date.and_time(time) < now,
        None => due.date < now.date(),
    }
}

pub fn label(due: Due, now: NaiveDateTime) -> (String, Urgency) {
    let today = now.date();
    let date = if due.date.year() == today.year() {
        due.date.format("%b %-d").to_string()
    } else {
        due.date.format("%b %-d, %Y").to_string()
    };
    let days = (due.date - today).num_days();
    let day = match days {
        0 => None,
        1 => Some("Tomorrow".to_owned()),
        2..=6 => Some(due.date.format("%a").to_string()),
        _ => Some(date),
    };
    let text = match (day, due.time.map(time_label)) {
        (None, None) => "Today".to_owned(),
        (Some(day), None) => day,
        (None, Some(time)) => time,
        (Some(day), Some(time)) => format!("{day} {time}"),
    };
    if is_overdue(due, now) {
        (format!("Overdue · {text}"), Urgency::Overdue)
    } else if days == 0 {
        (text, Urgency::Today)
    } else {
        (text, Urgency::Later)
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

    fn t(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    /// Parses and keeps only the date, for the date-only cases.
    fn parse(text: &str) -> Result<Option<NaiveDate>, DueError> {
        parse_due(text, today()).map(|due| {
            due.map(|due| {
                assert_eq!(due.time, None, "{text:?}");
                due.date
            })
        })
    }

    fn timed(text: &str) -> Result<Option<Due>, DueError> {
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
        assert_eq!(
            parse_due("2/29", d(2027, 12, 1)),
            Ok(Some(Due::on(d(2028, 2, 29))))
        );
    }

    #[test]
    fn a_trailing_time_sets_the_time_of_day() {
        assert_eq!(timed("today 1pm"), Ok(Some(Due::at(today(), t(13, 0)))));
        assert_eq!(
            timed("tmr 13:00"),
            Ok(Some(Due::at(d(2026, 12, 6), t(13, 0))))
        );
        assert_eq!(
            timed("fri 9am"),
            Ok(Some(Due::at(d(2026, 12, 11), t(9, 0))))
        );
        assert_eq!(
            timed("Fri 9 AM"),
            Ok(Some(Due::at(d(2026, 12, 11), t(9, 0))))
        );
        assert_eq!(
            timed("+3 9:30pm"),
            Ok(Some(Due::at(d(2026, 12, 8), t(21, 30))))
        );
        assert_eq!(
            timed("12/24 0:05"),
            Ok(Some(Due::at(d(2026, 12, 24), t(0, 5))))
        );
        assert_eq!(
            timed("2027-02-03 23:59"),
            Ok(Some(Due::at(d(2027, 2, 3), t(23, 59))))
        );
    }

    #[test]
    fn a_time_alone_means_today() {
        assert_eq!(timed("1pm"), Ok(Some(Due::at(today(), t(13, 0)))));
        assert_eq!(timed(" 7:15 "), Ok(Some(Due::at(today(), t(7, 15)))));
    }

    #[test]
    fn twelve_am_is_midnight_and_twelve_pm_is_noon() {
        assert_eq!(timed("today 12am"), Ok(Some(Due::at(today(), t(0, 0)))));
        assert_eq!(timed("today 12pm"), Ok(Some(Due::at(today(), t(12, 0)))));
        assert_eq!(timed("today 12:30am"), Ok(Some(Due::at(today(), t(0, 30)))));
    }

    #[test]
    fn bad_times_are_errors() {
        for bad in [
            "today 13pm",
            "today 0am",
            "today 24:00",
            "today 9:60",
            "today 9:5",
            "today 9:",
            "nope 1pm",
            "today tmr 1pm",
            "pm",
            "today pm",
            "today 13",
        ] {
            assert_eq!(timed(bad), Err(DueError), "{bad:?}");
        }
    }

    #[test]
    fn edit_text_reads_back_as_the_same_due() {
        for due in [
            Due::on(d(2027, 1, 4)),
            Due::at(d(2026, 12, 9), t(13, 0)),
            Due::at(d(2026, 12, 9), t(0, 5)),
        ] {
            assert_eq!(timed(&edit_text(due)), Ok(Some(due)));
        }
    }

    #[test]
    fn labels() {
        let noon = today().and_time(t(12, 0));
        let l = |due| label(Due::on(due), noon);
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

    #[test]
    fn timed_labels_show_the_time_after_the_day() {
        let noon = today().and_time(t(12, 0));
        let l = |date, time| label(Due::at(date, time), noon);
        assert_eq!(l(today(), t(13, 0)), ("1 PM".into(), Urgency::Today));
        assert_eq!(l(today(), t(13, 30)), ("1:30 PM".into(), Urgency::Today));
        assert_eq!(l(today(), t(12, 0)), ("12 PM".into(), Urgency::Today));
        assert_eq!(
            l(d(2026, 12, 6), t(9, 0)),
            ("Tomorrow 9 AM".into(), Urgency::Later)
        );
        assert_eq!(
            l(d(2026, 12, 8), t(13, 0)),
            ("Tue 1 PM".into(), Urgency::Later)
        );
        assert_eq!(
            l(d(2026, 12, 18), t(0, 0)),
            ("Dec 18 12 AM".into(), Urgency::Later)
        );
        assert_eq!(
            l(d(2026, 12, 3), t(13, 0)),
            ("Overdue · Dec 3 1 PM".into(), Urgency::Overdue)
        );
    }

    #[test]
    fn a_timed_task_is_overdue_once_its_time_passes_not_at_midnight() {
        let due = Due::at(today(), t(13, 0));
        let at = |h, m| label(due, today().and_time(t(h, m))).1;
        assert_eq!(at(12, 59), Urgency::Today);
        assert_eq!(at(13, 0), Urgency::Today);
        assert_eq!(at(13, 1), Urgency::Overdue);
        assert_eq!(label(due, today().and_time(t(18, 0))).0, "Overdue · 1 PM");
        assert_eq!(
            label(Due::on(today()), today().and_time(t(23, 59))).1,
            Urgency::Today
        );
    }
}
