use gpui::{Entity, TestAppContext, VisualTestContext};
use todo_core::{INBOX, Task};
use todo_store::Store;

use crate::{TodoApp, bind_keys, theme::Theme};

fn launch(cx: &mut TestAppContext) -> (Entity<TodoApp>, &mut VisualTestContext) {
    cx.update(|cx| {
        cx.set_global(Theme::dark());
        bind_keys(cx);
    });
    cx.add_window_view(|window, cx| {
        TodoApp::new(Store::open_in_memory().unwrap(), None, window, cx)
    })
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
    assert!(all(&app, cx).is_empty());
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
    assert!(titles(&app, cx).is_empty());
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
