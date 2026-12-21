use std::fmt;

use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Weekday, WeekdaySet};
use todo_core::{Due, MonthlyDays, Repeat, Schedule};

#[derive(Debug, PartialEq, Eq)]
pub struct DueError;

impl fmt::Display for DueError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(
            "Try today, tmr, fri, +3, 2w, 12/24 or 2026-12-24, then 1pm or 13:00. \
             Repeat with every day, every 2 days, every mon, every week or every month",
        )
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
pub fn parse_due(text: &str, today: NaiveDate) -> Result<Option<Schedule>, DueError> {
    let text = text.trim().to_lowercase();
    let words: Vec<&str> = text.split_whitespace().collect();
    let (rule, rest) = match words.split_first() {
        None => return Ok(None),
        Some((&"every", rule)) => {
            let (rule, rest) = parse_rule(rule).ok_or(DueError)?;
            (Some(rule), rest)
        }
        Some(_) => (None, &words[..]),
    };
    let (date_words, time) = split_time(rest);
    let date = if date_words.is_empty() {
        None
    } else {
        Some(parse_date(&date_words.join(" "), today)?)
    };
    let (date, repeat) = match rule {
        None => (date.unwrap_or(today), None),
        Some(rule) => match rule {
            Rule::Fixed(repeat) => (
                date.unwrap_or_else(|| repeat.first_on_or_after(today)),
                Some(repeat),
            ),
            Rule::Week => {
                let target = date.unwrap_or(today);
                let repeat = Repeat::Weekly(WeekdaySet::single(target.weekday()));
                (target, Some(repeat))
            }
            Rule::Month => {
                let target = date.unwrap_or(today);
                let repeat = Repeat::Monthly(
                    MonthlyDays::single(date_day(target)).expect("calendar day fits 1..=31"),
                );
                (target, Some(repeat))
            }
            Rule::EveryOtherWeekday(wd) => {
                let first = date.unwrap_or_else(|| {
                    Repeat::Weekly(WeekdaySet::single(wd)).first_on_or_after(today)
                });
                (first, Some(Repeat::Days(14)))
            }
        },
    };
    Ok(Some(Schedule {
        due: Due { date, time },
        repeat,
    }))
}

enum Rule {
    Fixed(Repeat),
    Week,
    Month,
    EveryOtherWeekday(Weekday),
}

fn parse_monthly_day(token: &str) -> Option<u8> {
    let digits = ["st", "nd", "rd", "th"]
        .iter()
        .find_map(|suffix| token.strip_suffix(suffix))
        .unwrap_or(token);
    digits.parse::<u8>().ok().filter(|d| (1..=31).contains(d))
}

fn parse_rule<'a>(words: &'a [&'a str]) -> Option<(Rule, &'a [&'a str])> {
    let (&first, rest) = words.split_first()?;
    if first == "other" {
        let (&next, rest) = rest.split_first()?;
        return match next {
            "day" => Some((Rule::Fixed(Repeat::Days(2)), rest)),
            "week" => Some((Rule::Fixed(Repeat::Days(14)), rest)),
            other => other
                .parse::<Weekday>()
                .ok()
                .map(|wd| (Rule::EveryOtherWeekday(wd), rest)),
        };
    }
    if let Ok(n) = first.parse::<u16>()
        && let Some((&unit, after_unit)) = rest.split_first()
    {
        match unit {
            "day" | "days" => {
                return (n >= 1).then_some((Rule::Fixed(Repeat::Days(n)), after_unit));
            }
            "week" | "weeks" => {
                return (n >= 1)
                    .then(|| n.checked_mul(7))
                    .flatten()
                    .map(|days| (Rule::Fixed(Repeat::Days(days)), after_unit));
            }
            _ => {}
        }
    }
    match first {
        "day" => return Some((Rule::Fixed(Repeat::Days(1)), rest)),
        "week" => return Some((Rule::Week, rest)),
        "month" => return Some((Rule::Month, rest)),
        _ => {}
    }
    let mut month_days = Vec::new();
    let mut taken = 0;
    for word in words {
        let parts: Vec<&str> = word.split(',').filter(|p| !p.is_empty()).collect();
        if parts.is_empty() || parts.iter().any(|p| parse_monthly_day(p).is_none()) {
            break;
        }
        for part in parts {
            month_days.push(parse_monthly_day(part)?);
        }
        taken += 1;
    }
    if !month_days.is_empty() {
        return MonthlyDays::from_days(month_days)
            .map(|days| (Rule::Fixed(Repeat::Monthly(days)), &words[taken..]));
    }
    let mut days = WeekdaySet::EMPTY;
    let mut taken = 0;
    for word in words {
        let names: Vec<&str> = word.split(',').filter(|n| !n.is_empty()).collect();
        if names.is_empty() || names.iter().any(|n| n.parse::<Weekday>().is_err()) {
            break;
        }
        for name in names {
            days.insert(name.parse().ok()?);
        }
        taken += 1;
    }
    (!days.is_empty()).then_some((Rule::Fixed(Repeat::Weekly(days)), &words[taken..]))
}

fn date_day(date: NaiveDate) -> u8 {
    u8::try_from(date.day()).expect("a day of the month fits in u8")
}

fn strip_at<'a>(words: &'a [&'a str]) -> &'a [&'a str] {
    words.strip_suffix(&["at"]).unwrap_or(words)
}

fn split_time<'a>(words: &'a [&'a str]) -> (&'a [&'a str], Option<NaiveTime>) {
    let Some((&last, init)) = words.split_last() else {
        return (words, None);
    };
    if matches!(last, "am" | "pm")
        && let Some((&before, init)) = init.split_last()
    {
        return match parse_time(&format!("{before}{last}")) {
            Some(time) => (strip_at(init), Some(time)),
            None => (words, None),
        };
    }
    match parse_time(last) {
        Some(time) => (strip_at(init), Some(time)),
        None => (words, None),
    }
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
pub fn edit_text(schedule: Schedule) -> String {
    let Schedule { due, repeat } = schedule;
    let mut text = match repeat {
        None => String::new(),
        Some(Repeat::Days(1)) => "every day ".to_owned(),
        Some(Repeat::Days(n)) => format!("every {n} days "),
        Some(Repeat::Weekly(days)) => {
            let names: Vec<String> = days
                .iter(Weekday::Mon)
                .map(|d| d.to_string().to_lowercase())
                .collect();
            format!("every {} ", names.join(","))
        }
        Some(Repeat::Monthly(days)) => {
            let names: Vec<String> = days.days().map(ordinal).collect();
            format!("every {} ", names.join(", "))
        }
    };
    text.push_str(&due.date.to_string());
    if let Some(time) = due.time {
        text.push_str(&time.format(" %H:%M").to_string());
    }
    text
}

fn ordinal(n: u8) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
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
        plain_due(text).map(|due| {
            due.map(|due| {
                assert_eq!(due.time, None, "{text:?}");
                due.date
            })
        })
    }

    fn plain_due(text: &str) -> Result<Option<Due>, DueError> {
        parse_due(text, today()).map(|s| {
            s.map(|s| {
                assert_eq!(s.repeat, None, "{text:?}");
                s.due
            })
        })
    }

    fn every(text: &str) -> Result<(Due, Repeat), DueError> {
        let s = parse_due(text, today())?.expect("a schedule");
        Ok((s.due, s.repeat.expect("a repeat")))
    }

    fn on(days: &[Weekday]) -> Repeat {
        let mut set = WeekdaySet::EMPTY;
        for d in days {
            set.insert(*d);
        }
        Repeat::Weekly(set)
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
            parse_due("2/29", d(2027, 12, 1)).map(|s| s.map(|s| s.due)),
            Ok(Some(Due::on(d(2028, 2, 29))))
        );
    }

    #[test]
    fn a_trailing_time_sets_the_time_of_day() {
        assert_eq!(plain_due("today 1pm"), Ok(Some(Due::at(today(), t(13, 0)))));
        assert_eq!(
            plain_due("tmr 13:00"),
            Ok(Some(Due::at(d(2026, 12, 6), t(13, 0))))
        );
        assert_eq!(
            plain_due("fri 9am"),
            Ok(Some(Due::at(d(2026, 12, 11), t(9, 0))))
        );
        assert_eq!(
            plain_due("Fri 9 AM"),
            Ok(Some(Due::at(d(2026, 12, 11), t(9, 0))))
        );
        assert_eq!(
            plain_due("+3 9:30pm"),
            Ok(Some(Due::at(d(2026, 12, 8), t(21, 30))))
        );
        assert_eq!(
            plain_due("12/24 0:05"),
            Ok(Some(Due::at(d(2026, 12, 24), t(0, 5))))
        );
        assert_eq!(
            plain_due("2027-02-03 23:59"),
            Ok(Some(Due::at(d(2027, 2, 3), t(23, 59))))
        );
    }

    #[test]
    fn a_time_alone_means_today() {
        assert_eq!(plain_due("1pm"), Ok(Some(Due::at(today(), t(13, 0)))));
        assert_eq!(plain_due(" 7:15 "), Ok(Some(Due::at(today(), t(7, 15)))));
    }

    #[test]
    fn twelve_am_is_midnight_and_twelve_pm_is_noon() {
        assert_eq!(plain_due("today 12am"), Ok(Some(Due::at(today(), t(0, 0)))));
        assert_eq!(
            plain_due("today 12pm"),
            Ok(Some(Due::at(today(), t(12, 0))))
        );
        assert_eq!(
            plain_due("today 12:30am"),
            Ok(Some(Due::at(today(), t(0, 30))))
        );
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
            assert_eq!(plain_due(bad), Err(DueError), "{bad:?}");
        }
    }

    #[test]
    fn every_day_and_every_n_days_start_today() {
        assert_eq!(every("every day"), Ok((Due::on(today()), Repeat::Days(1))));
        assert_eq!(
            every("Every 2 days"),
            Ok((Due::on(today()), Repeat::Days(2)))
        );
        assert_eq!(
            every("every 1 day"),
            Ok((Due::on(today()), Repeat::Days(1)))
        );
        assert_eq!(
            every("every day 9am"),
            Ok((Due::at(today(), t(9, 0)), Repeat::Days(1)))
        );
        assert_eq!(
            every("every 3 days tmr 9:30 pm"),
            Ok((Due::at(d(2026, 12, 6), t(21, 30)), Repeat::Days(3)))
        );
    }

    #[test]
    fn every_weekday_starts_on_the_first_match_from_today() {
        let (sat, mon, thu) = (Weekday::Sat, Weekday::Mon, Weekday::Thu);
        assert_eq!(every("every sat"), Ok((Due::on(today()), on(&[sat]))));
        assert_eq!(
            every("every mon"),
            Ok((Due::on(d(2026, 12, 7)), on(&[mon])))
        );
        let both = Ok((Due::on(d(2026, 12, 7)), on(&[mon, thu])));
        assert_eq!(every("every mon,thu"), both);
        assert_eq!(every("every thu mon"), both);
        assert_eq!(every("every mon, thursday"), both);
        assert_eq!(
            every("every mon 8am"),
            Ok((Due::at(d(2026, 12, 7), t(8, 0)), on(&[mon])))
        );
    }

    fn monthly(days: &[u8]) -> Repeat {
        Repeat::Monthly(MonthlyDays::from_days(days.iter().copied()).unwrap())
    }

    #[test]
    fn every_week_and_month_repeat_on_the_first_day() {
        assert_eq!(
            every("every week"),
            Ok((Due::on(today()), on(&[Weekday::Sat])))
        );
        assert_eq!(
            every("every week tue"),
            Ok((Due::on(d(2026, 12, 8)), on(&[Weekday::Tue])))
        );
        assert_eq!(every("every month"), Ok((Due::on(today()), monthly(&[5]))));
        assert_eq!(
            every("every month 12/31"),
            Ok((Due::on(d(2026, 12, 31)), monthly(&[31])))
        );
        assert_eq!(
            every("every 31st"),
            Ok((Due::on(d(2026, 12, 31)), monthly(&[31])))
        );
        assert_eq!(
            every("every 1st"),
            Ok((Due::on(d(2027, 1, 1)), monthly(&[1])))
        );
        assert_eq!(
            every("every 10"),
            Ok((Due::on(d(2026, 12, 10)), monthly(&[10])))
        );
        assert_eq!(
            every("every 15th, 28th"),
            Ok((Due::on(d(2026, 12, 15)), monthly(&[15, 28])))
        );
        assert_eq!(
            every("every other sun"),
            Ok((Due::on(d(2026, 12, 6)), Repeat::Days(14)))
        );
        assert_eq!(
            every("every other day"),
            Ok((Due::on(today()), Repeat::Days(2)))
        );
        assert_eq!(
            every("every 2 weeks"),
            Ok((Due::on(today()), Repeat::Days(14)))
        );
        assert_eq!(
            every("every fri at 5pm"),
            Ok((Due::at(d(2026, 12, 11), t(17, 0)), on(&[Weekday::Fri])))
        );
    }

    #[test]
    fn bad_repeats_are_errors() {
        for bad in [
            "every",
            "every 0 days",
            "every 0 weeks",
            "every 0",
            "every 32",
            "every 32nd",
            "every 0th",
            "every year",
            "every other",
            "every other nope",
            "every day nope",
            "today every day",
        ] {
            assert_eq!(parse_due(bad, today()), Err(DueError), "{bad:?}");
        }
    }

    #[test]
    fn edit_text_reads_back_as_the_same_schedule() {
        let plain = |due| Schedule { due, repeat: None };
        let repeating = |due, repeat| Schedule {
            due,
            repeat: Some(repeat),
        };
        for schedule in [
            plain(Due::on(d(2027, 1, 4))),
            plain(Due::at(d(2026, 12, 9), t(13, 0))),
            plain(Due::at(d(2026, 12, 9), t(0, 5))),
            repeating(Due::on(d(2026, 12, 9)), Repeat::Days(1)),
            repeating(Due::at(d(2026, 12, 9), t(9, 0)), Repeat::Days(14)),
            repeating(Due::on(d(2026, 12, 10)), on(&[Weekday::Sun, Weekday::Thu])),
            repeating(Due::on(d(2027, 2, 28)), monthly(&[31])),
            repeating(Due::on(d(2027, 2, 22)), monthly(&[22])),
            repeating(Due::on(d(2027, 2, 12)), monthly(&[12])),
            repeating(Due::on(d(2026, 12, 15)), monthly(&[15, 28])),
        ] {
            let text = edit_text(schedule);
            assert_eq!(parse_due(&text, today()), Ok(Some(schedule)), "{text:?}");
        }
        assert_eq!(
            edit_text(repeating(Due::on(d(2027, 2, 28)), monthly(&[31]))),
            "every 31st 2027-02-28"
        );
        assert_eq!(
            edit_text(repeating(Due::on(d(2026, 12, 15)), monthly(&[15, 28]))),
            "every 15th, 28th 2026-12-15"
        );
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
