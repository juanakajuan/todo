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
