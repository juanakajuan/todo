import Foundation

/// Pure rules for what the UI shows, mirroring the desktop app.

/// A task whose list is missing or deleted (and isn't Inbox) is shown in Inbox.
func home(of listID: UUID, liveLists: Set<UUID>) -> UUID {
    liveLists.contains(listID) ? listID : WireID.inbox.uuid
}

/// The list a task row names, or nil when the view is already that list. Only cross-list views
/// (Today, #22) show a task whose home differs from the list being viewed.
func listLabel(home: UUID, viewing: UUID) -> UUID? {
    home == viewing ? nil : home
}

/// What a row's list label shows: the built-in Inbox, or a live list by name.
enum ListBadge: Equatable {
    case inbox
    case list(String)
}

/// (done, undated last, due, title), like the desktop. Titles compare by UTF-8 bytes.
func displayOrder(_ tasks: [TaskItem]) -> [TaskItem] {
    tasks.sorted { a, b in
        if a.done != b.done { return !a.done }
        switch (a.due, b.due) {
        case let (x?, y?) where x != y: return x < y
        case (nil, _?): return false
        case (_?, nil): return true
        default: break
        }
        return a.title.utf8.lexicographicallyPrecedes(b.title.utf8)
    }
}

/// Lists by name, ties by id, as the desktop sidebar does.
func displayOrder(_ lists: [TaskList]) -> [TaskList] {
    lists.sorted { a, b in
        if a.name != b.name { return a.name.utf8.lexicographicallyPrecedes(b.name.utf8) }
        return WireID(a.id) < WireID(b.id)
    }
}

enum Urgency: Equatable {
    case overdue, today, later
}

struct DueLabel: Equatable {
    var text: String
    var urgency: Urgency
}

func dueLabel(
    for due: CalendarDay, today: CalendarDay, calendar: Calendar = .current,
    locale: Locale = .current
) -> DueLabel {
    func format(_ template: String) -> String {
        let formatter = DateFormatter()
        formatter.calendar = calendar
        formatter.timeZone = calendar.timeZone
        formatter.locale = locale
        formatter.setLocalizedDateFormatFromTemplate(template)
        return formatter.string(from: due.date(in: calendar)!)
    }
    let date = format(due.year == today.year ? "MMMd" : "MMMdy")
    switch today.days(until: due, in: calendar) {
    case ..<0: return DueLabel(text: "Overdue · \(date)", urgency: .overdue)
    case 0: return DueLabel(text: "Today", urgency: .today)
    case 1: return DueLabel(text: "Tomorrow", urgency: .later)
    case 2...6: return DueLabel(text: format("EEE"), urgency: .later)
    default: return DueLabel(text: date, urgency: .later)
    }
}

/// Live, undone tasks due `today` or earlier, in display order. The widget uses it.
func dueNow(_ tasks: [TaskItem], today: CalendarDay) -> [TaskItem] {
    displayOrder(
        tasks.filter { task in
            guard !task.deleted, !task.done, let due = task.due else { return false }
            return due <= today
        })
}
