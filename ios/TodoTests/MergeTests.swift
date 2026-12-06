import Foundation
import Testing

@testable import Todo

private let t0 = Timestamp(nanosSinceEpoch: 1_796_511_403_000_000_000)

private func task(
    _ title: String = "a", listID: WireID = .inbox, notes: String = "", due: CalendarDay? = nil,
    priority: Priority = .none, done: Bool = false, at: Timestamp = t0, deleted: Bool = false
) -> WireTask {
    WireTask(
        id: WireID(UUID(uuidString: "00000000-0000-4000-8000-000000000001")!), listID: listID,
        title: title, notes: notes, due: due, priority: priority, done: done, updatedAt: at,
        deleted: deleted)
}

@Suite struct MergeTests {
    @Test func newerWriteWinsInEitherOrder() {
        var newer = task("new")
        newer.updatedAt = Timestamp(nanosSinceEpoch: t0.nanosSinceEpoch + 1)
        let old = task("old")
        #expect(old.merged(with: newer).title == "new")
        #expect(newer.merged(with: old).title == "new")
    }

    @Test func eachFieldBreaksTiesInTheRustOrder() {
        let day = CalendarDay(year: 2026, month: 12, day: 24)
        let other = WireID(UUID(uuidString: "ffffffff-0000-4000-8000-000000000000")!)
        // Each pair differs only in the named field; the second must win. Order: deleted, done,
        // priority, title, notes, due, list_id.
        let pairs: [(String, WireTask, WireTask)] = [
            ("deleted", task(), task(deleted: true)),
            ("done", task(), task(done: true)),
            ("priority", task(priority: .low), task(priority: .high)),
            ("title", task("a"), task("b")),
            ("notes", task(notes: "a"), task(notes: "b")),
            ("due", task(), task(due: day)),
            ("list", task(), task(listID: other)),
        ]
        for (name, lower, higher) in pairs {
            #expect(lower.merged(with: higher) == higher, "\(name)")
            #expect(higher.merged(with: lower) == higher, "\(name)")
        }
    }

    @Test func earlierFieldOutranksLaterOne() {
        // A tombstone beats a done task even though the other has a "bigger" title.
        let tomb = task("a", deleted: true)
        let finished = task("zzz", done: true)
        #expect(tomb.merged(with: finished) == tomb)
    }

    @Test func stringsCompareByUTF8BytesNotUnicodeOrder() {
        // U+FF5E is 3 bytes starting 0xEF; U+1F600 is 4 bytes starting 0xF0. UTF-16 order
        // would put the emoji first, bytes put it last.
        let bmp = task("\u{FF5E}")
        let emoji = task("\u{1F600}")
        #expect(bmp.merged(with: emoji) == emoji)
        #expect(emoji.merged(with: bmp) == emoji)
        // Uppercase sorts before lowercase in bytes.
        #expect(task("B").merged(with: task("a")) == task("a"))
    }

    @Test func mergeIsCommutativeAndIdempotent() {
        let day = CalendarDay(year: 2026, month: 1, day: 2)
        let samples = [
            task("a"), task("b"), task("a", done: true), task("a", priority: .high),
            task("a", due: day), task("a", deleted: true), task("é"), task("e"),
            task("a", at: Timestamp(nanosSinceEpoch: t0.nanosSinceEpoch + 1)),
        ]
        for a in samples {
            #expect(a.merged(with: a) == a)
            for b in samples {
                #expect(a.merged(with: b) == b.merged(with: a))
                for c in samples {
                    #expect(a.merged(with: b).merged(with: c) == a.merged(with: b.merged(with: c)))
                }
            }
        }
    }

    @Test func listMergeOrder() {
        let id = WireID()
        func list(_ name: String, deleted: Bool = false, at: Timestamp = t0) -> WireList {
            WireList(id: id, name: name, updatedAt: at, deleted: deleted)
        }
        #expect(list("a").merged(with: list("b")) == list("b"))
        #expect(list("b").merged(with: list("a")) == list("b"))
        #expect(list("z").merged(with: list("a", deleted: true)) == list("a", deleted: true))
        let later = list("a", at: Timestamp(nanosSinceEpoch: t0.nanosSinceEpoch + 1))
        #expect(list("z").merged(with: later) == later)
    }

    @Test func idsOrderByLowercaseText() {
        let a = WireID(UUID(uuidString: "0A000000-0000-4000-8000-000000000000")!)
        let b = WireID(UUID(uuidString: "0b000000-0000-4000-8000-000000000000")!)
        #expect(a < b)
    }
}
