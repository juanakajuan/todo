import Foundation

/// A live, undone task with a due date, the only tasks that can notify.
struct DueTask: Equatable, Sendable {
    var id: UUID
    var title: String
    var listName: String
    var due: CalendarDay

    /// One (task, due date) pair notifies once per device, so a new due date re-arms it.
    var key: String { "\(id.uuidString.lowercased()).\(due.text)" }
}

struct Reminder: Equatable, Sendable {
    enum Fire: Equatable, Sendable {
        case now
        case at(Date)
    }

    var id: String
    var title: String
    var body: String
    var fire: Fire
    fileprivate var keys: [String]
}

struct ReminderPlan: Equatable, Sendable {
    var reminders: [Reminder]
    /// Pair key to the moment it fires (or fired). Entries at or before `now` count as notified.
    var ledger: [String: Date]
}

/// Mirrors `crates/desktop/src/notify.rs`: a task due today or earlier is announced from 09:00,
/// 1 to 3 pending at once as individual notifications and more as one summary. A task due later
/// is scheduled for 09:00 on its due date. A pure function of tasks, clock and ledger, so
/// replanning after every edit and merge is idempotent.
enum ReminderPlanner {
    static let notifyHour = 9
    static let maxIndividual = 3
    /// iOS keeps at most 64 pending local notifications.
    static let maxScheduled = 60
    static let idPrefix = ReminderID.prefix

    static func plan(
        tasks: [DueTask], now: Date, ledger: [String: Date], calendar: Calendar = .current
    ) -> ReminderPlan {
        let today = CalendarDay(now, in: calendar)

        struct Wanted {
            var task: DueTask
            var fireDay: CalendarDay
            var fireAt: Date
        }
        var wanted: [Wanted] = []
        for task in tasks {
            let fireDay = max(task.due, today)
            guard let day = fireDay.date(in: calendar),
                let fireAt = calendar.date(
                    bySettingHour: notifyHour, minute: 0, second: 0, of: day)
            else { continue }
            if fireAt <= now, let fired = ledger[task.key], fired <= now { continue }
            wanted.append(Wanted(task: task, fireDay: fireDay, fireAt: fireAt))
        }

        var reminders: [Reminder] = []
        let groups = Dictionary(grouping: wanted) { $0.fireAt }
        for (fireAt, group) in groups {
            let immediate = fireAt <= now
            let fireDay = group[0].fireDay
            let members = group.map(\.task).sorted(by: dueOrder)
            let fire: Reminder.Fire = immediate ? .now : .at(fireAt)
            let stamp = Int(now.timeIntervalSince1970)
            if members.count > maxIndividual {
                let overdue = members.filter { $0.due < fireDay }.count
                let body = [(members.count - overdue, "due today"), (overdue, "overdue")]
                    .filter { $0.0 > 0 }
                    .map { "\($0.0) \($0.1)" }
                    .joined(separator: ", ")
                reminders.append(
                    Reminder(
                        id: "\(idPrefix)summary.\(fireDay.text)" + (immediate ? ".\(stamp)" : ""),
                        title: "\(members.count) tasks due", body: body, fire: fire,
                        keys: members.map(\.key)))
            } else {
                for task in members {
                    reminders.append(
                        Reminder(
                            id: "\(ReminderID.taskPrefix(task.id))\(task.due.text)" + (immediate ? ".\(stamp)" : ""),
                            title: task.title,
                            body: "\(task.listName) · \(task.due < fireDay ? "overdue" : "due today")",
                            fire: fire, keys: [task.key]))
                }
            }
        }

        reminders.sort { a, b in
            (a.fire.date(now), a.id) < (b.fire.date(now), b.id)
        }
        let scheduled = reminders.filter { $0.fire != .now }.prefix(maxScheduled)
        let kept = reminders.filter { $0.fire == .now } + scheduled

        var next = ledger.filter { $0.value <= now }
        for reminder in kept {
            for key in reminder.keys { next[key] = reminder.fire.date(now) }
        }
        return ReminderPlan(reminders: kept, ledger: next)
    }

    private static func dueOrder(_ a: DueTask, _ b: DueTask) -> Bool {
        if a.due != b.due { return a.due < b.due }
        return a.title.utf8.lexicographicallyPrecedes(b.title.utf8)
    }
}

extension Reminder.Fire {
    func date(_ now: Date) -> Date {
        switch self {
        case .now: now
        case .at(let date): date
        }
    }
}
