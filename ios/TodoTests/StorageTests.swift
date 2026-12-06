import Foundation
import SwiftData
import Testing

@testable import Todo

func taskItem(
    _ title: String, due: CalendarDay?, done: Bool = false, deleted: Bool = false,
    id: UUID = UUID()
) -> TaskItem {
    TaskItem(
        wire: WireTask(
            id: WireID(id), listID: WireID.inbox, title: title, notes: "", due: due,
            priority: .none, done: done, updatedAt: Timestamp(nanosSinceEpoch: 1), deleted: deleted))
}

@Suite struct StorageTests {
    @Test func migratesTheLegacyStoreOnceAndNeverOverwrites() throws {
        let dir = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: dir) }
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let legacy = dir.appending(path: "default.store")
        let group = dir.appending(path: "group/Library/todo.store")
        try Data("old".utf8).write(to: legacy)
        try Data("old-wal".utf8).write(to: URL(filePath: legacy.path + "-wal"))

        try Storage.migrateLegacyStore(from: legacy, to: group)
        #expect(try String(contentsOf: group, encoding: .utf8) == "old")
        #expect(try String(contentsOf: URL(filePath: group.path + "-wal"), encoding: .utf8) == "old-wal")

        try Data("new".utf8).write(to: group)
        try Storage.migrateLegacyStore(from: legacy, to: group)
        #expect(try String(contentsOf: group, encoding: .utf8) == "new")
    }

    @Test func missingLegacyStoreIsANoOp() throws {
        let dir = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        let group = dir.appending(path: "todo.store")
        try Storage.migrateLegacyStore(from: dir.appending(path: "none"), to: group)
        #expect(!FileManager.default.fileExists(atPath: group.path))
    }

    @Test func dueNowKeepsLiveUndoneTasksDueTodayOrEarlierInDisplayOrder() {
        let today = CalendarDay(year: 2026, month: 12, day: 5)
        let tasks = [
            taskItem("later", due: CalendarDay(year: 2026, month: 12, day: 6)),
            taskItem("today b", due: today),
            taskItem("overdue", due: CalendarDay(year: 2026, month: 12, day: 1)),
            taskItem("today a", due: today),
            taskItem("done", due: today, done: true),
            taskItem("gone", due: today, deleted: true),
            taskItem("undated", due: nil),
        ]
        #expect(dueNow(tasks, today: today).map(\.title) == ["overdue", "today a", "today b"])
    }
}
