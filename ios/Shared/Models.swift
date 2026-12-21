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
    /// `HH:MM:SS`, only meaningful with `dueText`. Read both through `dueAt`.
    var dueTimeText: String?
    var repeatText: String?
    var priorityRaw: String
    var done: Bool
    var updatedAtNanos: Int64
    var deleted: Bool
    /// Nil for tasks made before the field existed. Read it through `createdAt`.
    var createdAtNanos: Int64?
    /// Newline-separated tags, nil when empty so older SwiftData rows migrate cleanly.
    var labelsText: String?

    init(wire: WireTask) {
        id = wire.id.uuid
        listID = wire.listID.uuid
        title = wire.title
        notes = wire.notes
        dueText = wire.due?.text
        dueTimeText = wire.dueTime?.text
        repeatText = wire.recurrence?.text
        priorityRaw = wire.priority.rawValue
        done = wire.done
        updatedAtNanos = wire.updatedAt.nanosSinceEpoch
        deleted = wire.deleted
        createdAtNanos = wire.createdAt?.nanosSinceEpoch
        labelsText = wire.labels.isEmpty ? nil : wire.labels.joined(separator: "\n")
    }

    var due: CalendarDay? {
        dueText.flatMap(CalendarDay.init(text:))
    }

    var dueTime: ClockTime? {
        dueTimeText.flatMap(ClockTime.init(text:))
    }

    /// Sets both fields, so a time never outlives its date.
    var dueAt: Due? {
        get { due.map { Due(day: $0, time: dueTime) } }
        set {
            dueText = newValue?.day.text
            dueTimeText = newValue?.time?.text
            if newValue == nil { repeatText = nil }
        }
    }

    var recurrence: Repeat? {
        get { due == nil ? nil : repeatText.flatMap(Repeat.init(text:)) }
        set { repeatText = due == nil ? nil : newValue?.text }
    }

    var priority: Priority {
        get { Priority(rawValue: priorityRaw) ?? .none }
        set { priorityRaw = newValue.rawValue }
    }

    var updatedAt: Timestamp {
        get { Timestamp(nanosSinceEpoch: updatedAtNanos) }
        set { updatedAtNanos = newValue.nanosSinceEpoch }
    }

    var createdAt: Timestamp? {
        get { createdAtNanos.map(Timestamp.init(nanosSinceEpoch:)) }
        set { createdAtNanos = newValue?.nanosSinceEpoch }
    }

    var labels: [String] {
        get { labelsText?.split(separator: "\n").map(String.init) ?? [] }
        set { labelsText = newValue.isEmpty ? nil : newValue.joined(separator: "\n") }
    }

    var wire: WireTask {
        WireTask(
            id: WireID(id), listID: WireID(listID), title: title, notes: notes, due: due,
            dueTime: dueTime, priority: priority, done: done, updatedAt: updatedAt, deleted: deleted,
            recurrence: recurrence, labels: labels, createdAt: createdAt)
    }

    /// The one way a task becomes done or undone: the app's `TodoStore` and the widget's intent
    /// both come through here, so `updated_at` is always stamped with the change.
    func setDone(_ done: Bool, at stamp: Timestamp) {
        if done, let recurrence, let due {
            dueText = recurrence.next(after: max(due, CalendarDay(stamp.date))).text
        } else {
            self.done = done
        }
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
        dueText = wire.due?.text
        dueTimeText = wire.dueTime?.text
        repeatText = wire.recurrence?.text
        priority = wire.priority
        done = wire.done
        updatedAt = wire.updatedAt
        deleted = wire.deleted
        createdAt = wire.createdAt
        labels = wire.labels
    }
}

@Model
final class TaskList {
    @Attribute(.unique) var id: UUID
    var name: String
    var updatedAtNanos: Int64
    var deleted: Bool
    var emoji: String?
    /// `ListColor.rawValue`; read and write it through `color`.
    var colorName: String?
    var parentID: UUID?
    var favorite: Bool = false
    var order: Int32 = 0

    init(wire: WireList) {
        id = wire.id.uuid
        name = wire.name
        updatedAtNanos = wire.updatedAt.nanosSinceEpoch
        deleted = wire.deleted
        emoji = wire.emoji
        colorName = wire.color?.rawValue
        parentID = wire.parentID?.uuid
        favorite = wire.favorite
        order = wire.order
    }

    var color: ListColor? {
        get { colorName.flatMap(ListColor.init(rawValue:)) }
        set { colorName = newValue?.rawValue }
    }

    /// The name with its emoji in front, as every list label shows it.
    var title: String { listTitle(name: name, emoji: emoji) }

    var updatedAt: Timestamp {
        get { Timestamp(nanosSinceEpoch: updatedAtNanos) }
        set { updatedAtNanos = newValue.nanosSinceEpoch }
    }

    var wire: WireList {
        WireList(
            id: WireID(id), name: name, updatedAt: updatedAt, deleted: deleted,
            emoji: emoji, color: color, parentID: parentID.map(WireID.init), favorite: favorite,
            order: order)
    }

    func apply(_ wire: WireList) {
        name = wire.name
        updatedAt = wire.updatedAt
        deleted = wire.deleted
        emoji = wire.emoji
        color = wire.color
        parentID = wire.parentID?.uuid
        favorite = wire.favorite
        order = wire.order
    }
}
