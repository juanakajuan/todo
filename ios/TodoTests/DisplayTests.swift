import Foundation
import SwiftData
import Testing

@testable import Todo

@MainActor
@Suite struct DisplayTests {
    let today = CalendarDay(year: 2026, month: 12, day: 10)

    private func day(_ d: Int) -> CalendarDay { CalendarDay(year: 2026, month: 12, day: d) }

    private func titles(_ sections: [TaskSection]) -> [[String]] {
        sections.map { $0.tasks.map(\.title) }
    }

    private func all(_ store: TodoStore) throws -> [TaskItem] {
        try store.context.fetch(FetchDescriptor<TaskItem>())
    }

    private func inbox(
        _ store: TodoStore, _ options: DisplayOptions, lists: [TaskList] = []
    ) throws -> [TaskSection] {
        arrange(try all(store), ref: .inbox, lists: lists, options: options, today: today)
    }

    @Test func theDefaultIsTheOldOrder() throws {
        let store = try makeStore()
        let done = try #require(store.addTask(title: "done", in: TodoStore.inbox, due: day(1)))
        store.setDone(done, true)
        store.addTask(title: "undated", in: TodoStore.inbox)
        store.addTask(title: "c later", in: TodoStore.inbox, due: day(20))
        store.addTask(title: "a today", in: TodoStore.inbox, due: today)
        let sections = try inbox(store, DisplayOptions(defaultFor: .inbox))
        #expect(titles(sections) == [["a today", "c later", "undated", "done"]])
        #expect(sections[0].heading == nil)
        #expect(sections[0].tasks.map(\.title) == displayOrder(try all(store)).map(\.title))
    }

    @Test func eachSortOrdersByItsOwnKey() throws {
        var clock = Date(timeIntervalSince1970: 1_800_000_000)
        let store = try makeStore(now: { clock })
        let zebra = try #require(store.addTask(title: "Zebra", in: TodoStore.inbox, due: day(12)))
        store.setDone(zebra, true)
        zebra.createdAt = nil
        clock += 1
        store.addTask(title: "apple", in: TodoStore.inbox)
        clock += 1
        store.addTask(title: "Mango", in: TodoStore.inbox, due: day(11))
        func order(_ sort: DisplaySort) throws -> [[String]] {
            titles(try inbox(store, DisplayOptions(sort: sort, group: .none, showCompleted: true)))
        }
        #expect(try order(.smart) == [["Mango", "apple", "Zebra"]])
        #expect(try order(.due) == [["Mango", "Zebra", "apple"]])
        #expect(try order(.title) == [["apple", "Mango", "Zebra"]])
        #expect(try order(.added) == [["Zebra", "apple", "Mango"]])
    }

    @Test func hidingCompletedDropsDoneTasksFromAList() throws {
        let store = try makeStore()
        store.addTask(title: "open", in: TodoStore.inbox)
        store.setDone(try #require(store.addTask(title: "done", in: TodoStore.inbox)), true)
        let options = DisplayOptions(sort: .smart, group: .none, showCompleted: false)
        #expect(titles(try inbox(store, options)) == [["open"]])
    }

    @Test func groupingByDueBucketsByDateAndPutsDoneTasksLast() throws {
        let store = try makeStore()
        store.setDone(try #require(store.addTask(title: "done", in: TodoStore.inbox, due: day(1))), true)
        store.addTask(title: "none", in: TodoStore.inbox)
        store.addTask(title: "later", in: TodoStore.inbox, due: day(20))
        store.addTask(title: "tomorrow", in: TodoStore.inbox, due: day(11))
        store.addTask(title: "today", in: TodoStore.inbox, due: today)
        store.addTask(title: "late", in: TodoStore.inbox, due: day(2))
        let sections = try inbox(store, DisplayOptions(sort: .title, group: .due, showCompleted: true))
        #expect(
            sections.map(\.heading)
                == [.overdue, .today, .tomorrow, .later, .noDate, .completed].map { .due($0) })
        #expect(titles(sections) == [["late"], ["today"], ["tomorrow"], ["later"], ["none"], ["done"]])
    }

    @Test func todayGroupsByListInNameOrderWithInboxFirst() throws {
        let store = try makeStore()
        let b = try #require(store.addList(name: "B"))
        let a = try #require(store.addList(name: "A"))
        store.addTask(title: "b2", in: b.id, due: today)
        store.addTask(title: "a1", in: a.id, due: today)
        store.addTask(title: "orphan", in: UUID(), due: today)
        store.addTask(title: "b1", in: b.id, due: today)
        store.addTask(title: "later", in: TodoStore.inbox, due: day(11))
        let lists = displayOrder(try store.context.fetch(FetchDescriptor<TaskList>()))
        let sections = arrange(
            try all(store), ref: .today, lists: lists,
            options: DisplayOptions(sort: .title, group: .list, showCompleted: false), today: today)
        #expect(sections.map(\.heading) == [.list(TodoStore.inbox), .list(a.id), .list(b.id)])
        #expect(titles(sections) == [["orphan"], ["a1"], ["b1", "b2"]])
    }

    @Test func todayShowsCompletedTasksOnlyWhenAskedAndOnlyThoseDoneToday() throws {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC")!
        var clock = day(9).date(in: calendar)! + 12 * 3600
        let store = try makeStore(now: { clock })
        let before = try #require(store.addTask(title: "done before", in: TodoStore.inbox, due: day(3)))
        store.setDone(before, true)
        clock = today.date(in: calendar)! + 12 * 3600
        let doneToday = try #require(store.addTask(title: "done today", in: TodoStore.inbox, due: day(3)))
        store.setDone(doneToday, true)
        store.addTask(title: "open", in: TodoStore.inbox, due: day(3))
        func view(_ showCompleted: Bool) throws -> [[String]] {
            titles(
                arrange(
                    try all(store), ref: .today, lists: [],
                    options: DisplayOptions(sort: .smart, group: .none, showCompleted: showCompleted),
                    today: today, calendar: calendar))
        }
        #expect(try view(false) == [["open"]])
        #expect(try view(true) == [["open", "done today"]])
    }

    @Test func theStoredFormMatchesTheDesktopAndBadFieldsKeepTheDefault() {
        let options = DisplayOptions(sort: .added, group: .due, showCompleted: false)
        #expect(options.encoded == "sort=added;group=due;completed=0")
        #expect(DisplayOptions(decoding: options.encoded, for: .inbox) == options)
        #expect(
            DisplayOptions(decoding: "sort=bogus;group=due;completed=maybe", for: .today)
                == DisplayOptions(defaultFor: .today))
        #expect(DisplayOptions.key(for: .inbox) == "display:5f0c8a1e-2b7d-4c39-9e61-a3d417b0c5e2")
    }

    @Test func newTasksRecordWhenTheyWereMadeAndItSyncs() throws {
        let clock = Date(timeIntervalSince1970: 1_800_000_000)
        let store = try makeStore(now: { clock })
        let task = try #require(store.addTask(title: "t", in: TodoStore.inbox))
        #expect(task.createdAt == Timestamp(clock))
        #expect(try store.snapshot().tasks.first?.createdAt == Timestamp(clock))
    }
}
