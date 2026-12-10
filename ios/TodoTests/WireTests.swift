import Foundation
import Testing

@testable import Todo

private final class BundleToken {}

func fixtureData(_ name: String) throws -> Data {
    let url = try #require(Bundle(for: BundleToken.self).url(forResource: name, withExtension: "json"))
    return try Data(contentsOf: url)
}

@Suite struct WireListTests {
    private let id = WireID()
    private let at = Timestamp(nanosSinceEpoch: 1)

    @Test func rowsWithoutEmojiOrColourDecodeToNil() throws {
        let json = """
            {"id":"\(id.text)","name":"Home","updated_at":"2026-12-05T22:00:00Z","deleted":false}
            """
        let list = try JSONDecoder().decode(WireList.self, from: Data(json.utf8))
        #expect(list.emoji == nil && list.color == nil)
    }

    @Test func emojiAndColourRoundTripByWireName() throws {
        let list = WireList(
            id: id, name: "Home", updatedAt: at, deleted: false, emoji: "🧺", color: .purple)
        let data = try JSONEncoder().encode(list)
        let object = try #require(try JSONSerialization.jsonObject(with: data) as? [String: Any])
        #expect(object["color"] as? String == "purple")
        #expect(try JSONDecoder().decode(WireList.self, from: data) == list)
    }

    @Test func serverFixtureStillParses() throws {
        let snapshot = try JSONDecoder().decode(Snapshot.self, from: fixtureData("server_snapshot"))
        #expect(!snapshot.lists.isEmpty)
    }
}

@Suite struct TimestampTests {
    @Test func parsesNineDigitsMicrosAndNone() throws {
        let nine = try #require(Timestamp(rfc3339: "2026-12-05T22:56:43.471227307Z"))
        let none = try #require(Timestamp(rfc3339: "2026-12-05T22:53:45Z"))
        let three = try #require(Timestamp(rfc3339: "2026-12-05T22:53:45.500Z"))
        #expect(nine.nanosSinceEpoch == 1_796_511_403_471_227_307)
        #expect(none.nanosSinceEpoch == 1_796_511_225_000_000_000)
        #expect(three.nanosSinceEpoch == none.nanosSinceEpoch + 500_000_000)
    }

    @Test func honoursOffsetsAndRejectsGarbage() throws {
        let utc = try #require(Timestamp(rfc3339: "2026-12-05T22:00:00Z"))
        let plus = try #require(Timestamp(rfc3339: "2026-12-06T00:00:00+02:00"))
        #expect(utc == plus)
        for bad in ["", "2026-12-05", "2026-12-05T22:00:00", "2026-13-05T22:00:00Z", "2026-12-05T22:00:00.Z"] {
            #expect(Timestamp(rfc3339: bad) == nil, "\(bad)")
        }
    }

    @Test func writesMicrosecondsAndKeepsNanosWhenPresent() throws {
        let micros = Timestamp(nanosSinceEpoch: 1_796_511_403_471_227_000)
        #expect(micros.rfc3339 == "2026-12-05T22:56:43.471227Z")
        let nanos = try #require(Timestamp(rfc3339: "2026-12-05T22:56:43.471227307Z"))
        #expect(nanos.rfc3339 == "2026-12-05T22:56:43.471227307Z")
        #expect(Timestamp(nanosSinceEpoch: 0).rfc3339 == "1970-01-01T00:00:00.000000Z")
    }

    @Test func dateRoundTripTruncatesToMicroseconds() {
        let date = Date(timeIntervalSince1970: 1_796_511_403.4712279)
        let stamp = Timestamp(date)
        #expect(stamp.nanosSinceEpoch % 1000 == 0)
        #expect(Timestamp(rfc3339: stamp.rfc3339) == stamp)
    }
}

@Suite struct WireTests {
    @Test func inboxMatchesRust() {
        #expect(WireID.inbox.text == "5f0c8a1e-2b7d-4c39-9e61-a3d417b0c5e2")
    }

    @Test func decodesARealServerResponse() throws {
        let snapshot = try JSONDecoder().decode(Snapshot.self, from: fixtureData("server_snapshot"))
        #expect(snapshot.tasks.count == 3)
        #expect(snapshot.lists.map(\.name) == ["Fixture list"])
        let first = snapshot.tasks[0]
        #expect(first.title == "Fixture task")
        #expect(first.due == CalendarDay(year: 2026, month: 12, day: 24))
        #expect(first.dueTime == ClockTime(hour: 13, minute: 30))
        #expect(first.priority == .high)
        #expect(first.updatedAt.nanosSinceEpoch % 1000 == 307)
        let inbox = snapshot.tasks[1]
        #expect(inbox.listID == .inbox && inbox.due == nil && inbox.dueTime == nil && inbox.done)
        #expect(inbox.title == "Café ☕ inbox")
        #expect(snapshot.tasks[2].deleted)
    }

    @Test func encodesTheExactKeysRustExpects() throws {
        let task = WireTask(
            id: WireID(UUID(uuidString: "ABCDEF00-0000-4000-8000-000000000001")!), listID: .inbox,
            title: "t", notes: "", due: nil, priority: .medium, done: false,
            updatedAt: Timestamp(nanosSinceEpoch: 1_796_511_403_471_227_000), deleted: false)
        let json = try #require(
            try JSONSerialization.jsonObject(with: JSONEncoder().encode(task)) as? [String: Any])
        #expect(
            Set(json.keys)
                == [
                    "id", "list_id", "title", "notes", "due", "due_time", "priority", "done", "repeat",
                    "created_at", "updated_at", "deleted",
                ])
        #expect(json["id"] as? String == "abcdef00-0000-4000-8000-000000000001")
        #expect(json["list_id"] as? String == "5f0c8a1e-2b7d-4c39-9e61-a3d417b0c5e2")
        #expect(json["due"] is NSNull)
        #expect(json["due_time"] is NSNull)
        #expect(json["priority"] as? String == "medium")
        #expect(json["updated_at"] as? String == "2026-12-05T22:56:43.471227Z")
    }

    @Test func snapshotRoundTripsFixture() throws {
        let decoder = JSONDecoder()
        let snapshot = try decoder.decode(Snapshot.self, from: fixtureData("server_snapshot"))
        let again = try decoder.decode(Snapshot.self, from: JSONEncoder().encode(snapshot))
        #expect(again == snapshot)
    }

    @Test func aTaskFromAnOlderClientHasNoDueTime() throws {
        let json = """
            {"id":"11111111-1111-4111-8111-111111111111","list_id":"5f0c8a1e-2b7d-4c39-9e61-a3d417b0c5e2",
             "title":"t","notes":"","due":"2026-12-24","priority":"none","done":false,
             "updated_at":"2026-12-05T22:53:45Z","deleted":false}
            """
        let task = try JSONDecoder().decode(WireTask.self, from: Data(json.utf8))
        #expect(task.due == CalendarDay(year: 2026, month: 12, day: 24))
        #expect(task.dueTime == nil)
        #expect(task.createdAt == nil)
    }

    @Test func dueTimeWritesWhatChronoReads() throws {
        var task = try JSONDecoder().decode(Snapshot.self, from: fixtureData("server_snapshot")).tasks[0]
        task.dueTime = ClockTime(hour: 9, minute: 5)
        let json = try #require(
            try JSONSerialization.jsonObject(with: JSONEncoder().encode(task)) as? [String: Any])
        #expect(json["due_time"] as? String == "09:05:00")
    }

    @Test func clockTimeParsesStrictly() {
        #expect(ClockTime(text: "13:30:00") == ClockTime(hour: 13, minute: 30))
        #expect(ClockTime(text: "00:00:59")?.text == "00:00:59")
        for bad in ["24:00:00", "12:60:00", "9:00:00", "13:30", "13:30:00.5", "", "ab:cd:ef"] {
            #expect(ClockTime(text: bad) == nil, "\(bad)")
        }
    }

    @Test func calendarDayParsesStrictly() {
        #expect(CalendarDay(text: "2026-12-05")?.text == "2026-12-05")
        for bad in ["2026-2-30", "2026-02-30", "2026-13-01", "26-12-05", "2026/12/05", ""] {
            #expect(CalendarDay(text: bad) == nil, "\(bad)")
        }
    }
}
