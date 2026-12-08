import Foundation
import SwiftData
import Testing

@testable import Todo

@MainActor
@Suite struct TodayTests {
    let today = CalendarDay(year: 2026, month: 12, day: 8)

    @Test func includesTasksFromEveryListIncludingInboxAndMissingLists() throws {
        let store = try makeStore()
        let list = try #require(store.addList(name: "Home"))
        let orphan = UUID()
        _ = store.addTask(title: "inbox", in: TodoStore.inbox, due: today)
        _ = store.addTask(title: "home", in: list.id, due: today)
        _ = store.addTask(title: "orphan", in: orphan, due: CalendarDay(year: 2026, month: 12, day: 1))
        let tasks = try store.context.fetch(FetchDescriptor<TaskItem>())
        #expect(dueNow(tasks, today: today).map(\.title) == ["orphan", "home", "inbox"])
    }

    @Test func countMatchesWhatTheViewShows() throws {
        let store = try makeStore()
        _ = store.addTask(title: "a", in: TodoStore.inbox, due: today)
        _ = store.addTask(title: "b", in: TodoStore.inbox, due: CalendarDay(year: 2026, month: 12, day: 9))
        _ = store.addTask(title: "c", in: TodoStore.inbox)
        let done = try #require(store.addTask(title: "d", in: TodoStore.inbox, due: today))
        store.setDone(done, true)
        let gone = try #require(store.addTask(title: "e", in: TodoStore.inbox, due: today))
        store.delete(gone)
        let tasks = try store.context.fetch(FetchDescriptor<TaskItem>())
        #expect(dueNow(tasks, today: today).map(\.title) == ["a"])
    }

    @Test func tasksAddedInTodayLandInInboxDueToday() throws {
        let store = try makeStore()
        let task = try #require(store.addTask(title: "call", in: ListRef.today.id, due: today))
        #expect(task.listID == TodoStore.inbox)
        #expect(task.due == today)
        let tasks = try store.context.fetch(FetchDescriptor<TaskItem>())
        #expect(dueNow(tasks, today: today).map(\.title) == ["call"])
    }

    @Test func dayRollingOverMovesTomorrowsTaskIntoToday() throws {
        let store = try makeStore()
        let tomorrow = CalendarDay(year: 2026, month: 12, day: 9)
        _ = store.addTask(title: "soon", in: TodoStore.inbox, due: tomorrow)
        let tasks = try store.context.fetch(FetchDescriptor<TaskItem>())
        #expect(dueNow(tasks, today: today).isEmpty)
        #expect(dueNow(tasks, today: tomorrow).map(\.title) == ["soon"])
    }
}
