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
