import Foundation
import SwiftData
import Testing

@testable import Todo

@MainActor
func makeStore(now: @escaping () -> Date = Date.init) throws -> TodoStore {
    let container = try ModelContainer(
        for: TaskItem.self, TaskList.self,
        configurations: ModelConfiguration(isStoredInMemoryOnly: true))
    return TodoStore(container: container, now: now)
}

@MainActor
@Suite struct StoreTests {
    @Test func editsStampUpdatedAtAndNotifyOnce() throws {
        var clock = Date(timeIntervalSince1970: 1_800_000_000)
        let store = try makeStore(now: { clock })
        var edits = 0
        store.didEdit = { edits += 1 }

        let task = try #require(store.addTask(title: "  milk ", in: TodoStore.inbox))
        #expect(task.title == "milk")
        let created = task.updatedAt
        clock += 5
        store.setDone(task, true)
        #expect(task.done && task.updatedAt > created)
        #expect(edits == 2)
        #expect(store.addTask(title: "   ", in: TodoStore.inbox) == nil)
        #expect(edits == 2)
    }

    @Test func deleteIsATombstoneThatStaysInTheSnapshot() throws {
        let store = try makeStore()
        let task = try #require(store.addTask(title: "x", in: TodoStore.inbox))
        store.delete(task)
        let snapshot = try store.snapshot()
        #expect(snapshot.tasks.count == 1 && snapshot.tasks[0].deleted)
    }

    @Test func deletingTasksTombstonesThemInOneEdit() throws {
        var clock = Date(timeIntervalSince1970: 1_800_000_000)
        let store = try makeStore(now: { clock })
        let a = try #require(store.addTask(title: "a", in: TodoStore.inbox))
        let b = try #require(store.addTask(title: "b", in: TodoStore.inbox))
        let keep = try #require(store.addTask(title: "keep", in: TodoStore.inbox))
        var edits = 0
        store.didEdit = { edits += 1 }
        clock += 5
        store.delete([a, b])
        #expect(edits == 1)
        let tasks = Dictionary(
            uniqueKeysWithValues: try store.snapshot().tasks.map { ($0.title, $0) })
        #expect(tasks["a"]?.deleted == true && tasks["b"]?.deleted == true)
        #expect(tasks["keep"]?.deleted == false)
        let stamps = ["a", "b", "keep"].compactMap { tasks[$0]?.updatedAt }
        #expect(stamps.count == 3 && stamps[0] == stamps[1] && stamps[0] > stamps[2])
        store.delete([])
        #expect(edits == 1)
    }

    @Test func deletingAListTombstonesItsTasksOnly() throws {
        let store = try makeStore()
        let list = try #require(store.addList(name: "Home"))
        let other = try #require(store.addList(name: "Work"))
        let inList = try #require(store.addTask(title: "a", in: list.id))
        let elsewhere = try #require(store.addTask(title: "b", in: other.id))
        store.delete(list)
        let snapshot = try store.snapshot()
        func deleted(_ id: UUID) -> Bool? {
            (snapshot.tasks.first { $0.id.uuid == id }?.deleted)
                ?? (snapshot.lists.first { $0.id.uuid == id }?.deleted)
        }
        #expect(deleted(list.id) == true && deleted(inList.id) == true)
        #expect(deleted(other.id) == false && deleted(elsewhere.id) == false)
    }

    @Test func editingAListStampsAndSyncsEmojiAndColour() throws {
        var clock = Date(timeIntervalSince1970: 1_800_000_000)
        let store = try makeStore(now: { clock })
        let list = try #require(store.addList(name: "Home"))
        let before = list.updatedAt
        clock += 1
        store.edit(list, name: "Home", emoji: "🧺🏠", color: .green)
        #expect(list.emoji == "🧺" && list.color == .green)
        #expect(list.updatedAt > before)
        let wire = try #require(try store.snapshot().lists.first)
        #expect(wire.emoji == "🧺" && wire.color == .green)
        #expect(TaskList(wire: wire).wire == wire)
    }

    @Test func mergeAppliesNewerRemoteKeepsNewerLocalAndInsertsNew() throws {
        var clock = Date(timeIntervalSince1970: 1_800_000_000)
        let store = try makeStore(now: { clock })
        let kept = try #require(store.addTask(title: "local newer", in: TodoStore.inbox))
        let replaced = try #require(store.addTask(title: "old", in: TodoStore.inbox))

        var newerRemote = replaced.wire
        newerRemote.title = "from server"
        newerRemote.updatedAt = Timestamp(nanosSinceEpoch: replaced.updatedAtNanos + 1_000)
        var staleRemote = kept.wire
        staleRemote.title = "stale"
        staleRemote.updatedAt = Timestamp(nanosSinceEpoch: kept.updatedAtNanos - 1_000)
        let fresh = WireTask(
            id: WireID(), listID: .inbox, title: "new", notes: "", due: nil, priority: .none,
            done: false, updatedAt: Timestamp(Date(timeIntervalSince1970: 1)), deleted: false)
        let list = WireList(
            id: WireID(), name: "Remote", updatedAt: Timestamp(nanosSinceEpoch: 5), deleted: false)

        clock += 1
        try store.merge(Snapshot(tasks: [newerRemote, staleRemote, fresh], lists: [list]))
        #expect(replaced.title == "from server")
        #expect(kept.title == "local newer")
        let snapshot = try store.snapshot()
        #expect(snapshot.tasks.count == 3 && snapshot.lists.map(\.name) == ["Remote"])

        // Merging the same snapshot again changes nothing.
        try store.merge(Snapshot(tasks: [newerRemote, staleRemote, fresh], lists: [list]))
        #expect(try store.snapshot().tasks.count == 3)
    }

    @Test func mergeDoesNotNotifyAsAnEdit() throws {
        let store = try makeStore()
        var edits = 0
        store.didEdit = { edits += 1 }
        try store.merge(Snapshot(tasks: [], lists: [WireList(id: WireID(), name: "n", updatedAt: Timestamp(nanosSinceEpoch: 1), deleted: false)]))
        #expect(edits == 0)
    }

    @Test func modelRoundTripsWireExactly() throws {
        let store = try makeStore()
        let snapshot = try JSONDecoder().decode(Snapshot.self, from: fixtureData("server_snapshot"))
        try store.merge(snapshot)
        let back = try store.snapshot()
        #expect(Set(back.tasks.map(\.id)) == Set(snapshot.tasks.map(\.id)))
        for task in snapshot.tasks {
            #expect(back.tasks.first { $0.id == task.id } == task)
        }
        #expect(back.lists == snapshot.lists)
    }
}

@MainActor
@Suite struct PresentationTests {
    private func day(_ y: Int, _ m: Int, _ d: Int) -> CalendarDay {
        CalendarDay(year: y, month: m, day: d)
    }

    private func item(
        _ title: String, due: CalendarDay? = nil, at time: ClockTime? = nil, done: Bool = false
    ) -> TaskItem {
        TaskItem(
            wire: WireTask(
                id: WireID(), listID: .inbox, title: title, notes: "", due: due, dueTime: time,
                priority: .none, done: done, updatedAt: Timestamp(nanosSinceEpoch: 0), deleted: false))
    }

    @Test func withinADayTimedTasksComeFirstInTimeOrder() {
        let tasks = [
            item("a untimed", due: day(2026, 12, 6)),
            item("b 1pm", due: day(2026, 12, 6), at: ClockTime(hour: 13, minute: 0)),
            item("c 9am", due: day(2026, 12, 6), at: ClockTime(hour: 9, minute: 0)),
            item("d earlier day", due: day(2026, 12, 5)),
        ]
        #expect(displayOrder(tasks).map(\.title) == ["d earlier day", "c 9am", "b 1pm", "a untimed"])
    }

    /// iOS writes a narrow no-break space before AM/PM; the desktop writes a plain one.
    private func plain(_ label: DueLabel) -> DueLabel {
        DueLabel(text: label.text.replacingOccurrences(of: "\u{202F}", with: " "), urgency: label.urgency)
    }

    @Test func timedDueLabelsMatchDesktop() {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC")!
        let en = Locale(identifier: "en_US")
        let noon = calendar.date(from: DateComponents(year: 2026, month: 12, day: 5, hour: 12))!
        func label(_ due: CalendarDay, _ hour: Int, _ minute: Int = 0, now: Date = noon) -> DueLabel {
            plain(
                dueLabel(
                    for: Due(day: due, time: ClockTime(hour: hour, minute: minute)), now: now,
                    calendar: calendar, locale: en))
        }
        #expect(label(day(2026, 12, 5), 13) == DueLabel(text: "1 PM", urgency: .today))
        #expect(label(day(2026, 12, 5), 13, 30) == DueLabel(text: "1:30 PM", urgency: .today))
        #expect(label(day(2026, 12, 6), 9) == DueLabel(text: "Tomorrow 9 AM", urgency: .later))
        #expect(label(day(2026, 12, 8), 13) == DueLabel(text: "Tue 1 PM", urgency: .later))
        #expect(label(day(2026, 12, 18), 0) == DueLabel(text: "Dec 18 12 AM", urgency: .later))
        #expect(label(day(2026, 12, 3), 13) == DueLabel(text: "Overdue · Dec 3 1 PM", urgency: .overdue))
        // Overdue once the time passes, not at midnight.
        let at = { (h: Int, m: Int) in calendar.date(from: DateComponents(year: 2026, month: 12, day: 5, hour: h, minute: m))! }
        #expect(label(day(2026, 12, 5), 13, now: at(13, 0)).urgency == .today)
        #expect(label(day(2026, 12, 5), 13, now: at(13, 1)) == DueLabel(text: "Overdue · 1 PM", urgency: .overdue))
    }

    @Test func sortsLikeDesktop() {
        let tasks = [
            item("z undated"), item("b later", due: day(2026, 12, 20)),
            item("a done", due: day(2026, 12, 1), done: true),
            item("a undated"), item("c sooner", due: day(2026, 12, 3)),
            item("a same day", due: day(2026, 12, 20)),
        ]
        #expect(
            displayOrder(tasks).map(\.title)
                == ["c sooner", "a same day", "b later", "a undated", "z undated", "a done"])
    }

    @Test func orphansLandInInbox() {
        let live = UUID()
        #expect(home(of: live, liveLists: [live]) == live)
        #expect(home(of: UUID(), liveLists: [live]) == TodoStore.inbox)
        #expect(home(of: TodoStore.inbox, liveLists: [live]) == TodoStore.inbox)
    }

    @Test func dueLabelsMatchDesktop() {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC")!
        let en = Locale(identifier: "en_US")
        // A Saturday, late enough that a date-only task due today is still not overdue.
        let now = calendar.date(from: DateComponents(year: 2026, month: 12, day: 5, hour: 23, minute: 59))!
        func label(_ due: CalendarDay) -> DueLabel {
            dueLabel(for: Due(day: due), now: now, calendar: calendar, locale: en)
        }
        #expect(label(day(2026, 12, 5)) == DueLabel(text: "Today", urgency: .today))
        #expect(label(day(2026, 12, 6)) == DueLabel(text: "Tomorrow", urgency: .later))
        #expect(label(day(2026, 12, 8)) == DueLabel(text: "Tue", urgency: .later))
        #expect(label(day(2026, 12, 11)) == DueLabel(text: "Fri", urgency: .later))
        #expect(label(day(2026, 12, 12)) == DueLabel(text: "Dec 12", urgency: .later))
        #expect(label(day(2026, 12, 3)) == DueLabel(text: "Overdue · Dec 3", urgency: .overdue))
        #expect(label(day(2027, 1, 9)) == DueLabel(text: "Jan 9, 2027", urgency: .later))
    }

    @Test func calendarDayArithmetic() {
        let calendar = Calendar.gregorianUTC
        #expect(day(2026, 12, 30).adding(days: 7, in: calendar) == day(2027, 1, 6))
        #expect(day(2026, 12, 5).days(until: day(2027, 1, 1), in: calendar) == 27)
    }
}
