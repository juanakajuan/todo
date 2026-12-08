import SwiftUI
import Testing

@testable import Todo

/// The widget and the app colour a due task the same way (issue #6).
@Suite struct DueStyleTests {
    @Test func urgencyUsesThemeRoles() {
        #expect(Theme.due(.overdue) == Theme.danger)
        #expect(Theme.due(.today) == Theme.accent)
        #expect(Theme.due(.later) == Theme.textMuted)
    }

    /// Everything the widget shows is overdue or due today, and each gets its own cue.
    @Test func widgetRowsGetTheAppsLabel() {
        let today = CalendarDay(year: 2026, month: 12, day: 7)
        let tasks = [
            taskItem("Call the dentist", due: today),
            taskItem("Pay rent", due: CalendarDay(year: 2026, month: 12, day: 3)),
        ]
        let labels = dueNow(tasks, today: today).map {
            ($0.title, dueLabel(for: $0.dueAt!, now: today.date()!).urgency)
        }
        #expect(labels.map(\.0) == ["Pay rent", "Call the dentist"])
        #expect(labels.map(\.1) == [.overdue, .today])
    }

    /// Writes the widget's rows, small and medium, to `TEST_RUNNER_SHOT_DIR` for review.
    @MainActor @Test func renderWidgetRows() throws {
        guard let dir = ProcessInfo.processInfo.environment["SHOT_DIR"] else { return }
        let rows = [
            ("Pay rent", DueLabel(text: "Overdue · Dec 3", urgency: .overdue)),
            ("Call the dentist", DueLabel(text: "Today", urgency: .today)),
            ("Renew passport", DueLabel(text: "Today", urgency: .today)),
        ]
        for (name, compact, width) in [("small", true, 170.0), ("medium", false, 364.0)] {
            let view = VStack(alignment: .leading, spacing: 6) {
                ForEach(rows, id: \.0) { row in
                    HStack(spacing: 8) {
                        Image(systemName: "circle").font(.title3).foregroundStyle(Theme.textMuted)
                        DueRowContent(title: row.0, label: row.1, compact: compact)
                    }
                }
            }
            .padding(16)
            .frame(width: width, alignment: .leading)
            .background(Theme.background)
            .environment(\.colorScheme, .dark)
            let renderer = ImageRenderer(content: view)
            renderer.scale = 3
            let data = try #require(renderer.uiImage?.pngData())
            try data.write(to: URL(fileURLWithPath: dir).appendingPathComponent("widget-\(name).png"))
        }
    }
}
