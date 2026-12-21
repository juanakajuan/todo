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

/// A time of day without a time zone, `HH:MM:SS` on the wire, as chrono writes a `NaiveTime`.
struct ClockTime: Hashable, Comparable, Codable, Sendable {
    var hour: Int
    var minute: Int
    var second: Int = 0

    static func < (a: ClockTime, b: ClockTime) -> Bool {
        (a.hour, a.minute, a.second) < (b.hour, b.minute, b.second)
    }

    var text: String {
        String(format: "%02d:%02d:%02d", hour, minute, second)
    }

    init(hour: Int, minute: Int, second: Int = 0) {
        self.hour = hour
        self.minute = minute
        self.second = second
    }

    init?(text: String) {
        let parts = text.split(separator: ":", omittingEmptySubsequences: false)
        guard parts.count == 3, parts.allSatisfy({ $0.count == 2 }),
            let hour = Int(parts[0]), let minute = Int(parts[1]), let second = Int(parts[2]),
            (0..<24).contains(hour), (0..<60).contains(minute), (0..<60).contains(second)
        else { return nil }
        self.init(hour: hour, minute: minute, second: second)
    }

    /// The time of day `date` shows in `calendar`'s time zone, to the minute.
    init(_ date: Date, in calendar: Calendar = .current) {
        let c = calendar.dateComponents([.hour, .minute], from: date)
        self.init(hour: c.hour!, minute: c.minute!)
    }

    init(from decoder: Decoder) throws {
        let raw = try decoder.singleValueContainer().decode(String.self)
        guard let time = ClockTime(text: raw) else {
            throw DecodingError.dataCorrupted(
                .init(codingPath: decoder.codingPath, debugDescription: "bad time \(raw)"))
        }
        self = time
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(text)
    }
}

/// A due date with an optional time of day, like `todo_core::Due`. On the wire it is two
/// fields, `due` and `due_time`, so older clients keep reading `due`.
struct Due: Hashable, Comparable, Sendable {
    var day: CalendarDay
    var time: ClockTime?

    /// By day; within a day, timed before untimed, in time order.
    static func < (a: Due, b: Due) -> Bool {
        if a.day != b.day { return a.day < b.day }
        switch (a.time, b.time) {
        case let (x?, y?): return x < y
        case (_?, nil): return true
        default: return false
        }
    }

    /// The moment it falls due: its time, or the start of its day.
    func date(in calendar: Calendar = .current) -> Date? {
        guard let start = day.date(in: calendar) else { return nil }
        guard let time else { return start }
        return calendar.date(
            bySettingHour: time.hour, minute: time.minute, second: time.second, of: start)
    }

    /// A timed due is overdue once its time passes; a date-only one once its day does.
    func isOverdue(at now: Date, in calendar: Calendar = .current) -> Bool {
        guard time != nil else { return day < CalendarDay(now, in: calendar) }
        return date(in: calendar).map { $0 < now } ?? false
    }

    /// A device-local key: the date, then the time when there is one.
    var text: String {
        guard let time else { return day.text }
        return "\(day.text)T\(String(format: "%02d:%02d", time.hour, time.minute))"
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
    /// Older servers and clients omit it, so a missing key decodes as nil.
    var dueTime: ClockTime? = nil
    var priority: Priority
    var done: Bool
    var updatedAt: Timestamp
    var deleted: Bool
    var recurrence: Repeat? = nil
    /// Tags attached to the task; older rows omit the key and decode as empty.
    var labels: [String] = []
    /// When the task was made, for the "date added" sort. Older rows have none.
    var createdAt: Timestamp? = nil

    enum CodingKeys: String, CodingKey {
        case id, title, notes, due, priority, done, deleted, labels
        case recurrence = "repeat"
        case listID = "list_id"
        case dueTime = "due_time"
        case createdAt = "created_at"
        case updatedAt = "updated_at"
    }

    init(
        id: WireID, listID: WireID, title: String, notes: String, due: CalendarDay?,
        dueTime: ClockTime? = nil, priority: Priority, done: Bool, updatedAt: Timestamp,
        deleted: Bool, recurrence: Repeat? = nil, labels: [String] = [],
        createdAt: Timestamp? = nil
    ) {
        self.id = id
        self.listID = listID
        self.title = title
        self.notes = notes
        self.due = due
        self.dueTime = dueTime
        self.priority = priority
        self.done = done
        self.updatedAt = updatedAt
        self.deleted = deleted
        self.recurrence = recurrence
        self.labels = labels
        self.createdAt = createdAt
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(WireID.self, forKey: .id)
        listID = try c.decode(WireID.self, forKey: .listID)
        title = try c.decode(String.self, forKey: .title)
        notes = try c.decode(String.self, forKey: .notes)
        due = try c.decodeIfPresent(CalendarDay.self, forKey: .due)
        dueTime = try c.decodeIfPresent(ClockTime.self, forKey: .dueTime)
        priority = try c.decode(Priority.self, forKey: .priority)
        done = try c.decode(Bool.self, forKey: .done)
        recurrence = try c.decodeIfPresent(Repeat.self, forKey: .recurrence)
        labels = try c.decodeIfPresent([String].self, forKey: .labels) ?? []
        createdAt = try c.decodeIfPresent(Timestamp.self, forKey: .createdAt)
        updatedAt = try c.decode(Timestamp.self, forKey: .updatedAt)
        deleted = try c.decode(Bool.self, forKey: .deleted)
    }

    /// Writes `due`, `due_time`, `repeat` and `created_at` as explicit nulls, not omitted keys, as Rust does.
    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(id, forKey: .id)
        try c.encode(listID, forKey: .listID)
        try c.encode(title, forKey: .title)
        try c.encode(notes, forKey: .notes)
        try c.encode(due, forKey: .due)
        try c.encode(dueTime, forKey: .dueTime)
        try c.encode(priority, forKey: .priority)
        try c.encode(done, forKey: .done)
        try c.encode(recurrence, forKey: .recurrence)
        try c.encode(labels, forKey: .labels)
        try c.encode(createdAt, forKey: .createdAt)
        try c.encode(updatedAt, forKey: .updatedAt)
        try c.encode(deleted, forKey: .deleted)
    }
}

/// `todo_core::ListColor`: a fixed palette, carried on the wire by name. `Theme.list(_:)` holds
/// the hex values.
enum ListColor: String, CaseIterable, Codable, Sendable {
    case red, orange, yellow, green, teal, blue, purple, pink, grey
}

struct WireList: Equatable, Codable, Sendable {
    var id: WireID
    var name: String
    var updatedAt: Timestamp
    var deleted: Bool
    /// Rows from before issue #27 have neither field, so both decode to nil.
    var emoji: String? = nil
    var color: ListColor? = nil
    var parentID: WireID? = nil
    var favorite: Bool = false
    var order: Int32 = 0

    enum CodingKeys: String, CodingKey {
        case id, name, deleted, emoji, color, favorite, order
        case parentID = "parent_id"
        case updatedAt = "updated_at"
    }

    init(
        id: WireID, name: String, updatedAt: Timestamp, deleted: Bool,
        emoji: String? = nil, color: ListColor? = nil,
        parentID: WireID? = nil, favorite: Bool = false, order: Int32 = 0
    ) {
        self.id = id
        self.name = name
        self.updatedAt = updatedAt
        self.deleted = deleted
        self.emoji = emoji
        self.color = color
        self.parentID = parentID
        self.favorite = favorite
        self.order = order
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(WireID.self, forKey: .id)
        name = try c.decode(String.self, forKey: .name)
        updatedAt = try c.decode(Timestamp.self, forKey: .updatedAt)
        deleted = try c.decode(Bool.self, forKey: .deleted)
        emoji = try c.decodeIfPresent(String.self, forKey: .emoji)
        color = try c.decodeIfPresent(ListColor.self, forKey: .color)
        parentID = try c.decodeIfPresent(WireID.self, forKey: .parentID)
        favorite = try c.decodeIfPresent(Bool.self, forKey: .favorite) ?? false
        order = try c.decodeIfPresent(Int32.self, forKey: .order) ?? 0
    }
}

struct Snapshot: Equatable, Codable, Sendable {
    var tasks: [WireTask] = []
    var lists: [WireList] = []
}
