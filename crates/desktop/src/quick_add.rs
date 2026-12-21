//! Quick-add token extraction (`p1`..`p4`, `@label`, `#list`, trailing due/repeat)
//! and comma/space label list parsing.

use chrono::NaiveDate;
use todo_core::{INBOX, List, ListId, Priority, Schedule, normalize_labels};

use crate::due::parse_due;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickAdd {
    pub title: String,
    pub schedule: Option<Schedule>,
    pub priority: Priority,
    pub labels: Vec<String>,
    pub list_id: Option<ListId>,
}

/// Parses Todoist-style quick-add tokens out of a task line (`p1`..`p4`, `@label`, `#list`,
/// and a trailing due/repeat expression like `tomorrow at 9am` or `every 15th, 28th`).
/// If stripping tokens would leave an empty title, keeps the raw trimmed text untouched.
pub fn parse_quick_add(text: &str, lists: &[List], today: NaiveDate) -> QuickAdd {
    let trimmed = text.trim();
    let mut words: Vec<&str> = Vec::new();
    let mut priority = Priority::None;
    let mut raw_labels = Vec::new();
    let mut list_id = None;

    for token in trimmed.split_whitespace() {
        if let Some(p) = parse_priority_token(token) {
            priority = p;
            continue;
        }
        if let Some(label) = parse_label_token(token) {
            raw_labels.push(label.to_owned());
            continue;
        }
        if list_id.is_none()
            && let Some(id) = parse_list_token(token, lists)
        {
            list_id = Some(id);
            continue;
        }
        words.push(token);
    }

    let (title_words, schedule) = extract_trailing_schedule(&words, today);
    let title = title_words.join(" ");
    if title.is_empty() {
        return QuickAdd {
            title: trimmed.to_owned(),
            schedule: None,
            priority: Priority::None,
            labels: Vec::new(),
            list_id: None,
        };
    }

    QuickAdd {
        title,
        schedule,
        priority,
        labels: normalize_labels(raw_labels),
        list_id,
    }
}

/// Parses a comma- or whitespace-separated list of labels, stripping optional leading `@`.
pub fn parse_labels(text: &str) -> Vec<String> {
    normalize_labels(
        text.split(|c: char| c == ',' || c.is_whitespace())
            .map(str::to_owned),
    )
}

fn parse_priority_token(token: &str) -> Option<Priority> {
    match token.to_ascii_lowercase().as_str() {
        "p1" => Some(Priority::High),
        "p2" => Some(Priority::Medium),
        "p3" => Some(Priority::Low),
        "p4" => Some(Priority::None),
        _ => None,
    }
}

fn parse_label_token(token: &str) -> Option<&str> {
    let rest = token.strip_prefix('@')?.trim_end_matches(',');
    (!rest.is_empty() && !rest.contains('@')).then_some(rest)
}

fn parse_list_token(token: &str, lists: &[List]) -> Option<ListId> {
    let name = token.strip_prefix('#')?;
    if name.is_empty() {
        return None;
    }
    let needle = name.to_lowercase();
    if needle == "inbox" {
        return Some(INBOX);
    }
    lists
        .iter()
        .find(|list| {
            let candidate = list.name.to_lowercase();
            candidate == needle || candidate.replace(' ', "") == needle
        })
        .map(|list| list.id)
}

fn extract_trailing_schedule<'a>(
    words: &'a [&'a str],
    today: NaiveDate,
) -> (&'a [&'a str], Option<Schedule>) {
    if words.len() < 2 {
        return (words, None);
    }
    if let Some(ix) = words.iter().rposition(|w| w.eq_ignore_ascii_case("every"))
        && ix >= 1
    {
        let candidate = words[ix..].join(" ");
        if let Ok(Some(schedule)) = parse_due(&candidate, today) {
            return (&words[..ix], Some(schedule));
        }
    }
    let max_suffix = words.len().saturating_sub(1).min(4);
    for len in (1..=max_suffix).rev() {
        let start = words.len() - len;
        let suffix = &words[start..];
        let candidate = suffix.join(" ");
        if let Ok(Some(schedule)) = parse_due(&candidate, today) {
            return (&words[..start], Some(schedule));
        }
    }
    (words, None)
}

#[cfg(test)]
mod tests {
    use chrono::NaiveTime;
    use todo_core::{Due, MonthlyDays, Repeat};

    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn today() -> NaiveDate {
        day(2026, 12, 5)
    }

    #[test]
    fn plain_titles_stay_unchanged() {
        let parsed = parse_quick_add("buy milk", &[], today());
        assert_eq!(
            parsed,
            QuickAdd {
                title: "buy milk".into(),
                schedule: None,
                priority: Priority::None,
                labels: Vec::new(),
                list_id: None,
            }
        );
    }

    #[test]
    fn extracts_priority_labels_list_and_schedule() {
        let chores = List::new("Chores");
        let parsed = parse_quick_add(
            "Wash sheets every fri at 5pm #Chores @home p2",
            std::slice::from_ref(&chores),
            today(),
        );
        assert_eq!(parsed.title, "Wash sheets");
        assert_eq!(parsed.priority, Priority::Medium);
        assert_eq!(parsed.labels, ["home"]);
        assert_eq!(parsed.list_id, Some(chores.id));
        let sched = parsed.schedule.expect("schedule");
        assert_eq!(
            sched.due,
            Due::at(
                day(2026, 12, 11),
                NaiveTime::from_hms_opt(17, 0, 0).unwrap()
            )
        );
        assert!(sched.repeat.is_some());
    }

    #[test]
    fn unknown_hash_tokens_stay_in_the_title() {
        let parsed = parse_quick_add("Fix bug #42", &[], today());
        assert_eq!(parsed.title, "Fix bug #42");
        assert_eq!(parsed.list_id, None);
    }

    #[test]
    fn extracts_multi_day_monthly_repeat() {
        let parsed = parse_quick_add("Pay rent every 15th, 28th", &[], today());
        assert_eq!(parsed.title, "Pay rent");
        assert_eq!(
            parsed.schedule,
            Some(Schedule {
                due: Due::on(day(2026, 12, 15)),
                repeat: Some(Repeat::Monthly(MonthlyDays::from_days([15, 28]).unwrap())),
            })
        );
    }

    #[test]
    fn never_strips_the_entire_title() {
        let parsed = parse_quick_add("today", &[], today());
        assert_eq!(parsed.title, "today");
        assert_eq!(parsed.schedule, None);
    }

    #[test]
    fn parses_comma_and_space_separated_labels() {
        assert_eq!(
            parse_labels("@errands, phone, Errands"),
            ["errands", "phone"]
        );
    }
}
