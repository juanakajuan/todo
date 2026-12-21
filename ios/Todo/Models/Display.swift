import Foundation

/// A view's display options (sort, group, show completed) and the pure function that applies
/// them, mirroring the desktop `display.rs`. The options are per view and per device: they live
/// in UserDefaults, never in a `Snapshot`.

enum DisplaySort: String, CaseIterable, Identifiable {
    /// Undone first, then by due (undated last), then by title. The order before this menu.
    case smart
    /// By due, undated last, then by title. Done tasks are not set apart.
    case due
    /// Highest priority first, then due, then title.
    case priority
    /// By title, ignoring case.
    case title
    /// Oldest first. Tasks made before `createdAt` existed count as the oldest.
    case added

    var id: Self { self }

    var label: String {
        switch self {
        case .smart: "Smart"
        case .due: "Due Date"
        case .priority: "Priority"
        case .title: "Title"
        case .added: "Date Added"
        }
    }
}

enum DisplayGroup: String, CaseIterable, Identifiable {
    case none
    /// By home list: Inbox, then the lists by name. Today only.
    case list
    /// Overdue, Today, Tomorrow, Later, No Date, then Completed. List views only.
    case due

    var id: Self { self }

    /// A list view holds one list, and Today only dues up to today, so each offers the
    /// grouping that splits it.
    static func choices(for ref: ListRef) -> [DisplayGroup] {
        ref == .today ? [.none, .list] : [.none, .due]
    }

    var label: String {
        switch self {
        case .none: "None"
        case .list: "List"
        case .due: "Due Date"
        }
    }
}

struct DisplayOptions: Equatable {
    var sort: DisplaySort = .smart
    var group: DisplayGroup = .none
    var showCompleted: Bool

    /// What each view showed before this menu: Today hides done tasks, a list shows them.
    init(defaultFor ref: ListRef) {
        showCompleted = ref != .today
    }

    init(sort: DisplaySort, group: DisplayGroup, showCompleted: Bool) {
        self.sort = sort
        self.group = group
        self.showCompleted = showCompleted
    }

    /// The UserDefaults key that holds `ref`'s options.
    static func key(for ref: ListRef) -> String {
        switch ref {
        case .today: "display:today"
        case .inbox, .list: "display:\(WireID(ref.id).text)"
        }
    }

    /// The stored form, the same as the desktop's: `sort=due;group=none;completed=1`.
    var encoded: String {
        "sort=\(sort.rawValue);group=\(group.rawValue);completed=\(showCompleted ? 1 : 0)"
    }

    /// Reads the stored form. A missing, unknown or out-of-place field keeps `ref`'s default,
    /// so a bad value never hides tasks for good.
    init(decoding text: String, for ref: ListRef) {
        self.init(defaultFor: ref)
        for field in text.split(separator: ";") {
            let parts = field.split(separator: "=", maxSplits: 1).map(String.init)
            guard parts.count == 2 else { continue }
            switch (parts[0], parts[1]) {
            case ("sort", let value):
                sort = DisplaySort(rawValue: value) ?? sort
            case ("group", let value):
                if let group = DisplayGroup(rawValue: value),
                    DisplayGroup.choices(for: ref).contains(group)
                {
                    self.group = group
                }
            case ("completed", "1"): showCompleted = true
            case ("completed", "0"): showCompleted = false
            default: break
            }
        }
    }
}

/// A due-date group, in the order they show.
enum DueGroup: Int, Comparable {
    case overdue, today, tomorrow, later, noDate, completed

    static func < (a: DueGroup, b: DueGroup) -> Bool { a.rawValue < b.rawValue }

    static func of(_ task: TaskItem, today: CalendarDay) -> DueGroup {
        if task.done { return .completed }
        guard let due = task.due else { return .noDate }
        if due < today { return .overdue }
        if due == today { return .today }
        if due == today.adding(days: 1) { return .tomorrow }
        return .later
    }

    var label: String {
        switch self {
        case .overdue: "Overdue"
        case .today: "Today"
        case .tomorrow: "Tomorrow"
        case .later: "Later"
        case .noDate: "No Date"
        case .completed: "Completed"
        }
    }
}

/// The title over a group of rows.
enum SectionHeading: Hashable {
    case list(UUID)
    case due(DueGroup)
}

/// Rows under one heading. With no grouping there is one section, with no heading.
struct TaskSection: Identifiable {
    var heading: SectionHeading?
    var tasks: [TaskItem]

    var id: String {
        switch heading {
        case nil: "all"
        case .list(let id): "list:\(id)"
        case .due(let group): "due:\(group.rawValue)"
        }
    }
}

extension DisplaySort {
    /// Whether `a` sorts before `b`. Titles compare by UTF-8 bytes, like the desktop; ties go
    /// to the id, so the order is total.
    func precedes(_ a: TaskItem, _ b: TaskItem) -> Bool {
        func bytes(_ x: String, _ y: String) -> Bool? {
            x == y ? nil : x.utf8.lexicographicallyPrecedes(y.utf8)
        }
        func undatedLast(_ x: TaskItem, _ y: TaskItem) -> Bool? {
            switch (x.dueAt, y.dueAt) {
            case let (p?, q?) where p != q: p < q
            case (nil, _?): false
            case (_?, nil): true
            default: nil
            }
        }
        let steps: [() -> Bool?] =
            switch self {
            case .smart: [
                    { a.done == b.done ? nil : !a.done },
                    { undatedLast(a, b) },
                    { bytes(a.title, b.title) },
                ]
            case .due: [{ undatedLast(a, b) }, { bytes(a.title, b.title) }]
            case .priority: [
                    { a.priority == b.priority ? nil : a.priority > b.priority },
                    { undatedLast(a, b) },
                    { bytes(a.title, b.title) },
                ]
            case .title: [
                    { bytes(a.title.lowercased(), b.title.lowercased()) },
                    { bytes(a.title, b.title) },
                ]
            case .added: [
                    {
                        switch (a.createdAt, b.createdAt) {
                        case let (x?, y?) where x != y: x < y
                        case (nil, _?): true
                        case (_?, nil): false
                        default: nil
                        }
                    },
                    { bytes(a.title, b.title) },
                ]
            }
        for step in steps {
            if let result = step() { return result }
        }
        return WireID(a.id) < WireID(b.id)
    }
}

/// The tasks `ref` shows, filtered, sorted and grouped as `options` says. Empty groups are left
/// out. `lists` holds the live lists in display order. Today holds live, undone tasks due today
/// or earlier; with completed tasks shown, also those of them checked off today: done, and last
/// changed today.
func arrange(
    _ tasks: [TaskItem], ref: ListRef, lists: [TaskList], options: DisplayOptions,
    today: CalendarDay, calendar: Calendar = .current
) -> [TaskSection] {
    let live = Set(lists.map(\.id))
    let shown = tasks.filter { task in
        guard !task.deleted else { return false }
        if ref != .today {
            return (options.showCompleted || !task.done)
                && home(of: task.listID, liveLists: live) == ref.id
        }
        guard let due = task.due, due <= today else { return false }
        return !task.done
            || (options.showCompleted && CalendarDay(task.updatedAt.date, in: calendar) == today)
    }
    .sorted(by: options.sort.precedes)
    func heading(_ task: TaskItem) -> SectionHeading? {
        switch options.group {
        case .none: nil
        case .list: .list(home(of: task.listID, liveLists: live))
        case .due: .due(.of(task, today: today))
        }
    }
    func rank(_ heading: SectionHeading?) -> Int {
        switch heading {
        case nil: 0
        case .due(let group): group.rawValue
        case .list(let id) where id == WireID.inbox.uuid: 0
        case .list(let id): 1 + (lists.firstIndex { $0.id == id } ?? 0)
        }
    }
    var sections: [TaskSection] = []
    for task in shown.enumerated().sorted(by: { a, b in
        let (x, y) = (rank(heading(a.element)), rank(heading(b.element)))
        return x != y ? x < y : a.offset < b.offset
    }).map(\.element) {
        let h = heading(task)
        if sections.last?.heading == h, !sections.isEmpty {
            sections[sections.count - 1].tasks.append(task)
        } else {
            sections.append(TaskSection(heading: h, tasks: [task]))
        }
    }
    return sections
}
