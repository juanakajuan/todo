import Foundation

/// The same total order as `Task::tiebreak_key` / `List::tiebreak_key` in `todo-core`. Every
/// replica must pick the same winner for the same pair, so this must stay in step with Rust:
/// strings by UTF-8 bytes, `false < true`, `nil < some`.

private enum Order {
    static func compare<T: Comparable>(_ a: T, _ b: T) -> Int {
        a < b ? -1 : (a == b ? 0 : 1)
    }

    static func compare(_ a: String, _ b: String) -> Int {
        if a.utf8.elementsEqual(b.utf8) { return 0 }
        return a.utf8.lexicographicallyPrecedes(b.utf8) ? -1 : 1
    }

    static func compare(_ a: String?, _ b: String?) -> Int {
        switch (a, b) {
        case (nil, nil): return 0
        case (nil, _): return -1
        case (_, nil): return 1
        case let (a?, b?): return compare(a, b)
        }
    }

    static func compare(_ a: Bool, _ b: Bool) -> Int {
        compare(a ? 1 : 0, b ? 1 : 0)
    }

    static func compare<T: Comparable>(_ a: T?, _ b: T?) -> Int {
        switch (a, b) {
        case (nil, nil): return 0
        case (nil, _): return -1
        case (_, nil): return 1
        case let (a?, b?): return compare(a, b)
        }
    }

    static func compare(_ a: [String], _ b: [String]) -> Int {
        for (x, y) in zip(a, b) {
            let r = compare(x, y)
            if r != 0 { return r }
        }
        return compare(a.count, b.count)
    }

    /// The first non-zero comparison, or 0.
    static func first(_ steps: [() -> Int]) -> Int {
        for step in steps {
            let result = step()
            if result != 0 { return result }
        }
        return 0
    }
}

extension WireTask {
    /// Negative when `self` sorts before `other`.
    func tiebreak(against other: WireTask) -> Int {
        Order.first([
            { Order.compare(updatedAt, other.updatedAt) },
            { Order.compare(deleted, other.deleted) },
            { Order.compare(done, other.done) },
            { Order.compare(priority, other.priority) },
            { Order.compare(title, other.title) },
            { Order.compare(notes, other.notes) },
            { Order.compare(due, other.due) },
            { Order.compare(listID, other.listID) },
            { Order.compare(dueTime, other.dueTime) },
            { Order.compare(recurrence?.text, other.recurrence?.text) },
            { Order.compare(createdAt, other.createdAt) },
            { Order.compare(labels, other.labels) },
        ])
    }

    /// Last write wins; ties fall to the total order so `merged(a, b) == merged(b, a)`.
    func merged(with other: WireTask) -> WireTask {
        tiebreak(against: other) >= 0 ? self : other
    }
}

extension WireList {
    func tiebreak(against other: WireList) -> Int {
        Order.first([
            { Order.compare(updatedAt, other.updatedAt) },
            { Order.compare(deleted, other.deleted) },
            { Order.compare(name, other.name) },
            { Order.compare(emoji, other.emoji) },
            { Order.compare(color?.rawValue, other.color?.rawValue) },
            { Order.compare(parentID, other.parentID) },
            { Order.compare(favorite, other.favorite) },
            { Order.compare(order, other.order) },
        ])
    }

    func merged(with other: WireList) -> WireList {
        tiebreak(against: other) >= 0 ? self : other
    }
}
