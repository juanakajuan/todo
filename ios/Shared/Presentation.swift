import Foundation

/// Pure rules for what the UI shows, mirroring the desktop app.

/// A task whose list is missing or deleted (and isn't Inbox) is shown in Inbox.
func home(of listID: UUID, liveLists: Set<UUID>) -> UUID {
    liveLists.contains(listID) ? listID : WireID.inbox.uuid
}

/// The list a task row names, or nil when the view is already that list. `viewing` is nil for a
/// view that gathers every list (Today), which names each row's list.
func listLabel(home: UUID, viewing: UUID?) -> UUID? {
    home == viewing ? nil : home
}

/// A list's name with its emoji in front, if it has one.
func listTitle(name: String, emoji: String?) -> String {
    emoji.map { "\($0) \(name)" } ?? name
}

/// An emoji field keeps one Character (a flag or a family is one), or nothing when blank. Like
/// `list_name::is_emoji` on the desktop, a Character with an ASCII, letter or digit scalar is
/// not an emoji, so the desktop's `[emoji] name` text form reads it back the same.
func normalizedEmoji(_ text: String) -> String? {
    guard let first = text.trimmingCharacters(in: .whitespacesAndNewlines).first,
        first.unicodeScalars.allSatisfy({
            !$0.isASCII && !CharacterSet.alphanumerics.contains($0)
        })
    else { return nil }
    return String(first)
}

/// What a row's list label shows: the built-in Inbox, or a live list by name.
enum ListBadge: Equatable {
    case inbox
    case list(title: String)
}

/// (done, undated last, due, title), like the desktop: within a day, timed tasks come first in
/// time order. Titles compare by UTF-8 bytes.
func displayOrder(_ tasks: [TaskItem]) -> [TaskItem] {
    tasks.sorted { a, b in
        if a.done != b.done { return !a.done }
        switch (a.dueAt, b.dueAt) {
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

/// `Today`, `Tomorrow`, a weekday or a date, with the time after it when there is one; a
/// timed task due today shows only its time (`1 PM`). Mirrors the desktop `due::label`.
func dueLabel(
    for due: Due, now: Date, calendar: Calendar = .current, locale: Locale = .current
) -> DueLabel {
    let moment = due.date(in: calendar)!
    func format(_ template: String) -> String {
        let formatter = DateFormatter()
        formatter.calendar = calendar
        formatter.timeZone = calendar.timeZone
        formatter.locale = locale
        formatter.setLocalizedDateFormatFromTemplate(template)
        return formatter.string(from: moment)
    }
    let today = CalendarDay(now, in: calendar)
    let days = today.days(until: due.day, in: calendar)
    let day: String? =
        switch days {
        case 0: nil
        case 1: "Tomorrow"
        case 2...6: format("EEE")
        default: format(due.day.year == today.year ? "MMMd" : "MMMdy")
        }
    let time = due.time.map { timeLabel($0, calendar: calendar, locale: locale) }
    let text = [day ?? (time == nil ? "Today" : nil), time].compactMap { $0 }.joined(separator: " ")
    if due.isOverdue(at: now, in: calendar) {
        return DueLabel(text: "Overdue · \(text)", urgency: .overdue)
    }
    return DueLabel(text: text, urgency: days == 0 ? .today : .later)
}

/// `1 PM`, or `1:30 PM` when the minutes aren't zero, in `locale`'s clock.
func timeLabel(_ time: ClockTime, calendar: Calendar = .current, locale: Locale = .current) -> String {
    let formatter = DateFormatter()
    formatter.calendar = calendar
    formatter.timeZone = calendar.timeZone
    formatter.locale = locale
    formatter.setLocalizedDateFormatFromTemplate(time.minute == 0 ? "j" : "jmm")
    let moment = calendar.date(from: DateComponents(year: 2000, month: 1, day: 1, hour: time.hour, minute: time.minute))!
    return formatter.string(from: moment)
}

/// Live, undone tasks due `today` or earlier, in display order. The widget uses it.
func dueNow(_ tasks: [TaskItem], today: CalendarDay) -> [TaskItem] {
    displayOrder(
        tasks.filter { task in
            guard !task.deleted, !task.done, let due = task.due else { return false }
            return due <= today
        })
}
