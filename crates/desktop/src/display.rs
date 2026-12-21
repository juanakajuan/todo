//! A view's display options (sort, group, show completed) and the pure function that applies
//! them. The options are per view and per device: they live in the store's local `settings`
//! table, never in a `Snapshot`.

use std::cmp::{Ordering, Reverse};

use chrono::{Datelike, Days, Local, NaiveDate};
use todo_core::{INBOX, List, ListId, Task};

use crate::{View, home, notify};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    /// Undone first, then by due (undated last), then by title. The order before this menu.
    #[default]
    Smart,
    /// By due, undated last, then by title. Done tasks are not set apart.
    Due,
    /// Highest priority first (`High` -> `Medium` -> `Low` -> `None`), then due, then title.
    Priority,
    /// By title, ignoring case.
    Title,
    /// Oldest first. Tasks made before `Task::created_at` existed count as the oldest.
    Added,
}

impl Sort {
    pub const ALL: [Sort; 5] = [
        Sort::Smart,
        Sort::Due,
        Sort::Priority,
        Sort::Title,
        Sort::Added,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Sort::Smart => "Smart",
            Sort::Due => "Due date",
            Sort::Priority => "Priority",
            Sort::Title => "Title",
            Sort::Added => "Date added",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Sort::Smart => "smart",
            Sort::Due => "due",
            Sort::Priority => "priority",
            Sort::Title => "title",
            Sort::Added => "added",
        }
    }

    fn compare(self, a: &Task, b: &Task) -> Ordering {
        match self {
            Sort::Smart => (a.done, a.due.is_none(), a.due_at(), &a.title).cmp(&(
                b.done,
                b.due.is_none(),
                b.due_at(),
                &b.title,
            )),
            Sort::Due => (a.due.is_none(), a.due_at(), &a.title).cmp(&(
                b.due.is_none(),
                b.due_at(),
                &b.title,
            )),
            Sort::Priority => (Reverse(a.priority), a.due.is_none(), a.due_at(), &a.title).cmp(&(
                Reverse(b.priority),
                b.due.is_none(),
                b.due_at(),
                &b.title,
            )),
            Sort::Title => {
                (a.title.to_lowercase(), &a.title).cmp(&(b.title.to_lowercase(), &b.title))
            }
            Sort::Added => (a.created_at, &a.title).cmp(&(b.created_at, &b.title)),
        }
        .then(a.id.0.cmp(&b.id.0))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Group {
    #[default]
    None,
    /// By home list: Inbox, then the lists in sidebar order.
    List,
    /// Overdue, Today, Tomorrow, Later, No date, then Completed.
    Due,
    /// Overdue, then one section per scheduled calendar date, then Completed. Upcoming only.
    Date,
}

impl Group {
    /// The choices `view` offers.
    pub fn choices(view: &View) -> &'static [Group] {
        match view {
            View::Today => &[Group::None, Group::List],
            View::Upcoming => &[Group::Date, Group::List, Group::None],
            View::Label(_) => &[Group::None, Group::List, Group::Due],
            View::List(_) | View::Labels | View::Settings => &[Group::None, Group::Due],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Group::None => "None",
            Group::List => "List",
            Group::Due => "Due date",
            Group::Date => "Day",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Group::None => "none",
            Group::List => "list",
            Group::Due => "due",
            Group::Date => "date",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Display {
    pub sort: Sort,
    pub group: Group,
    pub show_completed: bool,
}

impl Display {
    /// Default options per view: Today and Label hide completed; Upcoming groups by day and hides
    /// completed; a list shows completed.
    pub fn default_for(view: &View) -> Self {
        match view {
            View::Today | View::Label(_) => Self {
                sort: Sort::Smart,
                group: Group::None,
                show_completed: false,
            },
            View::Upcoming => Self {
                sort: Sort::Smart,
                group: Group::Date,
                show_completed: false,
            },
            View::List(_) | View::Labels | View::Settings => Self {
                sort: Sort::Smart,
                group: Group::None,
                show_completed: true,
            },
        }
    }

    /// The `Store::setting` key that holds `view`'s options.
    pub fn key(view: &View) -> String {
        match view {
            View::Today => "display:today".into(),
            View::Upcoming => "display:upcoming".into(),
            View::Labels => "display:labels".into(),
            View::Label(tag) => format!("display:label:{tag}"),
            View::List(id) => format!("display:{}", id.0),
            View::Settings => "display:settings".into(),
        }
    }

    /// The stored form: `sort=due;group=none;completed=1`.
    pub fn encode(self) -> String {
        format!(
            "sort={};group={};completed={}",
            self.sort.name(),
            self.group.name(),
            u8::from(self.show_completed)
        )
    }

    /// Reads the stored form. A missing, unknown or out-of-place field keeps `view`'s
    /// default, so a bad row never hides tasks for good.
    pub fn decode(view: &View, text: &str) -> Self {
        let mut display = Self::default_for(view);
        for (key, value) in text.split(';').filter_map(|f| f.split_once('=')) {
            match key {
                "sort" => {
                    if let Some(sort) = Sort::ALL.into_iter().find(|s| s.name() == value) {
                        display.sort = sort;
                    }
                }
                "group" => {
                    if let Some(&group) = Group::choices(view).iter().find(|g| g.name() == value) {
                        display.group = group;
                    }
                }
                "completed" => match value {
                    "1" => display.show_completed = true,
                    "0" => display.show_completed = false,
                    _ => {}
                },
                _ => {}
            }
        }
        display
    }
}

/// A due-date group, in the order they show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DueGroup {
    Overdue,
    Today,
    Tomorrow,
    Later,
    NoDate,
    Completed,
}

impl DueGroup {
    fn of(task: &Task, today: NaiveDate) -> Self {
        match task.due {
            _ if task.done => DueGroup::Completed,
            None => DueGroup::NoDate,
            Some(d) if d < today => DueGroup::Overdue,
            Some(d) if d == today => DueGroup::Today,
            Some(d) if Some(d) == today.checked_add_days(Days::new(1)) => DueGroup::Tomorrow,
            Some(_) => DueGroup::Later,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DueGroup::Overdue => "Overdue",
            DueGroup::Today => "Today",
            DueGroup::Tomorrow => "Tomorrow",
            DueGroup::Later => "Later",
            DueGroup::NoDate => "No date",
            DueGroup::Completed => "Completed",
        }
    }
}

/// The title over a group of rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heading {
    List(ListId),
    Due(DueGroup),
    Date(NaiveDate),
}

/// Rows under one heading. With `Group::None` there is one section, with no heading.
#[derive(Debug, PartialEq)]
pub struct Section {
    pub heading: Option<Heading>,
    pub tasks: Vec<Task>,
}

/// Whether `task` belongs in `view`. Settings and Labels show no tasks directly.
fn belongs(task: &Task, lists: &[List], view: &View, display: Display, today: NaiveDate) -> bool {
    let completed_ok = display.show_completed || !task.done;
    match view {
        View::Settings | View::Labels => false,
        View::List(id) => completed_ok && home(task.list_id, lists) == *id,
        View::Upcoming => completed_ok && task.due.is_some(),
        View::Label(tag) => completed_ok && task.labels.iter().any(|l| l.eq_ignore_ascii_case(tag)),
        View::Today => {
            notify::is_due(task, today)
                || (display.show_completed
                    && task.done
                    && task.due.is_some_and(|due| due <= today)
                    && task.updated_at.with_timezone(&Local).date_naive() == today)
        }
    }
}

/// The tasks `view` shows, filtered, sorted and grouped as `display` says. Empty groups are
/// left out. `lists` is in sidebar order.
pub fn arrange(
    live: &[Task],
    lists: &[List],
    view: &View,
    display: Display,
    today: NaiveDate,
) -> Vec<Section> {
    let mut tasks: Vec<Task> = live
        .iter()
        .filter(|t| belongs(t, lists, view, display, today))
        .cloned()
        .collect();
    tasks.sort_by(|a, b| display.sort.compare(a, b));
    let heading = |t: &Task| match display.group {
        Group::None => None,
        Group::List => Some(Heading::List(home(t.list_id, lists))),
        Group::Due => Some(Heading::Due(DueGroup::of(t, today))),
        Group::Date => {
            if t.done {
                Some(Heading::Due(DueGroup::Completed))
            } else if let Some(d) = t.due {
                if d < today {
                    Some(Heading::Due(DueGroup::Overdue))
                } else {
                    Some(Heading::Date(d))
                }
            } else {
                Some(Heading::Due(DueGroup::NoDate))
            }
        }
    };
    let rank = |h: Option<Heading>| match h {
        None | Some(Heading::Due(DueGroup::Overdue)) => (0u8, 0i64),
        Some(Heading::Date(d)) => (1, d.num_days_from_ce().into()),
        Some(Heading::Due(g)) => (2, g as i64),
        Some(Heading::List(id)) if id == INBOX => (0, 0),
        Some(Heading::List(id)) => (
            1,
            i64::try_from(lists.iter().position(|l| l.id == id).unwrap_or(0)).unwrap_or(0),
        ),
    };
    tasks.sort_by_key(|t| rank(heading(t)));
    let mut sections: Vec<Section> = Vec::new();
    for task in tasks {
        let h = heading(&task);
        match sections.last_mut() {
            Some(s) if s.heading == h => s.tasks.push(task),
            _ => sections.push(Section {
                heading: h,
                tasks: vec![task],
            }),
        }
    }
    sections
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, NaiveTime, TimeZone, Utc};
    use todo_core::Due;
    use uuid::Uuid;

    use super::*;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
    }

    const TODAY: u32 = 10;

    fn task(list: ListId, title: &str, due: Option<u32>, done: bool) -> Task {
        let mut t = Task::new(list, title);
        t.due = due.map(day);
        t.done = done;
        t
    }

    fn titles(sections: &[Section]) -> Vec<Vec<String>> {
        sections
            .iter()
            .map(|s| s.tasks.iter().map(|t| t.title.clone()).collect())
            .collect()
    }

    fn list_view(live: &[Task], display: Display) -> Vec<Section> {
        arrange(live, &[], &View::List(INBOX), display, day(TODAY))
    }

    fn with(sort: Sort, group: Group, show_completed: bool) -> Display {
        Display {
            sort,
            group,
            show_completed,
        }
    }

    #[test]
    fn the_default_is_the_old_order() {
        let mut timed = task(INBOX, "b timed", Some(TODAY), false);
        timed.set_due(Some(Due::at(
            day(TODAY),
            NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
        )));
        let live = [
            task(INBOX, "done", Some(1), true),
            task(INBOX, "undated", None, false),
            task(INBOX, "c later", Some(20), false),
            task(INBOX, "a today", Some(TODAY), false),
            timed,
        ];
        let sections = list_view(&live, Display::default_for(&View::List(INBOX)));
        assert_eq!(
            titles(&sections),
            [["b timed", "a today", "c later", "undated", "done"]]
        );
        assert_eq!(sections[0].heading, None);
    }

    #[test]
    fn each_sort_orders_by_its_own_key() {
        let mut first = task(INBOX, "Zebra", Some(12), true);
        first.created_at = None;
        let mut second = task(INBOX, "apple", None, false);
        second.created_at = Some(Utc::now());
        let mut third = task(INBOX, "Mango", Some(11), false);
        third.created_at = second.created_at.map(|t| t + Duration::seconds(1));
        let live = [second, third, first];
        let order = |sort| titles(&list_view(&live, with(sort, Group::None, true)));
        assert_eq!(order(Sort::Smart), [["Mango", "apple", "Zebra"]]);
        assert_eq!(order(Sort::Due), [["Mango", "Zebra", "apple"]]);
        assert_eq!(order(Sort::Title), [["apple", "Mango", "Zebra"]]);
        assert_eq!(order(Sort::Added), [["Zebra", "apple", "Mango"]]);
    }

    #[test]
    fn hiding_completed_drops_done_tasks_from_a_list() {
        let live = [
            task(INBOX, "open", None, false),
            task(INBOX, "done", None, true),
        ];
        assert_eq!(
            titles(&list_view(&live, with(Sort::Smart, Group::None, false))),
            [["open"]]
        );
    }

    #[test]
    fn grouping_by_due_buckets_by_date_and_puts_done_tasks_last() {
        let live = [
            task(INBOX, "done", Some(1), true),
            task(INBOX, "none", None, false),
            task(INBOX, "later", Some(20), false),
            task(INBOX, "tomorrow", Some(TODAY + 1), false),
            task(INBOX, "today", Some(TODAY), false),
            task(INBOX, "late", Some(2), false),
        ];
        let sections = list_view(&live, with(Sort::Title, Group::Due, true));
        let headings: Vec<_> = sections.iter().map(|s| s.heading).collect();
        assert_eq!(
            headings,
            [
                DueGroup::Overdue,
                DueGroup::Today,
                DueGroup::Tomorrow,
                DueGroup::Later,
                DueGroup::NoDate,
                DueGroup::Completed,
            ]
            .map(|g| Some(Heading::Due(g)))
        );
        assert_eq!(
            titles(&sections),
            [
                ["late"],
                ["today"],
                ["tomorrow"],
                ["later"],
                ["none"],
                ["done"]
            ]
        );
    }

    #[test]
    fn today_groups_by_list_in_sidebar_order_with_inbox_first() {
        let lists = [List::new("A"), List::new("B")];
        let (a, b) = (lists[0].id, lists[1].id);
        let gone = ListId(Uuid::new_v4());
        let live = [
            task(b, "b2", Some(TODAY), false),
            task(a, "a1", Some(TODAY), false),
            task(gone, "orphan", Some(TODAY), false),
            task(b, "b1", Some(TODAY), false),
            task(INBOX, "later", Some(TODAY + 1), false),
        ];
        let display = with(Sort::Title, Group::List, false);
        let sections = arrange(&live, &lists, &View::Today, display, day(TODAY));
        let headings: Vec<_> = sections.iter().map(|s| s.heading).collect();
        assert_eq!(headings, [INBOX, a, b].map(|id| Some(Heading::List(id))));
        assert_eq!(
            titles(&sections),
            [vec!["orphan"], vec!["a1"], vec!["b1", "b2"]]
        );
    }

    #[test]
    fn today_shows_completed_tasks_only_when_asked_and_only_those_done_today() {
        let noon = |d| {
            Local
                .from_local_datetime(&day(d).and_hms_opt(12, 0, 0).unwrap())
                .unwrap()
                .to_utc()
        };
        let mut done_today = task(INBOX, "done today", Some(3), true);
        done_today.updated_at = noon(TODAY);
        let mut done_before = task(INBOX, "done before", Some(3), true);
        done_before.updated_at = noon(TODAY - 1);
        let live = [done_today, done_before, task(INBOX, "open", Some(3), false)];
        let view = |show_completed| {
            let display = with(Sort::Smart, Group::None, show_completed);
            titles(&arrange(&live, &[], &View::Today, display, day(TODAY)))
        };
        assert_eq!(view(false), [["open"]]);
        assert_eq!(view(true), [["open", "done today"]]);
    }

    #[test]
    fn the_stored_form_round_trips_and_bad_fields_keep_the_default() {
        let list = View::List(INBOX);
        let d = with(Sort::Added, Group::Due, false);
        assert_eq!(d.encode(), "sort=added;group=due;completed=0");
        assert_eq!(Display::decode(&list, &d.encode()), d);
        assert_eq!(
            Display::decode(&View::Today, "sort=bogus;group=due;completed=maybe"),
            Display::default_for(&View::Today)
        );
        assert_eq!(Display::decode(&list, ""), Display::default_for(&list));
    }

    #[test]
    fn upcoming_groups_overdue_then_each_calendar_date() {
        let live = [
            task(INBOX, "undated", None, false),
            task(INBOX, "later", Some(15), false),
            task(INBOX, "today", Some(TODAY), false),
            task(INBOX, "late", Some(8), false),
            task(INBOX, "done", Some(TODAY), true),
        ];
        let sections = arrange(
            &live,
            &[],
            &View::Upcoming,
            Display::default_for(&View::Upcoming),
            day(TODAY),
        );
        let headings: Vec<_> = sections.iter().map(|s| s.heading).collect();
        assert_eq!(
            headings,
            [
                Some(Heading::Due(DueGroup::Overdue)),
                Some(Heading::Date(day(TODAY))),
                Some(Heading::Date(day(15))),
            ]
        );
        assert_eq!(titles(&sections), [["late"], ["today"], ["later"]]);
    }

    #[test]
    fn label_view_filters_by_tag_ignoring_case() {
        let mut tagged = task(INBOX, "call", None, false);
        tagged.set_labels(["Phone".into()]);
        let live = [tagged, task(INBOX, "other", None, false)];
        let view = View::Label("phone".into());
        let sections = arrange(&live, &[], &view, Display::default_for(&view), day(TODAY));
        assert_eq!(titles(&sections), [["call"]]);
    }
}
