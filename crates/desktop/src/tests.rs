use chrono::{NaiveDate, NaiveTime};
use gpui::{AppContext, Entity, TestAppContext, VisualTestContext, px};
use todo_core::{Due, INBOX, List, ListId, Priority, Repeat, Schedule, Task};
use todo_store::Store;
use uuid::Uuid;

use crate::{
    TodoApp, View, bind_keys,
    display::{Display, DueGroup, Heading, Sort},
    hub::Hub,
    theme::Theme,
};

const INBOX_VIEW: View = View::List(INBOX);

/// Opens the app on Inbox, where most tests start. `start` keeps the launch view.
fn launch(cx: &mut TestAppContext) -> (Entity<TodoApp>, &mut VisualTestContext) {
    let (app, cx) = start(cx);
    cx.simulate_keystrokes("secondary-2");
    assert_eq!(current(&app, cx), INBOX_VIEW);
    (app, cx)
}

fn start(cx: &mut TestAppContext) -> (Entity<TodoApp>, &mut VisualTestContext) {
    start_with(cx, Store::open_in_memory().unwrap())
}

fn start_with(cx: &mut TestAppContext, store: Store) -> (Entity<TodoApp>, &mut VisualTestContext) {
    cx.update(|cx| {
        cx.set_global(Theme::dark());
        bind_keys(cx);
    });
    let (app, cx) = cx.add_window_view(|window, cx| {
        let hub = cx.new(|cx| {
            let mut hub = Hub::new(store, None, None, cx);
            hub.now = || date(2026, 12, 5).and_hms_opt(10, 0, 0).unwrap();
            hub
        });
        TodoApp::new(hub, window, cx)
    });
    (app, cx)
}

fn hub(app: &Entity<TodoApp>, cx: &mut VisualTestContext) -> Entity<Hub> {
    app.read_with(cx, |app, _| app.hub.clone())
}

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn all(app: &Entity<TodoApp>, cx: &mut VisualTestContext) -> Vec<Task> {
    app.read_with(cx, |app, _| app.store.lock().unwrap().all().unwrap())
}

fn titles(app: &Entity<TodoApp>, cx: &mut VisualTestContext) -> Vec<String> {
    app.read_with(cx, |app, _| {
        app.tasks.iter().map(|t| t.title.clone()).collect()
    })
}

#[gpui::test]
fn typing_in_the_add_input_and_pressing_enter_adds_a_task(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    cx.simulate_keystrokes("secondary-n");
    cx.simulate_input("buy milk");
    cx.simulate_keystrokes("enter");
    let tasks = all(&app, cx);
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].title, "buy milk");
    assert_eq!(tasks[0].list_id, INBOX);
    assert!(!tasks[0].done && !tasks[0].deleted);
    app.read_with(cx, |app, _| assert_eq!(app.selected, Some(tasks[0].id)));
}

#[gpui::test]
fn the_add_input_clears_and_keeps_focus_after_adding(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    cx.simulate_keystrokes("secondary-n");
    cx.simulate_input("one");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("two");
    cx.simulate_keystrokes("enter");
    assert_eq!(titles(&app, cx), ["one", "two"]);
}

#[gpui::test]
fn blank_titles_are_ignored(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    cx.simulate_keystrokes("secondary-n enter");
    cx.simulate_input("   ");
    cx.simulate_keystrokes("enter");
    assert_eq!(all(&app, cx), Vec::<Task>::new());
}

fn seed(app: &Entity<TodoApp>, cx: &mut VisualTestContext, titles: &[&str]) {
    for title in titles {
        app.update(cx, |app, cx| app.save(Task::new(INBOX, *title), cx));
    }
}

fn task(app: &Entity<TodoApp>, cx: &mut VisualTestContext, title: &str) -> Task {
    all(app, cx)
        .into_iter()
        .find(|t| t.title == title)
        .unwrap_or_else(|| panic!("no task titled {title:?}"))
}

fn selected_title(app: &Entity<TodoApp>, cx: &mut VisualTestContext) -> Option<String> {
    app.read_with(cx, |app, _| {
        let id = app.selected?;
        app.tasks
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.title.clone())
    })
}

#[gpui::test]
fn j_and_k_move_the_selection_and_clamp_at_the_ends(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["a", "b", "c"]);
    assert_eq!(selected_title(&app, cx), None);
    cx.simulate_keystrokes("j");
    assert_eq!(selected_title(&app, cx).as_deref(), Some("a"));
    cx.simulate_keystrokes("j down");
    assert_eq!(selected_title(&app, cx).as_deref(), Some("c"));
    cx.simulate_keystrokes("j");
    assert_eq!(selected_title(&app, cx).as_deref(), Some("c"));
    cx.simulate_keystrokes("k up");
    assert_eq!(selected_title(&app, cx).as_deref(), Some("a"));
    cx.simulate_keystrokes("k");
    assert_eq!(selected_title(&app, cx).as_deref(), Some("a"));
}

#[gpui::test]
fn space_toggles_done_and_the_selection_follows_the_task(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["a", "b"]);
    cx.simulate_keystrokes("j space");
    assert!(task(&app, cx, "a").done);
    assert_eq!(selected_title(&app, cx).as_deref(), Some("a"));
    assert_eq!(titles(&app, cx), ["b", "a"]);
    cx.simulate_keystrokes("space");
    assert!(!task(&app, cx, "a").done);
}

#[gpui::test]
fn enter_edits_the_title_and_enter_commits(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["milk"]);
    cx.simulate_keystrokes("j enter");
    cx.simulate_input(" now");
    cx.simulate_keystrokes("enter");
    assert_eq!(titles(&app, cx), ["milk now"]);
    assert_eq!(all(&app, cx).len(), 1);
    cx.simulate_keystrokes("space");
    assert!(task(&app, cx, "milk now").done);
}

#[gpui::test]
fn escape_cancels_an_edit(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["milk"]);
    cx.simulate_keystrokes("j enter");
    cx.simulate_input(" now");
    cx.simulate_keystrokes("escape");
    assert_eq!(titles(&app, cx), ["milk"]);
    cx.simulate_keystrokes("space");
    assert!(task(&app, cx, "milk").done);
}

#[gpui::test]
fn clearing_the_title_and_committing_keeps_the_old_title(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["milk"]);
    cx.simulate_keystrokes("j enter secondary-a backspace enter");
    assert_eq!(titles(&app, cx), ["milk"]);
}

#[gpui::test]
fn delete_tombstones_the_task_and_selects_its_neighbour(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["a", "b", "c"]);
    cx.simulate_keystrokes("j j backspace");
    let b = task(&app, cx, "b");
    assert!(b.deleted);
    assert_eq!(all(&app, cx).len(), 3);
    assert_eq!(titles(&app, cx), ["a", "c"]);
    assert_eq!(selected_title(&app, cx).as_deref(), Some("c"));
    cx.simulate_keystrokes("delete");
    assert!(task(&app, cx, "c").deleted);
    assert_eq!(selected_title(&app, cx).as_deref(), Some("a"));
    cx.simulate_keystrokes("secondary-backspace");
    assert_eq!(titles(&app, cx), Vec::<String>::new());
    assert_eq!(all(&app, cx).len(), 3);
}

#[gpui::test]
fn every_edit_advances_updated_at(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["a"]);
    let before = task(&app, cx, "a").updated_at;
    cx.simulate_keystrokes("j space");
    assert!(task(&app, cx, "a").updated_at > before);
}

#[gpui::test]
fn browsing_keys_are_text_while_typing_and_escape_keeps_the_draft(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["a"]);
    cx.simulate_keystrokes("secondary-n");
    cx.simulate_input("j k space");
    cx.simulate_keystrokes("escape");
    assert!(!task(&app, cx, "a").done);
    cx.simulate_keystrokes("secondary-n enter");
    assert_eq!(titles(&app, cx), ["a", "j k space"]);
}

fn lists(app: &Entity<TodoApp>, cx: &mut VisualTestContext) -> Vec<List> {
    app.read_with(cx, |app, _| {
        app.store.lock().unwrap().all::<List>().unwrap()
    })
}

fn list(app: &Entity<TodoApp>, cx: &mut VisualTestContext, name: &str) -> List {
    lists(app, cx)
        .into_iter()
        .find(|l| l.name == name)
        .unwrap_or_else(|| panic!("no list named {name:?}"))
}

fn current(app: &Entity<TodoApp>, cx: &mut VisualTestContext) -> View {
    app.read_with(cx, |app, _| app.current.clone())
}

fn sidebar(app: &Entity<TodoApp>, cx: &mut VisualTestContext) -> Vec<String> {
    app.read_with(cx, |app, _| {
        app.sidebar().into_iter().map(|(_, name)| name).collect()
    })
}

fn create_list(app: &Entity<TodoApp>, cx: &mut VisualTestContext, name: &str) {
    cx.simulate_keystrokes("secondary-shift-n");
    cx.simulate_input(name);
    cx.simulate_keystrokes("enter escape");
    let shown = app.read_with(cx, |app, _| app.title(&app.current));
    assert_eq!(shown, name);
}

fn add_task(cx: &mut VisualTestContext, title: &str) {
    cx.simulate_keystrokes("secondary-n");
    cx.simulate_input(title);
    cx.simulate_keystrokes("enter escape");
}

#[gpui::test]
fn creating_a_list_with_the_keyboard_makes_it_current(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    assert_eq!(current(&app, cx), INBOX_VIEW);
    cx.simulate_keystrokes("secondary-shift-n");
    cx.simulate_input("Home");
    cx.simulate_keystrokes("enter");
    let home = list(&app, cx, "Home");
    assert!(!home.deleted);
    assert_eq!(current(&app, cx), View::List(home.id));
    assert_eq!(sidebar(&app, cx), ["Today", "Inbox", "Home"]);
}

#[gpui::test]
fn blank_list_names_are_ignored_and_escape_leaves_the_input(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    cx.simulate_keystrokes("secondary-shift-n");
    cx.simulate_input("   ");
    cx.simulate_keystrokes("enter");
    assert_eq!(lists(&app, cx), Vec::<List>::new());
    cx.simulate_keystrokes("escape secondary-n");
    cx.simulate_input("a");
    cx.simulate_keystrokes("enter");
    assert_eq!(titles(&app, cx), ["a"]);
}

#[gpui::test]
fn tasks_are_added_to_the_current_list_and_not_shown_in_inbox(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["inbox task"]);
    create_list(&app, cx, "Home");
    add_task(cx, "milk");
    let home = list(&app, cx, "Home");
    assert_eq!(task(&app, cx, "milk").list_id, home.id);
    assert_eq!(titles(&app, cx), ["milk"]);
    cx.simulate_keystrokes("secondary-2");
    assert_eq!(current(&app, cx), INBOX_VIEW);
    assert_eq!(titles(&app, cx), ["inbox task"]);
}

#[gpui::test]
fn secondary_digits_select_sidebar_entries_sorted_by_name(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    create_list(&app, cx, "Work");
    create_list(&app, cx, "Home");
    assert_eq!(sidebar(&app, cx), ["Today", "Inbox", "Home", "Work"]);
    cx.simulate_keystrokes("secondary-1");
    assert_eq!(current(&app, cx), View::Today);
    cx.simulate_keystrokes("secondary-2");
    assert_eq!(current(&app, cx), INBOX_VIEW);
    cx.simulate_keystrokes("secondary-4");
    assert_eq!(current(&app, cx), View::List(list(&app, cx, "Work").id));
    cx.simulate_keystrokes("secondary-3");
    assert_eq!(current(&app, cx), View::List(list(&app, cx, "Home").id));
    cx.simulate_keystrokes("secondary-9");
    assert_eq!(current(&app, cx), View::List(list(&app, cx, "Home").id));
}

#[gpui::test]
fn switching_lists_resets_the_task_selection(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["a"]);
    cx.simulate_keystrokes("j");
    assert_eq!(selected_title(&app, cx).as_deref(), Some("a"));
    create_list(&app, cx, "Home");
    assert_eq!(selected_title(&app, cx), None);
    cx.simulate_keystrokes("secondary-2");
    assert_eq!(selected_title(&app, cx), None);
}

#[gpui::test]
fn secondary_r_renames_the_current_list_and_escape_cancels(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    create_list(&app, cx, "Home");
    let before = list(&app, cx, "Home");
    cx.simulate_keystrokes("secondary-r secondary-a");
    cx.simulate_input("Nope");
    cx.simulate_keystrokes("escape");
    assert_eq!(lists(&app, cx), std::slice::from_ref(&before));

    cx.simulate_keystrokes("secondary-r secondary-a");
    cx.simulate_input("House");
    cx.simulate_keystrokes("enter");
    let after = list(&app, cx, "House");
    assert_eq!(after.id, before.id);
    assert!(after.updated_at > before.updated_at);
    assert_eq!(sidebar(&app, cx), ["Today", "Inbox", "House"]);
    assert_eq!(current(&app, cx), View::List(before.id));
}

#[gpui::test]
fn inbox_cannot_be_renamed_or_deleted(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["a"]);
    cx.simulate_keystrokes("secondary-r");
    cx.simulate_input("x");
    cx.simulate_keystrokes("enter secondary-shift-backspace");
    assert_eq!(current(&app, cx), INBOX_VIEW);
    assert_eq!(lists(&app, cx), Vec::<List>::new());
    assert_eq!(titles(&app, cx), ["a"]);
    assert!(!task(&app, cx, "a").deleted);
}

#[gpui::test]
fn deleting_a_list_tombstones_it_and_its_tasks_and_returns_to_inbox(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["keep"]);
    create_list(&app, cx, "Home");
    create_list(&app, cx, "Work");
    add_task(cx, "work task");
    cx.simulate_keystrokes("secondary-3");
    add_task(cx, "milk");
    add_task(cx, "eggs");
    cx.simulate_keystrokes("secondary-shift-backspace enter");

    assert_eq!(current(&app, cx), INBOX_VIEW);
    assert!(list(&app, cx, "Home").deleted);
    assert!(!list(&app, cx, "Work").deleted);
    assert!(task(&app, cx, "milk").deleted && task(&app, cx, "eggs").deleted);
    assert!(!task(&app, cx, "work task").deleted && !task(&app, cx, "keep").deleted);
    assert_eq!(sidebar(&app, cx), ["Today", "Inbox", "Work"]);
    assert_eq!(titles(&app, cx), ["keep"]);
}

#[gpui::test]
fn a_task_in_a_missing_list_shows_in_inbox(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    let orphan = Task::new(ListId(Uuid::new_v4()), "orphan");
    app.update(cx, |app, cx| app.save(orphan, cx));
    assert_eq!(titles(&app, cx), ["orphan"]);

    let gone = List::new("gone");
    let stranded = Task::new(gone.id, "stranded");
    app.update(cx, |app, cx| {
        app.save_all(vec![stranded], vec![gone.clone()], cx);
    });
    assert_eq!(titles(&app, cx), ["orphan"]);
    cx.simulate_keystrokes("secondary-3");
    assert_eq!(titles(&app, cx), ["stranded"]);

    let mut tombstone = gone;
    tombstone.deleted = true;
    app.update(cx, |app, cx| app.save_all(Vec::new(), vec![tombstone], cx));
    assert_eq!(current(&app, cx), INBOX_VIEW);
    assert_eq!(titles(&app, cx), ["orphan", "stranded"]);
}

fn due(app: &Entity<TodoApp>, cx: &mut VisualTestContext, title: &str) -> Option<NaiveDate> {
    task(app, cx, title).due
}

fn editing_due(app: &Entity<TodoApp>, cx: &mut VisualTestContext) -> bool {
    app.read_with(cx, |app, _| {
        matches!(app.mode, crate::Mode::EditingDue { .. })
    })
}

#[gpui::test]
fn d_sets_the_due_date_from_a_word(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["milk"]);
    let before = task(&app, cx, "milk").updated_at;
    cx.simulate_keystrokes("j d");
    cx.simulate_input("tomorrow");
    cx.simulate_keystrokes("enter");
    assert_eq!(due(&app, cx, "milk"), Some(date(2026, 12, 6)));
    assert!(task(&app, cx, "milk").updated_at > before);
    assert!(!editing_due(&app, cx));
    cx.simulate_keystrokes("space");
    assert!(task(&app, cx, "milk").done);
}

#[gpui::test]
fn an_invalid_due_keeps_the_input_open_and_saves_nothing(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["milk"]);
    let before = task(&app, cx, "milk");
    cx.simulate_keystrokes("j d");
    cx.simulate_input("someday");
    cx.simulate_keystrokes("enter");
    assert!(editing_due(&app, cx));
    app.read_with(cx, |app, _| match &app.mode {
        crate::Mode::EditingDue { error, .. } => assert!(error.is_some()),
        _ => unreachable!(),
    });
    assert_eq!(task(&app, cx, "milk"), before);

    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("+3");
    cx.simulate_keystrokes("enter");
    assert!(!editing_due(&app, cx));
    assert_eq!(due(&app, cx, "milk"), Some(date(2026, 12, 8)));
}

#[gpui::test]
fn an_empty_due_clears_the_date(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    let mut dated = Task::new(INBOX, "milk");
    dated.due = Some(date(2026, 12, 9));
    app.update(cx, |app, cx| app.save(dated, cx));
    cx.simulate_keystrokes("j d secondary-a backspace enter");
    assert_eq!(due(&app, cx, "milk"), None);
}

#[gpui::test]
fn the_due_input_starts_with_the_current_date_so_enter_keeps_it(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    let mut dated = Task::new(INBOX, "milk");
    dated.due = Some(date(2026, 12, 9));
    app.update(cx, |app, cx| app.save(dated, cx));
    let before = task(&app, cx, "milk");
    cx.simulate_keystrokes("j d enter");
    assert_eq!(task(&app, cx, "milk"), before);
}

fn time(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).unwrap()
}

#[gpui::test]
fn a_trailing_time_sets_the_due_time(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["call"]);
    cx.simulate_keystrokes("j d");
    cx.simulate_input("fri 9:30am");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        task(&app, cx, "call").due_at(),
        Some(Due::at(date(2026, 12, 11), time(9, 30)))
    );

    cx.simulate_keystrokes("d secondary-a");
    cx.simulate_input("mon");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        task(&app, cx, "call").due_at(),
        Some(Due::on(date(2026, 12, 7)))
    );
}

#[gpui::test]
fn the_due_input_starts_with_the_current_time_so_enter_keeps_it(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    let mut timed = Task::new(INBOX, "call");
    timed.set_due(Some(Due::at(date(2026, 12, 9), time(13, 0))));
    app.update(cx, |app, cx| app.save(timed, cx));
    let before = task(&app, cx, "call");
    cx.simulate_keystrokes("j d");
    app.read_with(cx, |app, cx| match &app.mode {
        crate::Mode::EditingDue { input, .. } => {
            assert_eq!(input.read(cx).text(), "2026-12-09 13:00");
        }
        _ => unreachable!(),
    });
    cx.simulate_keystrokes("enter");
    assert_eq!(task(&app, cx, "call"), before);
}

#[gpui::test]
fn completing_a_repeating_task_moves_its_due_instead_of_checking_it_off(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["vacuum"]);
    cx.simulate_keystrokes("j d");
    cx.simulate_input("every 3 days 9am");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        task(&app, cx, "vacuum").schedule(),
        Some(Schedule {
            due: Due::at(date(2026, 12, 5), time(9, 0)),
            repeat: Some(Repeat::Days(3)),
        })
    );

    cx.simulate_keystrokes("space");
    let vacuum = task(&app, cx, "vacuum");
    assert!(!vacuum.done);
    assert_eq!(
        vacuum.due_at(),
        Some(Due::at(date(2026, 12, 8), time(9, 0)))
    );

    cx.simulate_keystrokes("d");
    app.read_with(cx, |app, cx| match &app.mode {
        crate::Mode::EditingDue { input, .. } => {
            assert_eq!(input.read(cx).text(), "every 3 days 2026-12-08 09:00");
        }
        _ => unreachable!(),
    });
    cx.simulate_keystrokes("secondary-a backspace enter");
    assert_eq!(task(&app, cx, "vacuum").schedule(), None);
    cx.simulate_keystrokes("space");
    assert!(
        task(&app, cx, "vacuum").done,
        "without a repeat it checks off"
    );
}

#[gpui::test]
fn escape_cancels_a_due_edit(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["milk"]);
    cx.simulate_keystrokes("j d");
    cx.simulate_input("today");
    cx.simulate_keystrokes("escape");
    assert!(!editing_due(&app, cx));
    assert_eq!(due(&app, cx, "milk"), None);
    cx.simulate_keystrokes("space");
    assert!(task(&app, cx, "milk").done);
}

#[gpui::test]
fn d_does_nothing_without_a_selection_and_is_text_while_typing(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["milk"]);
    cx.simulate_keystrokes("d");
    assert!(!editing_due(&app, cx));
    cx.simulate_keystrokes("secondary-n");
    cx.simulate_input("d");
    assert!(!editing_due(&app, cx));
}

#[gpui::test]
fn dated_tasks_sort_first_soonest_first_and_done_tasks_last(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    let mut tasks = Vec::new();
    for (title, due, done) in [
        ("a undated", None, false),
        ("b later", Some(date(2026, 12, 20)), false),
        ("c soon", Some(date(2026, 12, 6)), false),
        ("d overdue", Some(date(2026, 12, 1)), false),
        ("e done", Some(date(2026, 12, 2)), true),
        ("f same day", Some(date(2026, 12, 6)), false),
    ] {
        let mut t = Task::new(INBOX, title);
        t.due = due;
        t.done = done;
        tasks.push(t);
    }
    app.update(cx, |app, cx| app.save_all(tasks, Vec::new(), cx));
    assert_eq!(
        titles(&app, cx),
        [
            "d overdue",
            "c soon",
            "f same day",
            "b later",
            "a undated",
            "e done"
        ]
    );
}

#[gpui::test]
fn within_a_day_timed_tasks_sort_first_in_time_order(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    let tasks = [
        ("a untimed", None),
        ("b 1pm", Some(time(13, 0))),
        ("c 9am", Some(time(9, 0))),
    ]
    .map(|(title, at)| {
        let mut t = Task::new(INBOX, title);
        t.set_due(Some(Due {
            date: date(2026, 12, 6),
            time: at,
        }));
        t
    });
    app.update(cx, |app, cx| app.save_all(tasks.to_vec(), Vec::new(), cx));
    assert_eq!(titles(&app, cx), ["c 9am", "b 1pm", "a untimed"]);
}

#[gpui::test]
fn a_timed_task_notifies_at_its_time_with_the_time_in_the_body(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["call"]);
    cx.simulate_keystrokes("j d");
    cx.simulate_input("today 11am");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        hub(&app, cx).read_with(cx, |hub, _| hub.due_notices()),
        Vec::new()
    );

    hub(&app, cx).update(cx, |hub, _| {
        hub.now = || date(2026, 12, 5).and_hms_opt(11, 0, 0).unwrap();
    });
    let sent = hub(&app, cx).read_with(cx, |hub, _| hub.due_notices());
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].body, "Inbox · due 11 AM");
}

#[gpui::test]
fn due_notices_name_the_list_and_fire_once_per_due_date(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    create_list(&app, cx, "Home");
    add_task(cx, "milk");
    cx.simulate_keystrokes("j d");
    cx.simulate_input("today");
    cx.simulate_keystrokes("enter");
    let notices = hub(&app, cx).read_with(cx, |hub, _| hub.due_notices());
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].title, "milk");
    assert_eq!(notices[0].body, "Home · due today");
    assert_eq!(
        hub(&app, cx).read_with(cx, |hub, _| hub.due_notices()),
        Vec::new()
    );

    cx.simulate_keystrokes("d secondary-a");
    cx.simulate_input("2026-12-04");
    cx.simulate_keystrokes("enter");
    let notices = hub(&app, cx).read_with(cx, |hub, _| hub.due_notices());
    assert_eq!(notices[0].body, "Home · overdue");
}

fn seed_many(app: &Entity<TodoApp>, cx: &mut VisualTestContext, count: usize) {
    let titles: Vec<String> = (0..count).map(|n| format!("task {n:02}")).collect();
    seed(
        app,
        cx,
        &titles.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    cx.run_until_parked();
}

fn assert_in_view(app: &Entity<TodoApp>, cx: &mut VisualTestContext, ix: usize) {
    let (handle, selected) =
        app.read_with(cx, |app, _| (app.task_scroll.clone(), app.selected_index()));
    assert_eq!(selected, Some(ix));
    let view = handle.bounds();
    let row = handle.bounds_for_item(ix).expect("row was laid out");
    let top = row.top() + handle.offset().y;
    let bottom = row.bottom() + handle.offset().y;
    assert!(
        top >= view.top() && bottom <= view.bottom(),
        "row {ix} spans {top:?}..{bottom:?}, view spans {:?}..{:?}",
        view.top(),
        view.bottom()
    );
}

#[gpui::test]
fn keyboard_selection_scrolls_the_task_list_to_the_selected_row(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed_many(&app, cx, 40);
    let handle = app.read_with(cx, |app, _| app.task_scroll.clone());
    assert!(
        handle.max_offset().height > px(0.),
        "the list must overflow the window"
    );
    cx.simulate_keystrokes("j");
    assert_in_view(&app, cx, 0);
    for ix in 1..40 {
        cx.simulate_keystrokes("j");
        assert_in_view(&app, cx, ix);
    }
    assert!(handle.offset().y < px(0.), "the list scrolled down");
    for ix in (0..39).rev() {
        cx.simulate_keystrokes("k");
        assert_in_view(&app, cx, ix);
    }
    assert_eq!(handle.offset().y, px(0.), "back at the top");
}

#[gpui::test]
fn a_task_added_below_the_fold_is_scrolled_into_view(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed_many(&app, cx, 40);
    cx.simulate_keystrokes("secondary-n");
    cx.simulate_input("zzz last");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_in_view(&app, cx, 40);
}

#[gpui::test]
fn completing_the_selected_task_follows_it_to_the_bottom(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed_many(&app, cx, 40);
    cx.simulate_keystrokes("j space");
    cx.run_until_parked();
    let ix = app.read_with(cx, |app, _| app.selected_index());
    assert_eq!(ix, Some(39), "a done task sorts last and stays selected");
    assert_in_view(&app, cx, 39);
}

#[test]
fn scrollbar_thumb_tracks_the_scroll_position() {
    use crate::thumb;
    assert_eq!(
        thumb(px(400.), px(0.), px(0.), px(24.)),
        None,
        "no thumb when it fits"
    );
    assert_eq!(
        thumb(px(400.), px(400.), px(0.), px(24.)),
        Some((px(0.), px(200.)))
    );
    assert_eq!(
        thumb(px(400.), px(400.), px(-200.), px(24.)),
        Some((px(100.), px(200.)))
    );
    assert_eq!(
        thumb(px(400.), px(400.), px(-400.), px(24.)),
        Some((px(200.), px(200.)))
    );
    let (_, tiny) = thumb(px(100.), px(100_000.), px(0.), px(24.)).unwrap();
    assert_eq!(tiny, px(24.), "a long list keeps a grabbable thumb");
}

fn dated(list_id: ListId, title: &str, due: Option<NaiveDate>) -> Task {
    let mut t = Task::new(list_id, title);
    t.due = due;
    t
}

/// The header's count line under the Today title.
fn today_count(app: &Entity<TodoApp>, cx: &mut VisualTestContext) -> String {
    app.read_with(cx, |app, _| {
        let n = app.tasks.iter().filter(|t| !t.done).count();
        format!("✓ {n} {}", if n == 1 { "task" } else { "tasks" })
    })
}

#[gpui::test]
fn the_app_opens_on_today(cx: &mut TestAppContext) {
    let (app, cx) = start(cx);
    assert_eq!(current(&app, cx), View::Today);
    assert_eq!(sidebar(&app, cx)[0], "Today");
    assert_eq!(titles(&app, cx), Vec::<String>::new());
}

#[gpui::test]
fn today_shows_live_undone_tasks_due_today_or_earlier_from_every_list(cx: &mut TestAppContext) {
    let (app, cx) = start(cx);
    let today = date(2026, 12, 5);
    let work = List::new("Work");
    let mut done = dated(INBOX, "done", Some(today));
    done.done = true;
    let mut deleted = dated(INBOX, "deleted", Some(today));
    deleted.deleted = true;
    let tasks = vec![
        dated(INBOX, "inbox today", Some(today)),
        dated(work.id, "work overdue", Some(date(2026, 11, 30))),
        dated(ListId(Uuid::new_v4()), "orphan today", Some(today)),
        dated(INBOX, "tomorrow", Some(date(2026, 12, 6))),
        dated(INBOX, "undated", None),
        done,
        deleted,
    ];
    app.update(cx, |app, cx| app.save_all(tasks, vec![work], cx));

    assert_eq!(
        titles(&app, cx),
        ["work overdue", "inbox today", "orphan today"]
    );
    assert_eq!(today_count(&app, cx), "✓ 3 tasks");
    let tray = crate::notify::due_count(&all(&app, cx), today);
    assert_eq!(tray, 3, "the Today count matches the tray count");
}

#[gpui::test]
fn adding_in_today_puts_the_task_in_inbox_due_today(cx: &mut TestAppContext) {
    let (app, cx) = start(cx);
    add_task(cx, "call mom");
    let added = task(&app, cx, "call mom");
    assert_eq!(added.list_id, INBOX);
    assert_eq!(added.due, Some(date(2026, 12, 5)));
    assert_eq!(titles(&app, cx), ["call mom"]);
    assert_eq!(today_count(&app, cx), "✓ 1 task");
    cx.simulate_keystrokes("secondary-2");
    assert_eq!(titles(&app, cx), ["call mom"]);
}

#[gpui::test]
fn completing_a_task_in_today_removes_it_from_the_view(cx: &mut TestAppContext) {
    let (app, cx) = start(cx);
    add_task(cx, "a");
    add_task(cx, "b");
    assert_eq!(selected_title(&app, cx).as_deref(), Some("b"));
    cx.simulate_keystrokes("space");
    assert!(task(&app, cx, "b").done);
    assert_eq!(titles(&app, cx), ["a"]);
}

#[gpui::test]
fn today_cannot_be_renamed_or_deleted(cx: &mut TestAppContext) {
    let (app, cx) = start(cx);
    add_task(cx, "a");
    cx.simulate_keystrokes("secondary-r");
    cx.simulate_input("x");
    cx.simulate_keystrokes("enter secondary-shift-backspace");
    assert_eq!(current(&app, cx), View::Today);
    assert_eq!(lists(&app, cx), Vec::<List>::new());
    assert_eq!(titles(&app, cx), ["a"]);
    assert!(!task(&app, cx, "a").deleted);
}

#[gpui::test]
fn today_rolls_over_at_midnight_on_the_hub_tick(cx: &mut TestAppContext) {
    let (app, cx) = start(cx);
    let tomorrow = dated(INBOX, "tomorrow", Some(date(2026, 12, 6)));
    app.update(cx, |app, cx| app.save(tomorrow, cx));
    assert_eq!(titles(&app, cx), Vec::<String>::new());

    app.update(cx, |app, _| {
        app.now = || date(2026, 12, 6).and_hms_opt(0, 0, 30).unwrap();
    });
    hub(&app, cx).update(cx, |_, cx| cx.emit(crate::hub::HubEvent::Tick));
    assert_eq!(titles(&app, cx), ["tomorrow"]);
}

#[test]
fn a_task_row_names_its_list_in_today_and_in_another_lists_view() {
    use crate::{home, list_label};
    let list = View::List;
    let lists = [List::new("Work")];
    assert_eq!(
        list_label(INBOX, &list(INBOX)),
        None,
        "same list: redundant"
    );
    assert_eq!(list_label(lists[0].id, &list(lists[0].id)), None);
    assert_eq!(list_label(lists[0].id, &list(INBOX)), Some(lists[0].id));
    assert_eq!(list_label(INBOX, &list(lists[0].id)), Some(INBOX));
    let gone = home(ListId(Uuid::new_v4()), &lists);
    assert_eq!(
        list_label(gone, &list(lists[0].id)),
        Some(INBOX),
        "missing list reads as Inbox"
    );
    assert_eq!(
        list_label(INBOX, &View::Today),
        Some(INBOX),
        "Today names every list"
    );
    assert_eq!(list_label(lists[0].id, &View::Today), Some(lists[0].id));
}

fn bounds(cx: &mut VisualTestContext, name: &'static str) -> gpui::Bounds<gpui::Pixels> {
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("{name} was not drawn"))
}

/// Resizes the window, then returns the bounds of the task pane's scroll area and of the
/// header, add input and row bands of the task column.
fn layout_at(cx: &mut VisualTestContext, width: f32) -> [gpui::Bounds<gpui::Pixels>; 4] {
    cx.simulate_resize(gpui::size(px(width), px(600.)));
    cx.run_until_parked();
    ["tasks", "header", "add", "row"].map(|name| bounds(cx, name))
}

#[gpui::test]
fn on_a_wide_window_the_task_column_is_centered_at_its_maximum_width(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["a task"]);
    let [pane, header, add, row] = layout_at(cx, 1600.);
    assert_eq!(
        pane.right(),
        px(1600.),
        "the scroll area reaches the window's edge"
    );
    for band in [header, add, row] {
        assert_eq!(band.size.width, px(crate::COLUMN_MAX_WIDTH));
        assert_eq!(band.left(), header.left(), "the bands share one left edge");
        assert_eq!(
            band.left() - pane.left(),
            pane.right() - band.right(),
            "the band is centered in the pane"
        );
    }
}

#[gpui::test]
fn on_a_narrow_window_the_task_column_fills_the_pane(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["a task"]);
    let [pane, header, add, row] = layout_at(cx, 680.);
    assert!(pane.size.width < px(crate::COLUMN_MAX_WIDTH));
    for band in [header, add, row] {
        assert_eq!((band.left(), band.right()), (pane.left(), pane.right()));
    }
}

#[gpui::test]
fn keyboard_selection_scrolls_a_centered_column(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed_many(&app, cx, 40);
    layout_at(cx, 1600.);
    for ix in 0..40 {
        cx.simulate_keystrokes("j");
        assert_in_view(&app, cx, ix);
    }
}

fn adding(app: &Entity<TodoApp>, cx: &mut VisualTestContext) -> bool {
    app.read_with(cx, |app, _| matches!(app.mode, crate::Mode::Adding))
}

fn click_add_row(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let row = bounds(cx, "add-task");
    cx.simulate_click(row.center(), gpui::Modifiers::none());
}

#[gpui::test]
fn the_add_task_row_follows_the_last_task(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["a", "b"]);
    cx.run_until_parked();
    let (handle, n) = app.read_with(cx, |app, _| (app.task_scroll.clone(), app.tasks.len()));
    let last = handle.bounds_for_item(n - 1).expect("last task laid out");
    let add = handle
        .bounds_for_item(n)
        .expect("the Add task row is the next child");
    assert!(add.top() >= last.bottom());
    assert!(bounds(cx, "add-task").top() >= last.bottom());
    assert!(!adding(&app, cx), "the row starts closed");
}

#[gpui::test]
fn clicking_the_add_task_row_opens_the_input_in_place(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    click_add_row(cx);
    assert!(adding(&app, cx));
    cx.simulate_input("one");
    cx.simulate_keystrokes("enter");
    assert!(
        adding(&app, cx),
        "Enter keeps the input open for the next task"
    );
    cx.simulate_input("two");
    cx.simulate_keystrokes("enter");
    assert_eq!(titles(&app, cx), ["one", "two"]);
    cx.simulate_keystrokes("escape");
    assert!(!adding(&app, cx), "Escape closes it");
    cx.simulate_keystrokes("k");
    assert_eq!(
        selected_title(&app, cx).as_deref(),
        Some("one"),
        "back to browsing"
    );
}

#[gpui::test]
fn clicking_the_add_task_row_in_today_adds_a_task_due_today(cx: &mut TestAppContext) {
    let (app, cx) = start(cx);
    click_add_row(cx);
    cx.simulate_input("call mom");
    cx.simulate_keystrokes("enter");
    let added = task(&app, cx, "call mom");
    assert_eq!(added.list_id, INBOX);
    assert_eq!(added.due, Some(date(2026, 12, 5)));
}

#[gpui::test]
fn the_add_shortcut_scrolls_to_the_add_task_row(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed_many(&app, cx, 40);
    cx.run_until_parked();
    cx.simulate_keystrokes("secondary-n");
    cx.run_until_parked();
    assert!(adding(&app, cx));
    let handle = app.read_with(cx, |app, _| app.task_scroll.clone());
    let view = handle.bounds();
    let row = handle
        .bounds_for_item(40)
        .expect("the Add task row was laid out");
    let bottom = row.bottom() + handle.offset().y;
    assert!(bottom <= view.bottom() && row.top() + handle.offset().y >= view.top());
}

/// Draws a fresh frame and reports whether the sidebar is in it: the task pane starts at the
/// window's left edge without one. GPUI never forgets a debug selector's bounds, so the
/// sidebar's own bounds cannot show that it is gone.
fn sidebar_shown(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.draw(cx).clear());
    bounds(cx, "tasks").left() > px(0.)
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    let center = bounds(cx, name).center();
    cx.simulate_click(center, gpui::Modifiers::none());
}

fn can_go(app: &Entity<TodoApp>, cx: &mut VisualTestContext) -> (bool, bool) {
    app.read_with(cx, |app, _| {
        (app.history.can_go_back(), app.history.can_go_forward())
    })
}

#[gpui::test]
fn back_and_forward_keys_move_through_the_views_shown(cx: &mut TestAppContext) {
    let (app, cx) = start(cx);
    assert_eq!(
        can_go(&app, cx),
        (false, false),
        "nothing to go to at launch"
    );
    create_list(&app, cx, "Home");
    let home = View::List(list(&app, cx, "Home").id);
    cx.simulate_keystrokes("secondary-2");
    cx.simulate_keystrokes("secondary-[");
    assert_eq!(current(&app, cx), home);
    cx.simulate_keystrokes("secondary-[");
    assert_eq!(current(&app, cx), View::Today);
    assert_eq!(can_go(&app, cx), (false, true));
    cx.simulate_keystrokes("secondary-[");
    assert_eq!(
        current(&app, cx),
        View::Today,
        "back stops at the first view"
    );
    cx.simulate_keystrokes("secondary-] secondary-]");
    assert_eq!(current(&app, cx), INBOX_VIEW);
    assert_eq!(can_go(&app, cx), (true, false));
    cx.simulate_keystrokes("secondary-]");
    assert_eq!(
        current(&app, cx),
        INBOX_VIEW,
        "forward stops at the last view"
    );
}

#[gpui::test]
fn picking_a_view_after_going_back_drops_the_forward_views(cx: &mut TestAppContext) {
    let (app, cx) = start(cx);
    cx.simulate_keystrokes("secondary-2 secondary-[");
    assert_eq!(can_go(&app, cx), (false, true));
    cx.simulate_keystrokes("secondary-2 secondary-1");
    assert_eq!(current(&app, cx), View::Today);
    assert_eq!(can_go(&app, cx), (true, false));
}

#[gpui::test]
fn the_toolbar_buttons_go_back_and_forward_and_do_nothing_when_dim(cx: &mut TestAppContext) {
    let (app, cx) = start(cx);
    click(cx, "back");
    assert_eq!(current(&app, cx), View::Today, "a dim back does nothing");
    cx.simulate_keystrokes("secondary-2");
    click(cx, "back");
    assert_eq!(current(&app, cx), View::Today);
    click(cx, "forward");
    assert_eq!(current(&app, cx), INBOX_VIEW);
    click(cx, "forward");
    assert_eq!(current(&app, cx), INBOX_VIEW, "a dim forward does nothing");
}

#[gpui::test]
fn a_deleted_list_leaves_the_history(cx: &mut TestAppContext) {
    let (app, cx) = start(cx);
    create_list(&app, cx, "Home");
    create_list(&app, cx, "Work");
    let work = View::List(list(&app, cx, "Work").id);
    cx.simulate_keystrokes("secondary-3 secondary-shift-backspace enter");
    assert_eq!(current(&app, cx), INBOX_VIEW);
    cx.simulate_keystrokes("secondary-[");
    assert_eq!(current(&app, cx), work);
    cx.simulate_keystrokes("secondary-[");
    assert_eq!(current(&app, cx), View::Today, "Home is skipped");
    cx.simulate_keystrokes("secondary-] secondary-]");
    assert_eq!(current(&app, cx), INBOX_VIEW);
}

#[gpui::test]
fn the_sidebar_toggle_hides_and_shows_the_sidebar(cx: &mut TestAppContext) {
    let (_, cx) = start(cx);
    assert!(sidebar_shown(cx));
    cx.simulate_keystrokes("secondary-\\");
    assert!(!sidebar_shown(cx));
    click(cx, "toggle-sidebar");
    assert!(sidebar_shown(cx));
}

#[gpui::test]
fn a_hidden_sidebar_stays_hidden_after_a_relaunch(cx: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(format!("todo-sidebar-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("db.sqlite");
    {
        let (_, cx) = start_with(cx, Store::open(&path).unwrap());
        cx.simulate_keystrokes("secondary-\\");
        assert!(!sidebar_shown(cx));
    }
    let (_, cx) = start_with(cx, Store::open(&path).unwrap());
    assert!(!sidebar_shown(cx));
    std::fs::remove_dir_all(dir).unwrap();
}

fn rename_input(app: &Entity<TodoApp>, cx: &mut VisualTestContext) -> Option<String> {
    app.read_with(cx, |app, cx| match &app.mode {
        crate::Mode::RenamingList { input, .. } => Some(input.read(cx).text().to_owned()),
        _ => None,
    })
}

/// Opens the rename input, selects all and types `text` over it.
fn rename_to(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_keystrokes("secondary-r secondary-a");
    cx.simulate_input(text);
}

#[gpui::test]
fn renaming_to_emoji_name_and_colour_stores_all_three(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    create_list(&app, cx, "Home");
    let before = list(&app, cx, "Home");
    rename_to(cx, "🧺 Chores #blue");
    cx.simulate_keystrokes("enter");
    let after = list(&app, cx, "Chores");
    assert_eq!(after.id, before.id);
    assert_eq!(after.emoji.as_deref(), Some("🧺"));
    assert_eq!(after.color, Some(todo_core::ListColor::Blue));
    assert!(after.updated_at > before.updated_at);
    assert_eq!(rename_input(&app, cx), None, "Enter closes the input");
}

#[gpui::test]
fn the_rename_input_opens_written_out_so_enter_keeps_emoji_and_colour(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    create_list(&app, cx, "Home");
    rename_to(cx, "🧺 Chores #blue");
    cx.simulate_keystrokes("enter");
    let saved = list(&app, cx, "Chores");
    cx.simulate_keystrokes("secondary-r");
    assert_eq!(rename_input(&app, cx).as_deref(), Some("🧺 Chores #blue"));
    cx.simulate_keystrokes("enter");
    assert_eq!(lists(&app, cx), [saved], "nothing changed, nothing saved");
}

#[gpui::test]
fn an_unknown_colour_keeps_the_input_open_and_stores_nothing(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    create_list(&app, cx, "Home");
    let before = list(&app, cx, "Home");
    rename_to(cx, "🧺 Chores #nope");
    cx.simulate_keystrokes("enter");
    assert_eq!(rename_input(&app, cx).as_deref(), Some("🧺 Chores #nope"));
    assert_eq!(lists(&app, cx), [before]);
    let error = app.read_with(cx, |app, _| {
        app.list_error.as_ref().map(ToString::to_string)
    });
    assert!(error.is_some_and(|e| e.contains("#nope") && e.contains("blue")));
}

#[gpui::test]
fn clicking_a_swatch_sets_the_colour_in_the_rename_input(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    create_list(&app, cx, "Home");
    cx.simulate_keystrokes("secondary-r");
    cx.run_until_parked();
    click(cx, "swatch-teal");
    assert_eq!(rename_input(&app, cx).as_deref(), Some("Home #teal"));
    click(cx, "swatch-red");
    assert_eq!(rename_input(&app, cx).as_deref(), Some("Home #red"));
    cx.simulate_keystrokes("enter");
    assert_eq!(
        list(&app, cx, "Home").color,
        Some(todo_core::ListColor::Red)
    );
    cx.simulate_keystrokes("secondary-r");
    cx.run_until_parked();
    click(cx, "swatch-none");
    cx.simulate_keystrokes("enter");
    assert_eq!(list(&app, cx, "Home").color, None);
}

#[gpui::test]
fn the_new_list_input_takes_emoji_and_colour_and_a_swatch(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    cx.simulate_keystrokes("secondary-shift-n");
    cx.simulate_input("🥕 Food");
    cx.run_until_parked();
    click(cx, "swatch-green");
    cx.simulate_keystrokes("enter");
    let made = list(&app, cx, "Food");
    assert_eq!(made.emoji.as_deref(), Some("🥕"));
    assert_eq!(made.color, Some(todo_core::ListColor::Green));
}

#[gpui::test]
fn n_edits_the_notes_and_enter_stores_them(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["milk"]);
    let before = task(&app, cx, "milk").updated_at;
    cx.simulate_keystrokes("j n");
    cx.simulate_input("see [docs](https://a.dev) or https://b.dev.");
    cx.simulate_keystrokes("enter");
    let milk = task(&app, cx, "milk");
    assert_eq!(milk.notes, "see [docs](https://a.dev) or https://b.dev.");
    assert!(milk.updated_at > before);
    cx.simulate_keystrokes("space");
    assert!(task(&app, cx, "milk").done);
}

#[gpui::test]
fn editing_the_notes_keeps_the_later_lines(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["milk"]);
    let mut milk = task(&app, cx, "milk");
    milk.notes = "first\nsecond\nthird".into();
    app.update(cx, |app, cx| app.save(milk, cx));
    cx.simulate_keystrokes("j n");
    cx.simulate_input(" edited");
    cx.simulate_keystrokes("enter");
    assert_eq!(task(&app, cx, "milk").notes, "first edited\nsecond\nthird");
}

#[gpui::test]
fn clearing_the_notes_line_drops_only_that_line(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["milk"]);
    let mut milk = task(&app, cx, "milk");
    milk.notes = "first\nsecond".into();
    app.update(cx, |app, cx| app.save(milk, cx));
    cx.simulate_keystrokes("j n");
    cx.simulate_keystrokes("secondary-a backspace enter");
    assert_eq!(task(&app, cx, "milk").notes, "second");
}

#[gpui::test]
fn escape_cancels_a_notes_edit(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["milk"]);
    cx.simulate_keystrokes("j n");
    cx.simulate_input("draft");
    cx.simulate_keystrokes("escape");
    assert_eq!(task(&app, cx, "milk").notes, "");
}

fn display_open(app: &Entity<TodoApp>, cx: &mut VisualTestContext) -> bool {
    app.read_with(cx, |app, _| app.display_open)
}

/// Clicks a control, waiting first for the frame that draws it.
fn click_drawn(cx: &mut VisualTestContext, name: &'static str) {
    cx.run_until_parked();
    click(cx, name);
}

#[gpui::test]
fn the_display_menu_sorts_the_view_and_stays_open_until_escape(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["b", "C", "a"]);
    assert_eq!(
        titles(&app, cx),
        ["C", "a", "b"],
        "smart sorts titles bytewise"
    );
    click_drawn(cx, "display");
    assert!(display_open(&app, cx));
    click_drawn(cx, "display-sort-title");
    assert_eq!(titles(&app, cx), ["a", "b", "C"]);
    click_drawn(cx, "display-sort-added");
    assert_eq!(titles(&app, cx), ["b", "C", "a"]);
    assert!(display_open(&app, cx), "a pick leaves the menu open");
    cx.simulate_keystrokes("escape");
    assert!(!display_open(&app, cx));
}

#[gpui::test]
fn a_click_outside_the_display_menu_closes_it_and_does_nothing_else(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    click_drawn(cx, "display");
    click_drawn(cx, "add-task");
    assert!(!display_open(&app, cx));
    assert!(
        !adding(&app, cx),
        "the click went to the backdrop, not the row"
    );
    click_drawn(cx, "display");
    click_drawn(cx, "display");
    assert!(!display_open(&app, cx), "the button closes its own menu");
}

#[gpui::test]
fn hiding_completed_tasks_drops_them_from_the_list(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["a", "b"]);
    cx.simulate_keystrokes("j space");
    assert_eq!(titles(&app, cx), ["b", "a"]);
    click_drawn(cx, "display");
    click_drawn(cx, "display-completed");
    assert_eq!(titles(&app, cx), ["b"]);
    click_drawn(cx, "display-completed");
    assert_eq!(titles(&app, cx), ["b", "a"]);
}

#[gpui::test]
fn grouping_by_due_draws_headings_and_the_keys_walk_the_groups_in_order(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    for (title, due) in [
        ("undated", None),
        ("tomorrow", Some(date(2026, 12, 6))),
        ("overdue", Some(date(2026, 12, 1))),
    ] {
        app.update(cx, |app, cx| app.save(dated(INBOX, title, due), cx));
    }
    cx.run_until_parked();
    assert!(cx.debug_bounds("heading").is_none());
    click_drawn(cx, "display");
    click_drawn(cx, "display-group-due");
    cx.run_until_parked();
    assert!(cx.debug_bounds("heading").is_some());
    let headings = app.read_with(cx, |app, _| app.headings.clone());
    assert_eq!(
        headings,
        [
            (0, Heading::Due(DueGroup::Overdue)),
            (1, Heading::Due(DueGroup::Tomorrow)),
            (2, Heading::Due(DueGroup::NoDate)),
        ]
    );
    cx.simulate_keystrokes("escape j j");
    assert_eq!(selected_title(&app, cx).as_deref(), Some("tomorrow"));
}

#[gpui::test]
fn display_options_are_per_view_and_survive_a_relaunch(cx: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(format!("todo-display-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("db.sqlite");
    {
        let (app, cx) = start_with(cx, Store::open(&path).unwrap());
        cx.simulate_keystrokes("secondary-2");
        click_drawn(cx, "display");
        click_drawn(cx, "display-sort-title");
        cx.simulate_keystrokes("escape secondary-1");
        let today = app.read_with(cx, |app, _| app.display);
        assert_eq!(today, Display::default_for(&View::Today));
        let snapshot = app.read_with(cx, |app, _| app.store.lock().unwrap().snapshot().unwrap());
        assert!(
            snapshot.tasks.is_empty() && snapshot.lists.is_empty(),
            "nothing syncs"
        );
    }
    let (app, cx) = start_with(cx, Store::open(&path).unwrap());
    cx.simulate_keystrokes("secondary-2");
    assert_eq!(app.read_with(cx, |app, _| app.display.sort), Sort::Title);
    std::fs::remove_dir_all(dir).unwrap();
}

#[gpui::test]
fn today_offers_grouping_by_list(cx: &mut TestAppContext) {
    let (app, cx) = start(cx);
    create_list(&app, cx, "Chores");
    let chores = list(&app, cx, "Chores").id;
    for (list_id, title) in [(chores, "sweep"), (INBOX, "call")] {
        app.update(cx, |app, cx| {
            app.save(dated(list_id, title, Some(date(2026, 12, 5))), cx);
        });
    }
    cx.simulate_keystrokes("secondary-1");
    click_drawn(cx, "display");
    assert!(cx.debug_bounds("display-group-due").is_none());
    click_drawn(cx, "display-group-list");
    let headings = app.read_with(cx, |app, _| app.headings.clone());
    assert_eq!(
        headings,
        [(0, Heading::List(INBOX)), (1, Heading::List(chores))]
    );
    assert_eq!(titles(&app, cx), ["call", "sweep"]);
}

fn zoom(app: &Entity<TodoApp>, cx: &mut VisualTestContext) -> u16 {
    let hub = hub(app, cx);
    hub.read_with(cx, |hub, _| hub.zoom().percent())
}

fn stored_zoom(app: &Entity<TodoApp>, cx: &mut VisualTestContext) -> Option<String> {
    app.read_with(cx, |app, _| {
        app.store.lock().unwrap().setting("zoom").unwrap()
    })
}

#[gpui::test]
fn secondary_comma_and_the_sidebar_entry_open_settings(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    cx.simulate_keystrokes("secondary-,");
    assert_eq!(current(&app, cx), View::Settings);
    cx.simulate_keystrokes("secondary-[");
    assert_eq!(current(&app, cx), INBOX_VIEW, "back leaves Settings");
    click(cx, "settings");
    assert_eq!(current(&app, cx), View::Settings);
    bounds(cx, "zoom-value");
}

#[gpui::test]
fn settings_has_no_add_task_row(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    cx.simulate_keystrokes("secondary-, secondary-n");
    cx.simulate_input("milk");
    assert!(!adding(&app, cx), "the add input stays closed");
    assert_eq!(all(&app, cx), Vec::<Task>::new());
}

#[gpui::test]
fn zoom_keys_step_the_zoom_and_save_it(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    assert_eq!(zoom(&app, cx), 100);
    assert_eq!(stored_zoom(&app, cx), None);
    cx.simulate_keystrokes("secondary-= secondary-=");
    assert_eq!(zoom(&app, cx), 125);
    assert_eq!(stored_zoom(&app, cx).as_deref(), Some("125"));
    cx.simulate_keystrokes("secondary-- secondary-- secondary--");
    assert_eq!(zoom(&app, cx), 90);
    cx.simulate_keystrokes("secondary-0");
    assert_eq!(zoom(&app, cx), 100);
    assert_eq!(stored_zoom(&app, cx).as_deref(), Some("100"));
}

#[gpui::test]
fn the_saved_zoom_applies_at_launch(cx: &mut TestAppContext) {
    let store = Store::open_in_memory().unwrap();
    store.set_setting("zoom", "150").unwrap();
    let (app, cx) = start_with(cx, store);
    assert_eq!(zoom(&app, cx), 150);
    cx.run_until_parked();
    let rem_size = cx.update(|window, _| window.rem_size());
    assert_eq!(rem_size, px(24.));
}

#[gpui::test]
fn zooming_scales_the_layout(cx: &mut TestAppContext) {
    let (_, cx) = launch(cx);
    cx.run_until_parked();
    let button = bounds(cx, "toggle-sidebar").size;
    let row = bounds(cx, "add-task").size.height;
    cx.simulate_keystrokes("secondary-= secondary-= secondary-=");
    cx.run_until_parked();
    assert_eq!(
        bounds(cx, "toggle-sidebar").size,
        gpui::size(button.width * 1.5, button.height * 1.5)
    );
    let zoomed_row = bounds(cx, "add-task").size.height;
    assert!(
        (zoomed_row - row * 1.5).abs() < px(1.),
        "the Add task row went from {row:?} to {zoomed_row:?}"
    );
}

#[gpui::test]
fn the_settings_buttons_change_the_zoom(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    cx.simulate_keystrokes("secondary-,");
    cx.run_until_parked();
    click(cx, "zoom-in");
    assert_eq!(zoom(&app, cx), 110);
    cx.run_until_parked();
    click(cx, "zoom-out");
    cx.run_until_parked();
    click(cx, "zoom-out");
    assert_eq!(zoom(&app, cx), 90);
    cx.run_until_parked();
    click(cx, "zoom-reset");
    assert_eq!(zoom(&app, cx), 100);
}

#[gpui::test]
fn settings_has_no_display_menu(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    click_drawn(cx, "display");
    cx.simulate_keystrokes("secondary-,");
    assert_eq!(current(&app, cx), View::Settings);
    assert!(!display_open(&app, cx), "opening Settings closes the menu");
    cx.dispatch_action(crate::ToggleDisplay);
    assert!(!display_open(&app, cx), "Settings has no menu to open");
}

fn drawn(cx: &mut VisualTestContext, name: &'static str) -> bool {
    cx.update(|window, cx| window.draw(cx).clear());
    cx.debug_bounds(name).is_some()
}

fn menu(app: &Entity<TodoApp>, cx: &mut VisualTestContext) -> Option<crate::Menu> {
    app.read_with(cx, |app, _| match app.mode {
        crate::Mode::Menu(menu) => Some(menu),
        _ => None,
    })
}

/// Clicks the toolbar's "…" button, then an item of the menu it opens.
fn menu_click(cx: &mut VisualTestContext, item: &'static str) {
    click(cx, "menu");
    assert!(drawn(cx, item), "{item} is not in the menu");
    click(cx, item);
}

#[gpui::test]
fn the_menu_deletes_a_list_only_after_confirming(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    create_list(&app, cx, "Home");
    add_task(cx, "milk");
    let home = list(&app, cx, "Home").id;

    menu_click(cx, "menu-delete-list");
    assert_eq!(menu(&app, cx), Some(crate::Menu::ConfirmDelete(home)));
    assert!(drawn(cx, "menu-confirm-delete"));
    click(cx, "menu-cancel");
    assert_eq!(menu(&app, cx), None);
    assert!(!list(&app, cx, "Home").deleted);

    menu_click(cx, "menu-delete-list");
    click(cx, "menu-confirm-delete");
    assert_eq!(menu(&app, cx), None);
    assert!(list(&app, cx, "Home").deleted);
    assert!(task(&app, cx, "milk").deleted);
    assert_eq!(current(&app, cx), INBOX_VIEW);
}

#[gpui::test]
fn the_delete_list_key_asks_first_and_escape_keeps_the_list(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    create_list(&app, cx, "Home");
    let home = list(&app, cx, "Home").id;
    cx.simulate_keystrokes("secondary-shift-backspace");
    assert_eq!(menu(&app, cx), Some(crate::Menu::ConfirmDelete(home)));
    cx.simulate_keystrokes("j escape");
    assert_eq!(menu(&app, cx), None);
    assert!(!list(&app, cx, "Home").deleted);
    assert_eq!(current(&app, cx), View::List(home));
}

#[gpui::test]
fn the_menu_opens_the_rename_input_written_out(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    create_list(&app, cx, "Home");
    menu_click(cx, "menu-rename");
    assert_eq!(rename_input(&app, cx).as_deref(), Some("Home"));
}

#[gpui::test]
fn today_and_inbox_menus_have_no_list_actions(cx: &mut TestAppContext) {
    let (app, cx) = start(cx);
    for view in ["secondary-1", "secondary-2"] {
        cx.simulate_keystrokes(view);
        click(cx, "menu");
        assert!(menu(&app, cx).is_some());
        assert!(drawn(cx, "menu-sync") && drawn(cx, "menu-delete-completed"));
        assert!(!drawn(cx, "menu-rename") && !drawn(cx, "menu-delete-list"));
        cx.simulate_keystrokes("escape");
        assert_eq!(menu(&app, cx), None);
    }
}

#[gpui::test]
fn a_click_outside_the_menu_closes_it(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    click(cx, "menu");
    assert_eq!(menu(&app, cx), Some(crate::Menu::Items));
    click(cx, "tasks");
    assert_eq!(menu(&app, cx), None);
}

#[gpui::test]
fn sync_now_is_dim_and_inert_when_local_only(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    menu_click(cx, "menu-sync");
    assert_eq!(
        menu(&app, cx),
        Some(crate::Menu::Items),
        "a dim item does nothing"
    );
}

#[gpui::test]
fn delete_completed_tombstones_only_the_done_tasks_in_view(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    create_list(&app, cx, "Home");
    add_task(cx, "elsewhere");
    cx.simulate_keystrokes("j space secondary-2");
    seed(&app, cx, &["a", "b", "c"]);
    cx.simulate_keystrokes("j space k space");
    assert!(task(&app, cx, "a").done && task(&app, cx, "c").done);

    menu_click(cx, "menu-delete-completed");
    assert_eq!(menu(&app, cx), None);
    assert!(task(&app, cx, "a").deleted && task(&app, cx, "c").deleted);
    assert!(!task(&app, cx, "b").deleted);
    assert!(
        !task(&app, cx, "elsewhere").deleted,
        "another list keeps its done tasks"
    );
    assert_eq!(titles(&app, cx), ["b"]);

    click(cx, "menu");
    click(cx, "menu-delete-completed");
    assert_eq!(
        menu(&app, cx),
        Some(crate::Menu::Items),
        "dim with nothing done"
    );
}

#[gpui::test]
fn a_list_deleted_by_a_sync_drops_the_delete_question(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    create_list(&app, cx, "Home");
    cx.simulate_keystrokes("secondary-shift-backspace");
    let mut gone = list(&app, cx, "Home");
    gone.deleted = true;
    app.update(cx, |app, cx| app.save_all(Vec::new(), vec![gone], cx));
    assert_eq!(menu(&app, cx), Some(crate::Menu::Items));
}

#[gpui::test]
fn delete_completed_also_deletes_done_tasks_the_display_hides(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["a", "b"]);
    cx.simulate_keystrokes("j space");
    click_drawn(cx, "display");
    click_drawn(cx, "display-completed");
    cx.simulate_keystrokes("escape");
    assert_eq!(titles(&app, cx), ["b"]);

    menu_click(cx, "menu-delete-completed");
    assert!(task(&app, cx, "a").deleted);
    assert!(!task(&app, cx, "b").deleted);
}

#[gpui::test]
fn opening_the_view_menu_closes_the_display_menu(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    click_drawn(cx, "display");
    assert!(display_open(&app, cx));
    cx.dispatch_action(crate::OpenMenu);
    assert!(!display_open(&app, cx));
    assert_eq!(menu(&app, cx), Some(crate::Menu::Items));
}

#[gpui::test]
fn number_keys_set_task_priority_and_priority_sort_orders_highest_first(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["low", "high", "none"]);
    cx.simulate_keystrokes("j 1");
    assert_eq!(task(&app, cx, "high").priority, Priority::High);
    cx.simulate_keystrokes("j 3");
    assert_eq!(task(&app, cx, "low").priority, Priority::Low);
    cx.simulate_keystrokes("j 2");
    assert_eq!(task(&app, cx, "none").priority, Priority::Medium);
    cx.simulate_keystrokes("4");
    assert_eq!(task(&app, cx, "none").priority, Priority::None);

    click_drawn(cx, "display");
    click_drawn(cx, "display-sort-priority");
    cx.simulate_keystrokes("escape");
    assert_eq!(titles(&app, cx), ["high", "low", "none"]);
}

#[gpui::test]
fn l_edits_task_labels_and_escape_cancels(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["errand"]);
    cx.simulate_keystrokes("j l");
    cx.simulate_input("@home, quick");
    cx.simulate_keystrokes("enter");
    assert_eq!(task(&app, cx, "errand").labels, ["home", "quick"]);

    cx.simulate_keystrokes("l");
    cx.simulate_input(" ignored");
    cx.simulate_keystrokes("escape");
    assert_eq!(task(&app, cx, "errand").labels, ["home", "quick"]);
}

#[gpui::test]
fn m_moves_the_selected_task_to_another_list(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    create_list(&app, cx, "Chores");
    let chores = list(&app, cx, "Chores").id;
    cx.simulate_keystrokes("secondary-2");
    seed(&app, cx, &["vacuum"]);
    cx.simulate_keystrokes("j m j enter");
    assert_eq!(task(&app, cx, "vacuum").list_id, chores);
    assert!(titles(&app, cx).is_empty());
}

#[gpui::test]
fn quick_add_extracts_due_priority_labels_and_list(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    create_list(&app, cx, "Chores");
    let chores = list(&app, cx, "Chores").id;
    cx.simulate_keystrokes("secondary-2");
    add_task(cx, "Wash sheets every fri at 5pm #Chores @home p2");
    let added = task(&app, cx, "Wash sheets");
    assert_eq!(added.list_id, chores);
    assert_eq!(added.priority, Priority::Medium);
    assert_eq!(added.labels, ["home"]);
    assert_eq!(added.due, Some(date(2026, 12, 11)));
    assert_eq!(added.due_time, NaiveTime::from_hms_opt(17, 0, 0));
    assert!(added.repeat.is_some());
}

#[gpui::test]
fn upcoming_shows_all_scheduled_tasks_grouped_by_date(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    let mut late = Task::new(INBOX, "late");
    late.due = Some(date(2026, 12, 3));
    let mut today_task = Task::new(INBOX, "today");
    today_task.due = Some(date(2026, 12, 5));
    let mut next_week = Task::new(INBOX, "next week");
    next_week.due = Some(date(2026, 12, 12));
    let undated = Task::new(INBOX, "undated");
    app.update(cx, |app, cx| {
        app.save_all(vec![late, today_task, next_week, undated], Vec::new(), cx);
    });

    cx.simulate_keystrokes("secondary-u");
    assert_eq!(current(&app, cx), View::Upcoming);
    assert_eq!(titles(&app, cx), ["late", "today", "next week"]);
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.headings,
            [
                (0, Heading::Due(DueGroup::Overdue)),
                (1, Heading::Date(date(2026, 12, 5))),
                (2, Heading::Date(date(2026, 12, 12))),
            ]
        );
    });
}

#[gpui::test]
fn labels_view_filters_tasks_and_attaches_the_label_on_add(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    add_task(cx, "call dentist @phone");
    add_task(cx, "buy milk");

    cx.simulate_keystrokes("secondary-l");
    assert_eq!(current(&app, cx), View::Labels);
    app.read_with(cx, |app, _| {
        assert_eq!(app.label_counts(), [("phone".to_owned(), 1)]);
    });

    app.update(cx, |app, cx| app.switch_to(View::Label("phone".into()), cx));
    assert_eq!(titles(&app, cx), ["call dentist"]);
    add_task(cx, "call mom");
    assert_eq!(task(&app, cx, "call mom").labels, ["phone"]);
    assert_eq!(titles(&app, cx), ["call dentist", "call mom"]);
}

#[gpui::test]
fn favorite_and_nested_lists_order_under_their_parent_and_promote_on_delete(
    cx: &mut TestAppContext,
) {
    let (app, cx) = launch(cx);
    create_list(&app, cx, "Personal");
    let personal = list(&app, cx, "Personal").id;
    create_list(&app, cx, "Bills");
    let bills = list(&app, cx, "Bills").id;

    menu_click(cx, "menu-favorite");
    assert!(list(&app, cx, "Bills").favorite);

    menu_click(cx, "menu-nest");
    cx.simulate_keystrokes("j enter");
    assert_eq!(list(&app, cx, "Bills").parent_id, Some(personal));
    assert_eq!(sidebar(&app, cx), ["Today", "Inbox", "Personal", "Bills"]);

    cx.simulate_keystrokes("secondary-3 secondary-shift-backspace enter");
    assert_eq!(list(&app, cx, "Bills").parent_id, None);
    assert_eq!(list(&app, cx, "Bills").id, bills);
}

#[gpui::test]
fn search_jumps_to_views_and_tasks(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    create_list(&app, cx, "Chores");
    let chores = list(&app, cx, "Chores").id;
    add_task(cx, "Wash sheets");
    cx.simulate_keystrokes("escape secondary-1");
    assert_eq!(current(&app, cx), View::Today);

    cx.simulate_keystrokes("secondary-k");
    cx.simulate_input("wash");
    cx.simulate_keystrokes("enter");
    assert_eq!(current(&app, cx), View::List(chores));
    assert_eq!(selected_title(&app, cx).as_deref(), Some("Wash sheets"));

    cx.simulate_keystrokes("/");
    cx.simulate_input("upcoming");
    cx.simulate_keystrokes("enter");
    assert_eq!(current(&app, cx), View::Upcoming);
}

#[gpui::test]
fn undo_restores_completed_and_deleted_tasks(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["milk"]);

    cx.simulate_keystrokes("j space");
    assert!(task(&app, cx, "milk").done);
    cx.simulate_keystrokes("secondary-z");
    assert!(!task(&app, cx, "milk").done);

    cx.simulate_keystrokes("j backspace");
    assert!(task(&app, cx, "milk").deleted);
    cx.simulate_keystrokes("secondary-z");
    assert!(!task(&app, cx, "milk").deleted);
    assert_eq!(titles(&app, cx), ["milk"]);
}

#[gpui::test]
fn custom_list_order_moves_siblings_and_persists_new_lists_at_end(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    create_list(&app, cx, "Alpha");
    create_list(&app, cx, "Beta");
    create_list(&app, cx, "Gamma");
    assert_eq!(
        sidebar(&app, cx),
        ["Today", "Inbox", "Alpha", "Beta", "Gamma"]
    );

    cx.simulate_keystrokes("secondary-shift-up");
    assert_eq!(
        sidebar(&app, cx),
        ["Today", "Inbox", "Alpha", "Gamma", "Beta"]
    );
    cx.simulate_keystrokes("secondary-shift-up");
    assert_eq!(
        sidebar(&app, cx),
        ["Today", "Inbox", "Gamma", "Alpha", "Beta"]
    );
    cx.simulate_keystrokes("secondary-shift-down");
    assert_eq!(
        sidebar(&app, cx),
        ["Today", "Inbox", "Alpha", "Gamma", "Beta"]
    );

    let beta = list(&app, cx, "Beta").id;
    let alpha = list(&app, cx, "Alpha").id;
    app.update(cx, |app, cx| app.reorder_list_onto(beta, alpha, cx));
    assert_eq!(
        sidebar(&app, cx),
        ["Today", "Inbox", "Beta", "Alpha", "Gamma"]
    );

    create_list(&app, cx, "Aardvark");
    assert_eq!(
        sidebar(&app, cx),
        ["Today", "Inbox", "Beta", "Alpha", "Gamma", "Aardvark"]
    );
}

#[gpui::test]
fn quick_date_presets_and_reschedule_overdue_update_dates_and_support_undo(
    cx: &mut TestAppContext,
) {
    let (app, cx) = launch(cx);
    cx.simulate_keystrokes("secondary-2");
    seed(&app, cx, &["report"]);

    cx.simulate_keystrokes("j d");
    click_drawn(cx, "due-preset-tomorrow");
    assert_eq!(task(&app, cx, "report").due, Some(date(2026, 12, 6)));

    cx.simulate_keystrokes("d");
    click_drawn(cx, "due-preset-next-week");
    assert_eq!(task(&app, cx, "report").due, Some(date(2026, 12, 7)));

    cx.simulate_keystrokes("d");
    click_drawn(cx, "due-preset-clear");
    assert_eq!(task(&app, cx, "report").due, None);

    let mut overdue = Task::new(INBOX, "late bill");
    overdue.set_schedule(Some(Schedule {
        due: Due::at(
            date(2026, 12, 2),
            NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
        ),
        repeat: Some(todo_core::Repeat::Days(7)),
    }));
    app.update(cx, |app, cx| app.save(overdue, cx));

    cx.simulate_keystrokes("secondary-1");
    click_drawn(cx, "reschedule-overdue");
    let moved = task(&app, cx, "late bill");
    assert_eq!(moved.due, Some(date(2026, 12, 5)));
    assert_eq!(moved.due_time, NaiveTime::from_hms_opt(17, 0, 0));
    assert_eq!(moved.repeat, Some(todo_core::Repeat::Days(7)));

    cx.simulate_keystrokes("secondary-z");
    assert_eq!(task(&app, cx, "late bill").due, Some(date(2026, 12, 2)));
}

#[gpui::test]
fn task_hover_actions_and_context_menu_set_priority_and_delete(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    seed(&app, cx, &["call bank"]);
    cx.simulate_keystrokes("j");
    click_drawn(cx, "task-act-more-0");
    assert!(app.read_with(cx, |app, _| matches!(
        app.mode,
        crate::Mode::TaskMenu { .. }
    )));
    assert!(drawn(cx, "task-menu-panel"));

    click_drawn(cx, "task-menu-p1");
    assert_eq!(task(&app, cx, "call bank").priority, Priority::High);
    assert!(app.read_with(cx, |app, _| matches!(app.mode, crate::Mode::Browsing)));

    click_drawn(cx, "task-act-more-0");
    click_drawn(cx, "task-menu-delete");
    assert!(task(&app, cx, "call bank").deleted);
    assert!(app.read_with(cx, |app, _| matches!(app.mode, crate::Mode::Browsing)));
}

#[gpui::test]
fn question_mark_toggles_the_shortcuts_cheat_sheet(cx: &mut TestAppContext) {
    let (app, cx) = launch(cx);
    assert!(app.read_with(cx, |app, _| matches!(app.mode, crate::Mode::Browsing)));
    cx.simulate_keystrokes("?");
    assert!(app.read_with(cx, |app, _| matches!(app.mode, crate::Mode::Shortcuts)));
    assert!(drawn(cx, "shortcuts-modal"));
    cx.simulate_keystrokes("escape");
    assert!(app.read_with(cx, |app, _| matches!(app.mode, crate::Mode::Browsing)));
    assert_eq!(current(&app, cx), INBOX_VIEW);
}
