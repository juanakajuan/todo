import Foundation
import Observation
import SwiftData

/// Every local read and write of tasks and lists. Edits are saved immediately with a fresh
/// `updated_at`; deletes are tombstones, so they sync.
@MainActor
@Observable
final class TodoStore {
    /// Held so the context never outlives its container.
    private let container: ModelContainer
    var context: ModelContext { container.mainContext }
    /// Called after each local edit (not after a sync merge) so the sync service can schedule a push.
    var didEdit: () -> Void = {}
    /// Called after every save, local edit or sync merge, so derived state (widget, reminders) follows.
    var didChange: () -> Void = {}
    private let now: () -> Date

    init(container: ModelContainer, now: @escaping () -> Date = Date.init) {
        self.container = container
        self.now = now
    }

    nonisolated static let inbox = WireID.inbox.uuid

    // MARK: Sync

    func snapshot() throws -> Snapshot {
        Snapshot(
            tasks: try context.fetch(FetchDescriptor<TaskItem>()).map(\.wire),
            lists: try context.fetch(FetchDescriptor<TaskList>()).map(\.wire))
    }

    /// Keeps the winner of each pair under the shared merge order. Idempotent.
    func merge(_ remote: Snapshot) throws {
        var changed = false
        let tasks = Dictionary(
            uniqueKeysWithValues: try context.fetch(FetchDescriptor<TaskItem>()).map { ($0.id, $0) })
        for incoming in remote.tasks {
            if let local = tasks[incoming.id.uuid] {
                let winner = local.wire.merged(with: incoming)
                if winner != local.wire {
                    local.apply(winner)
                    changed = true
                }
            } else {
                context.insert(TaskItem(wire: incoming))
                changed = true
            }
        }
        let lists = Dictionary(
            uniqueKeysWithValues: try context.fetch(FetchDescriptor<TaskList>()).map { ($0.id, $0) })
        for incoming in remote.lists {
            if let local = lists[incoming.id.uuid] {
                let winner = local.wire.merged(with: incoming)
                if winner != local.wire {
                    local.apply(winner)
                    changed = true
                }
            } else {
                context.insert(TaskList(wire: incoming))
                changed = true
            }
        }
        try context.save()
        if changed { didChange() }
    }

    /// Drops the context's cached objects so the next fetch reads the file again. The widget's
    /// intent writes the store from another process, and this context never hears about that.
    func reloadFromDisk() {
        context.rollback()
        didChange()
    }

    // MARK: Edits

    private var stamp: Timestamp { Timestamp(now()) }

    private func commit() {
        do { try context.save() } catch { assertionFailure("save failed: \(error)") }
        didChange()
        didEdit()
    }

    @discardableResult
    func addTask(title: String, in listID: UUID, due: CalendarDay? = nil) -> TaskItem? {
        let title = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !title.isEmpty else { return nil }
        let task = TaskItem(
            wire: WireTask(
                id: WireID(), listID: WireID(listID), title: title, notes: "", due: due,
                priority: .none, done: false, updatedAt: stamp, deleted: false))
        context.insert(task)
        commit()
        return task
    }

    func setDone(_ task: TaskItem, _ done: Bool) {
        task.setDone(done, at: stamp)
        commit()
    }

    func setDue(_ task: TaskItem, _ due: Due?) {
        guard due != task.dueAt else { return }
        task.dueAt = due
        touch(task)
    }

    func setRepeat(_ task: TaskItem, _ recurrence: Repeat?) {
        guard task.dueAt != nil, recurrence != task.recurrence else { return }
        task.recurrence = recurrence
        touch(task)
    }

    func update(
        _ task: TaskItem, title: String, notes: String, due: Due?, recurrence: Repeat?,
        priority: Priority
    ) {
        let title = title.trimmingCharacters(in: .whitespacesAndNewlines)
        let recurrence = due == nil ? nil : recurrence
        guard !title.isEmpty else { return }
        guard title != task.title || notes != task.notes || due != task.dueAt
            || recurrence != task.recurrence || priority != task.priority
        else { return }
        task.title = title
        task.notes = notes
        task.dueAt = due
        task.recurrence = recurrence
        task.priority = priority
        touch(task)
    }

    func delete(_ task: TaskItem) {
        delete([task])
    }

    /// Tombstones the tasks in one save, so they sync as one edit.
    func delete(_ tasks: [TaskItem]) {
        guard !tasks.isEmpty else { return }
        let at = stamp
        for task in tasks {
            task.deleted = true
            task.updatedAt = at
        }
        commit()
    }

    private func touch(_ task: TaskItem) {
        task.updatedAt = stamp
        commit()
    }

    @discardableResult
    func addList(name: String) -> TaskList? {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return nil }
        let list = TaskList(
            wire: WireList(id: WireID(), name: name, updatedAt: stamp, deleted: false))
        context.insert(list)
        commit()
        return list
    }

    func edit(_ list: TaskList, name: String, emoji: String?, color: ListColor?) {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        let emoji = emoji.flatMap(normalizedEmoji)
        guard !name.isEmpty,
            name != list.name || emoji != list.emoji || color != list.color
        else { return }
        list.name = name
        list.emoji = emoji
        list.color = color
        list.updatedAt = stamp
        commit()
    }

    /// Deletes the list and, in the same save, every live task in it.
    func delete(_ list: TaskList) {
        let id = list.id
        let tasks = ((try? context.fetch(FetchDescriptor<TaskItem>())) ?? []).filter { $0.listID == id }
        let at = stamp
        for task in tasks where !task.deleted {
            task.deleted = true
            task.updatedAt = at
        }
        list.deleted = true
        list.updatedAt = at
        commit()
    }
}
