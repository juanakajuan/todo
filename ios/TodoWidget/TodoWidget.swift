import SwiftData
import SwiftUI
import WidgetKit

struct DueRow: Identifiable, Sendable {
    var id: UUID
    var title: String
    var overdue: Bool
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
                DueRow(id: UUID(), title: "Pay rent", overdue: true),
                DueRow(id: UUID(), title: "Call the dentist", overdue: false),
            ])
    }

    func getSnapshot(in context: Context, completion: @escaping @Sendable (DueEntry) -> Void) {
        completion(context.isPreview ? placeholder(in: context) : Self.entry(at: .now))
    }

    func getTimeline(in context: Context, completion: @escaping @Sendable (Timeline<DueEntry>) -> Void) {
        let now = Date.now
        let midnight = Calendar.current.nextDate(
            after: now, matching: DateComponents(hour: 0, minute: 0), matchingPolicy: .nextTime)!
        // The second entry re-evaluates "today" at midnight even if the system reloads late.
        completion(
            Timeline(
                entries: [Self.entry(at: now), Self.entry(at: midnight)], policy: .after(midnight)))
    }

    static func entry(at date: Date) -> DueEntry {
        let today = CalendarDay(date)
        guard let container = try? Storage.widgetContainer() else {
            return DueEntry(date: date, rows: [])
        }
        let context = ModelContext(container)
        let tasks = (try? context.fetch(FetchDescriptor<TaskItem>())) ?? []
        let rows = dueNow(tasks, today: today).map {
            DueRow(id: $0.id, title: $0.title, overdue: $0.due.map { $0 < today } ?? false)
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
                        .foregroundStyle(entry.rows.contains(where: \.overdue) ? Theme.danger : Theme.accent)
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
                        Text(row.title)
                            .font(.subheadline)
                            .lineLimit(1)
                            .foregroundStyle(row.overdue ? Theme.danger : Theme.text)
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
