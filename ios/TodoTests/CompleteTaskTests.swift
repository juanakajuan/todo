import Foundation
import SwiftData
import Testing

@testable import Todo

@MainActor
@Suite struct CompleteTaskTests {
    @Test func completingStampsUpdatedAtLikeAStoreEdit() throws {
        var clock = Date(timeIntervalSince1970: 1_800_000_000)
        let store = try makeStore(now: { clock })
        let task = try #require(store.addTask(title: "rent", in: TodoStore.inbox))
        let created = task.updatedAt
        clock += 60
        let stamp = Timestamp(clock)

        let done = try TaskItem.complete(id: task.id, in: store.context, at: stamp)

        #expect(done?.id == task.id)
        #expect(task.done && task.updatedAt == stamp && task.updatedAt > created)
        let sent = try #require(store.snapshot().tasks.first)
        #expect(sent.done && sent.updatedAt == stamp)
    }

    @Test func completingSkipsMissingDeletedAndDoneTasks() throws {
        let store = try makeStore()
        let gone = try #require(store.addTask(title: "gone", in: TodoStore.inbox))
        store.delete(gone)
        let finished = try #require(store.addTask(title: "finished", in: TodoStore.inbox))
        store.setDone(finished, true)
        let before = finished.updatedAt
        let stamp = Timestamp(.now.addingTimeInterval(60))

        #expect(try TaskItem.complete(id: UUID(), in: store.context, at: stamp) == nil)
        #expect(try TaskItem.complete(id: gone.id, in: store.context, at: stamp) == nil)
        #expect(try TaskItem.complete(id: finished.id, in: store.context, at: stamp) == nil)
        #expect(finished.updatedAt == before)
    }

    @Test func reminderPrefixMatchesPlannedTaskReminders() throws {
        let id = UUID()
        let due = try #require(CalendarDay(text: "2026-12-06"))
        let now = Date(timeIntervalSince1970: 1_800_000_000)
        let plan = ReminderPlanner.plan(
            tasks: [DueTask(id: id, title: "t", listName: "Inbox", due: Due(day: due))], now: now, ledger: [:])
        #expect(!plan.reminders.isEmpty)
        #expect(plan.reminders.allSatisfy { $0.id.hasPrefix(ReminderID.taskPrefix(id)) })
    }
}
