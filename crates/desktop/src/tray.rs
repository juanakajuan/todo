//! A tray / menu-bar icon that keeps the app reachable after its window is closed.
//!
//! The menu is "Show Todo", a disabled "N due today" line, a separator and "Quit".
//! macOS uses `tray-icon` (it needs the main thread, and GPUI owns `NSApp`'s run loop).
//! Linux uses `ksni`, a `StatusNotifierItem` over D-Bus on its own thread, because
//! `tray-icon` would need GTK there and GPUI does not run it.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    Show,
    Quit,
}

/// `None` when the platform has no tray or creating it failed. The app then runs without one.
pub struct Tray(backend::Backend);

impl Tray {
    pub fn new() -> Option<Self> {
        backend::Backend::new().map(Self)
    }

    pub fn set_due_count(&self, count: usize) {
        self.0.set_due_count(count);
    }

    pub fn try_recv(&self) -> Option<TrayCommand> {
        self.0.try_recv()
    }
}

fn due_label(count: usize) -> String {
    match count {
        0 => "Nothing due".into(),
        n => format!("{n} due today"),
    }
}

/// A ring with a checkmark, as straight-alpha RGBA in one colour.
fn icon_rgba(size: u32, rgb: [u8; 3]) -> Vec<u8> {
    type Point = (f32, f32);

    fn segment_distance(point: Point, from: Point, to: Point) -> f32 {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let along = (point.0 - from.0) * dx + (point.1 - from.1) * dy;
        let t = (along / (dx * dx + dy * dy)).clamp(0., 1.);
        (point.0 - (from.0 + t * dx)).hypot(point.1 - (from.1 + t * dy))
    }

    #[allow(clippy::cast_precision_loss)]
    let edge = size as f32;
    let (radius, stroke) = (edge * 0.44, edge * 0.085);
    let check = [
        (edge * 0.30, edge * 0.52),
        (edge * 0.44, edge * 0.66),
        (edge * 0.71, edge * 0.38),
    ];
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            #[allow(clippy::cast_precision_loss)]
            let point = (x as f32 + 0.5, y as f32 + 0.5);
            let ring = ((point.0 - edge / 2.).hypot(point.1 - edge / 2.) - radius).abs();
            let tick = segment_distance(point, check[0], check[1])
                .min(segment_distance(point, check[1], check[2]));
            let coverage = (stroke / 2. + 0.5 - ring.min(tick)).clamp(0., 1.);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let alpha = (coverage * 255.).round() as u8;
            pixels.extend([rgb[0], rgb[1], rgb[2], alpha]);
        }
    }
    pixels
}

#[cfg(target_os = "macos")]
mod backend {
    use tray_icon::{
        Icon, TrayIcon, TrayIconBuilder,
        menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem},
    };

    use super::{TrayCommand, due_label, icon_rgba};

    const ICON_SIZE: u32 = 36;

    pub struct Backend {
        icon: TrayIcon,
        due: MenuItem,
        show: MenuId,
        quit: MenuId,
    }

    impl Backend {
        pub fn new() -> Option<Self> {
            let build = || -> Result<Self, Box<dyn std::error::Error>> {
                let show = MenuItem::new("Show Todo", true, None);
                let due = MenuItem::new(due_label(0), false, None);
                let quit = MenuItem::new("Quit", true, None);
                let menu = Menu::new();
                menu.append_items(&[&show, &due, &PredefinedMenuItem::separator(), &quit])?;
                let icon = Icon::from_rgba(icon_rgba(ICON_SIZE, [0, 0, 0]), ICON_SIZE, ICON_SIZE)?;
                let icon = TrayIconBuilder::new()
                    .with_icon_templated(icon)
                    .with_menu(Box::new(menu))
                    .with_tooltip("Todo")
                    .build()?;
                Ok(Self {
                    icon,
                    show: show.id().clone(),
                    quit: quit.id().clone(),
                    due,
                })
            };
            build()
                .inspect(|_| eprintln!("tray: menu-bar icon created"))
                .inspect_err(|e| eprintln!("tray: not created, running without it: {e}"))
                .ok()
        }

        pub fn set_due_count(&self, count: usize) {
            self.due.set_text(due_label(count));
            self.icon.set_title((count > 0).then(|| count.to_string()));
        }

        pub fn try_recv(&self) -> Option<TrayCommand> {
            while let Ok(event) = MenuEvent::receiver().try_recv() {
                if event.id == self.show {
                    return Some(TrayCommand::Show);
                }
                if event.id == self.quit {
                    return Some(TrayCommand::Quit);
                }
            }
            None
        }
    }
}

#[cfg(target_os = "linux")]
mod backend {
    use std::sync::mpsc::{Receiver, Sender, channel};

    use ksni::{
        Icon, ToolTip,
        blocking::{Handle, TrayMethods},
        menu::{MenuItem, StandardItem},
    };

    use super::{TrayCommand, due_label, icon_rgba};

    const ICON_SIZE: u32 = 32;
    /// The accent from `theme.rs`. A tray has no template icons, so it is a fixed colour.
    const ACCENT: [u8; 3] = [0x0A, 0x84, 0xFF];

    struct Sni {
        due: usize,
        commands: Sender<TrayCommand>,
    }

    impl Sni {
        fn send(&self, command: TrayCommand) {
            // The receiver only goes away when the app is quitting.
            self.commands.send(command).ok();
        }
    }

    impl ksni::Tray for Sni {
        fn id(&self) -> String {
            "todo".into()
        }

        fn title(&self) -> String {
            match self.due {
                0 => "Todo".into(),
                n => format!("Todo ({n})"),
            }
        }

        fn icon_pixmap(&self) -> Vec<Icon> {
            let rgba = icon_rgba(ICON_SIZE, ACCENT);
            let argb = rgba
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|&[r, g, b, a]| [a, r, g, b])
                .collect();
            vec![Icon {
                width: ICON_SIZE.cast_signed(),
                height: ICON_SIZE.cast_signed(),
                data: argb,
            }]
        }

        fn tool_tip(&self) -> ToolTip {
            ToolTip {
                title: "Todo".into(),
                description: due_label(self.due),
                ..Default::default()
            }
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            self.send(TrayCommand::Show);
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            vec![
                StandardItem {
                    label: "Show Todo".into(),
                    activate: Box::new(|this: &mut Self| this.send(TrayCommand::Show)),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: due_label(self.due),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
                StandardItem {
                    label: "Quit".into(),
                    activate: Box::new(|this: &mut Self| this.send(TrayCommand::Quit)),
                    ..Default::default()
                }
                .into(),
            ]
        }
    }

    pub struct Backend {
        handle: Handle<Sni>,
        commands: Receiver<TrayCommand>,
    }

    impl Backend {
        pub fn new() -> Option<Self> {
            let (tx, commands) = channel();
            let tray = Sni {
                due: 0,
                commands: tx,
            };
            match tray.spawn() {
                Ok(handle) => {
                    eprintln!("tray: StatusNotifierItem created");
                    Some(Self { handle, commands })
                }
                Err(e) => {
                    eprintln!("tray: not created, running without it: {e}");
                    None
                }
            }
        }

        pub fn set_due_count(&self, count: usize) {
            self.handle.update(|tray| tray.due = count);
        }

        pub fn try_recv(&self) -> Option<TrayCommand> {
            self.commands.try_recv().ok()
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod backend {
    use super::TrayCommand;

    pub struct Backend;

    impl Backend {
        pub fn new() -> Option<Self> {
            eprintln!("tray: not supported on this platform, running without it");
            None
        }

        pub fn set_due_count(&self, _: usize) {}

        pub fn try_recv(&self) -> Option<TrayCommand> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_line_counts_due_tasks_or_says_nothing_is_due() {
        assert_eq!(due_label(0), "Nothing due");
        assert_eq!(due_label(1), "1 due today");
        assert_eq!(due_label(12), "12 due today");
    }

    fn alpha(pixels: &[u8], size: u32, x: u32, y: u32) -> u8 {
        pixels[((y * size + x) * 4 + 3) as usize]
    }

    #[test]
    fn the_icon_is_a_ring_with_a_check_in_the_requested_colour() {
        let size = 36;
        let pixels = icon_rgba(size, [1, 2, 3]);
        assert_eq!(pixels.len(), (size * size * 4) as usize);
        assert_eq!(&pixels[..3], &[1, 2, 3]);
        assert_eq!(alpha(&pixels, size, 0, 0), 0, "corner is outside the ring");
        assert_eq!(
            alpha(&pixels, size, 2, size / 2),
            255,
            "left edge of the ring"
        );
        assert_eq!(
            alpha(&pixels, size, 16, 24),
            255,
            "the short stroke of the check"
        );
        assert_eq!(
            alpha(&pixels, size, 12, 12),
            0,
            "inside the ring, off the check"
        );
    }
}
