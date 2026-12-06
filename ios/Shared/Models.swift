import Foundation
import SwiftData

@Model
final class TaskItem {
    @Attribute(.unique) var id: UUID
    var listID: UUID
    var title: String
    var notes: String
    /// `YYYY-MM-DD`; kept as text so SwiftData doesn't pull a time zone into a date-only value.
    var dueText: String?
    var priorityRaw: String
    var done: Bool
    var updatedAtNanos: Int64
    var deleted: Bool

    init(wire: WireTask) {
        id = wire.id.uuid
        listID = wire.listID.uuid
        title = wire.title
        notes = wire.notes
        dueText = wire.due?.text
        priorityRaw = wire.priority.rawValue
        done = wire.done
        updatedAtNanos = wire.updatedAt.nanosSinceEpoch
        deleted = wire.deleted
    }

    var due: CalendarDay? {
        get { dueText.flatMap(CalendarDay.init(text:)) }
        set { dueText = newValue?.text }
    }

    var priority: Priority {
        get { Priority(rawValue: priorityRaw) ?? .none }
        set { priorityRaw = newValue.rawValue }
    }

    var updatedAt: Timestamp {
        get { Timestamp(nanosSinceEpoch: updatedAtNanos) }
        set { updatedAtNanos = newValue.nanosSinceEpoch }
    }

    var wire: WireTask {
        WireTask(
            id: WireID(id), listID: WireID(listID), title: title, notes: notes, due: due,
            priority: priority, done: done, updatedAt: updatedAt, deleted: deleted)
    }

    /// The one way a task becomes done or undone: the app's `TodoStore` and the widget's intent
    /// both come through here, so `updated_at` is always stamped with the change.
    func setDone(_ done: Bool, at stamp: Timestamp) {
        self.done = done
        updatedAt = stamp
    }

    /// Marks the live task `id` done and saves. Returns nil when it is gone, deleted or already done.
    @discardableResult
    static func complete(id: UUID, in context: ModelContext, at stamp: Timestamp) throws -> TaskItem? {
        var descriptor = FetchDescriptor<TaskItem>(predicate: #Predicate { $0.id == id })
        descriptor.fetchLimit = 1
        guard let task = try context.fetch(descriptor).first, !task.deleted, !task.done else {
            return nil
        }
        task.setDone(true, at: stamp)
        try context.save()
        return task
    }

    func apply(_ wire: WireTask) {
        listID = wire.listID.uuid
        title = wire.title
        notes = wire.notes
        due = wire.due
        priority = wire.priority
        done = wire.done
        updatedAt = wire.updatedAt
        deleted = wire.deleted
    }
}

@Model
final class TaskList {
    @Attribute(.unique) var id: UUID
    var name: String
    var updatedAtNanos: Int64
    var deleted: Bool

    init(wire: WireList) {
        id = wire.id.uuid
        name = wire.name
        updatedAtNanos = wire.updatedAt.nanosSinceEpoch
        deleted = wire.deleted
    }

    var updatedAt: Timestamp {
        get { Timestamp(nanosSinceEpoch: updatedAtNanos) }
        set { updatedAtNanos = newValue.nanosSinceEpoch }
    }

    var wire: WireList {
        WireList(id: WireID(id), name: name, updatedAt: updatedAt, deleted: deleted)
    }

    func apply(_ wire: WireList) {
        name = wire.name
        updatedAt = wire.updatedAt
        deleted = wire.deleted
    }
}
