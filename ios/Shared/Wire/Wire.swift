import Foundation

/// The JSON shape the server speaks, matching `todo-core`. These types know nothing about
/// SwiftData; `Sync` converts between the two.

/// A UUID that always prints lowercase, as Rust does, and sorts by that string (= byte order).
struct WireID: Hashable, Comparable, Codable, Sendable {
    var uuid: UUID

    init(_ uuid: UUID = UUID()) {
        self.uuid = uuid
    }

    /// The built-in list. It is never a `WireList`, so it can't be renamed or deleted.
    static let inbox = WireID(UUID(uuidString: "5f0c8a1e-2b7d-4c39-9e61-a3d417b0c5e2")!)

    var text: String { uuid.uuidString.lowercased() }

    static func < (a: WireID, b: WireID) -> Bool {
        a.text.utf8.lexicographicallyPrecedes(b.text.utf8)
    }

    init(from decoder: Decoder) throws {
        let raw = try decoder.singleValueContainer().decode(String.self)
        guard let uuid = UUID(uuidString: raw) else {
            throw DecodingError.dataCorrupted(
                .init(codingPath: decoder.codingPath, debugDescription: "bad uuid \(raw)"))
        }
        self.uuid = uuid
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(text)
    }
}

/// A date without a time zone, `YYYY-MM-DD` on the wire.
struct CalendarDay: Hashable, Comparable, Codable, Sendable {
    var year: Int
    var month: Int
    var day: Int

    static func < (a: CalendarDay, b: CalendarDay) -> Bool {
        (a.year, a.month, a.day) < (b.year, b.month, b.day)
    }

    var text: String {
        String(format: "%04d-%02d-%02d", year, month, day)
    }

    init(year: Int, month: Int, day: Int) {
        self.year = year
        self.month = month
        self.day = day
    }

    init?(text: String) {
        let parts = text.split(separator: "-", omittingEmptySubsequences: false)
        guard parts.count == 3, parts[0].count == 4, parts[1].count == 2, parts[2].count == 2,
            let year = Int(parts[0]), let month = Int(parts[1]), let day = Int(parts[2])
        else { return nil }
        let candidate = CalendarDay(year: year, month: month, day: day)
        // Round-tripping through Calendar rejects 2026-02-30.
        guard let date = candidate.date(in: .gregorianUTC), CalendarDay(date, in: .gregorianUTC) == candidate
        else { return nil }
        self = candidate
    }

    /// The calendar day `date` falls on in `calendar`'s time zone.
    init(_ date: Date, in calendar: Calendar = .current) {
        let c = calendar.dateComponents([.year, .month, .day], from: date)
        self.init(year: c.year!, month: c.month!, day: c.day!)
    }

    /// Midnight of this day in `calendar`.
    func date(in calendar: Calendar = .current) -> Date? {
        calendar.date(from: DateComponents(year: year, month: month, day: day))
    }

    func adding(days: Int, in calendar: Calendar = .current) -> CalendarDay {
        let start = date(in: calendar)!
        return CalendarDay(calendar.date(byAdding: .day, value: days, to: start)!, in: calendar)
    }

    func days(until other: CalendarDay, in calendar: Calendar = .current) -> Int {
        calendar.dateComponents([.day], from: date(in: calendar)!, to: other.date(in: calendar)!).day!
    }

    init(from decoder: Decoder) throws {
        let raw = try decoder.singleValueContainer().decode(String.self)
        guard let day = CalendarDay(text: raw) else {
            throw DecodingError.dataCorrupted(
                .init(codingPath: decoder.codingPath, debugDescription: "bad date \(raw)"))
        }
        self = day
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(text)
    }
}

extension Calendar {
    static let gregorianUTC: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC")!
        return calendar
    }()
}

/// Declaration order is the sort order, like the Rust enum.
enum Priority: String, Codable, CaseIterable, Comparable, Sendable {
    case none, low, medium, high

    private var rank: Int { Priority.allCases.firstIndex(of: self)! }

    static func < (a: Priority, b: Priority) -> Bool { a.rank < b.rank }
}

extension Timestamp: Codable {
    init(from decoder: Decoder) throws {
        let raw = try decoder.singleValueContainer().decode(String.self)
        guard let value = Timestamp(rfc3339: raw) else {
            throw DecodingError.dataCorrupted(
                .init(codingPath: decoder.codingPath, debugDescription: "bad timestamp \(raw)"))
        }
        self = value
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(rfc3339)
    }
}

struct WireTask: Equatable, Codable, Sendable {
    var id: WireID
    var listID: WireID
    var title: String
    var notes: String
    var due: CalendarDay?
    var priority: Priority
    var done: Bool
    var updatedAt: Timestamp
    var deleted: Bool

    enum CodingKeys: String, CodingKey {
        case id, title, notes, due, priority, done, deleted
        case listID = "list_id"
        case updatedAt = "updated_at"
    }

    // `due` must be an explicit null, not an omitted key, to match what Rust writes.
    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(id, forKey: .id)
        try c.encode(listID, forKey: .listID)
        try c.encode(title, forKey: .title)
        try c.encode(notes, forKey: .notes)
        try c.encode(due, forKey: .due)
        try c.encode(priority, forKey: .priority)
        try c.encode(done, forKey: .done)
        try c.encode(updatedAt, forKey: .updatedAt)
        try c.encode(deleted, forKey: .deleted)
    }
}

struct WireList: Equatable, Codable, Sendable {
    var id: WireID
    var name: String
    var updatedAt: Timestamp
    var deleted: Bool

    enum CodingKeys: String, CodingKey {
        case id, name, deleted
        case updatedAt = "updated_at"
    }
}

struct Snapshot: Equatable, Codable, Sendable {
    var tasks: [WireTask] = []
    var lists: [WireList] = []
}
