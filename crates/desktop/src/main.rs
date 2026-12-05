mod theme;

use gpui::{
    App, Application, Bounds, Context, Window, WindowBounds, WindowOptions, div, prelude::*, px,
    size,
};
use theme::{ActiveTheme, Theme};
use todo_core::{ListId, Task};
use uuid::Uuid;

struct TodoApp {
    tasks: Vec<Task>,
}

impl TodoApp {
    fn sample() -> Self {
        let inbox = ListId(Uuid::new_v4());
        let mut done = Task::new(inbox, "Set up Tailscale");
        done.done = true;
        Self {
            tasks: vec![
                Task::new(inbox, "Scaffold the workspace"),
                Task::new(inbox, "Write the sync endpoints"),
                done,
            ],
        }
    }
}

impl Render for TodoApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .bg(theme.background)
            .text_color(theme.text)
            .child(div().text_xl().pb_2().child("Inbox"))
            .children(self.tasks.iter().enumerate().map(|(ix, task)| {
                div()
                    .id(ix)
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .hover(|s| s.bg(theme.surface_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let task = &mut this.tasks[ix];
                        task.done = !task.done;
                        task.updated_at = chrono::Utc::now();
                        cx.notify();
                    }))
                    .child(
                        div()
                            .size_4()
                            .rounded_sm()
                            .border_1()
                            .border_color(theme.accent)
                            .when(task.done, |d| d.bg(theme.accent)),
                    )
                    .child(
                        div()
                            .when(task.done, |d| d.line_through().text_color(theme.text_muted))
                            .child(task.title.clone()),
                    )
            }))
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        cx.set_global(Theme::dark());
        let bounds = Bounds::centered(None, size(px(420.), px(560.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(|_| TodoApp::sample()),
        )
        .unwrap();
        cx.activate(true);
    });
}
