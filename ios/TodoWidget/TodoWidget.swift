import SwiftData
import SwiftUI
import WidgetKit

struct DueRow: Identifiable, Sendable {
    var id: UUID
    var title: String
    var label: DueLabel
}

struct DueEntry: TimelineEntry {
    var date: Date
    var rows: [DueRow]
}

struct DueProvider: TimelineProvider {
    func placeholder(in context: Context) -> DueEntry {
        DueEntry(
            date: .now,
            rows: [
                DueRow(
                    id: UUID(), title: "Pay rent",
                    label: DueLabel(text: "Overdue", urgency: .overdue)),
                DueRow(
                    id: UUID(), title: "Call the dentist",
                    label: DueLabel(text: "Today", urgency: .today)),
            ])
    }

    func getSnapshot(in context: Context, completion: @escaping @Sendable (DueEntry) -> Void) {
        completion(context.isPreview ? placeholder(in: context) : Self.entry(at: .now))
    }

    func getTimeline(in context: Context, completion: @escaping @Sendable (Timeline<DueEntry>) -> Void) {
        let now = Date.now
        let midnight = Calendar.current.nextDate(
            after: now, matching: DateComponents(hour: 0, minute: 0), matchingPolicy: .nextTime)!
        // The midnight entry re-evaluates "today" even if the system reloads late; one entry a
        // minute after each timed task's time turns it overdue.
        let turns = Self.timedDues(at: now).compactMap { $0.date()?.addingTimeInterval(60) }
            .filter { $0 > now && $0 < midnight }
        let dates = [now] + Set(turns).sorted() + [midnight]
        completion(Timeline(entries: dates.map(Self.entry(at:)), policy: .after(midnight)))
    }

    /// Today's timed dues among the rows shown now.
    private static func timedDues(at date: Date) -> [Due] {
        guard let container = try? Storage.widgetContainer() else { return [] }
        let tasks = (try? ModelContext(container).fetch(FetchDescriptor<TaskItem>())) ?? []
        let today = CalendarDay(date)
        return dueNow(tasks, today: today).compactMap(\.dueAt).filter { $0.time != nil && $0.day == today }
    }

    static func entry(at date: Date) -> DueEntry {
        let today = CalendarDay(date)
        guard let container = try? Storage.widgetContainer() else {
            return DueEntry(date: date, rows: [])
        }
        let context = ModelContext(container)
        let tasks = (try? context.fetch(FetchDescriptor<TaskItem>())) ?? []
        let rows = dueNow(tasks, today: today).compactMap { task in
            task.dueAt.map { DueRow(id: task.id, title: task.title, label: dueLabel(for: $0, now: date)) }
        }
        return DueEntry(date: date, rows: rows)
    }
}

struct DueView: View {
    @Environment(\.widgetFamily) private var family
    var entry: DueEntry

    private var capacity: Int { family == .systemSmall ? 3 : 4 }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline) {
                Text("Due")
                    .font(.headline)
                    .foregroundStyle(Theme.text)
                Spacer()
                if !entry.rows.isEmpty {
                    Text("\(entry.rows.count)")
                        .font(.headline.monospacedDigit())
                        .foregroundStyle(
                            Theme.due(entry.rows.contains { $0.label.urgency == .overdue } ? .overdue : .today))
                }
            }
            if entry.rows.isEmpty {
                Spacer()
                Text("Nothing due")
                    .font(.subheadline)
                    .foregroundStyle(Theme.textMuted)
                Spacer()
            } else {
                ForEach(entry.rows.prefix(capacity)) { row in
                    HStack(spacing: 8) {
                        Button(intent: CompleteTaskIntent(taskID: row.id)) {
                            Image(systemName: "circle")
                                .font(.title3)
                                .foregroundStyle(Theme.textMuted)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Mark done")
                        DueRowContent(title: row.title, label: row.label, compact: family == .systemSmall)
                    }
                }
                if entry.rows.count > capacity {
                    Text("+\(entry.rows.count - capacity) more")
                        .font(.caption)
                        .foregroundStyle(Theme.textMuted)
                }
                Spacer(minLength: 0)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .containerBackground(Theme.background, for: .widget)
    }
}

struct TodoWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "TodoDue", provider: DueProvider()) { entry in
            DueView(entry: entry)
        }
        .configurationDisplayName("Due")
        .description("Tasks due today and overdue.")
        .supportedFamilies([.systemSmall, .systemMedium])
    }
}

@main
struct TodoWidgetBundle: WidgetBundle {
    var body: some Widget { TodoWidget() }
}
