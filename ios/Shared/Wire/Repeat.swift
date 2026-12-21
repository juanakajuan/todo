import Foundation

enum Weekday: String, CaseIterable, Comparable, Sendable {
    case mon, tue, wed, thu, fri, sat, sun

    private var rank: Int { Weekday.allCases.firstIndex(of: self)! }

    static func < (a: Weekday, b: Weekday) -> Bool { a.rank < b.rank }

    init(_ day: CalendarDay) {
        let sundayFirst = Calendar.gregorianUTC.component(.weekday, from: day.date(in: .gregorianUTC)!)
        self = Weekday.allCases[(sundayFirst + 5) % 7]
    }

    var name: String {
        Calendar.current.weekdaySymbols[(rank + 1) % 7]
    }

    var shortName: String {
        Calendar.current.shortWeekdaySymbols[(rank + 1) % 7]
    }
}

enum Repeat: Hashable, Codable, Sendable {
    case days(Int)
    case weekly(Set<Weekday>)
    case monthlyDays(Set<Int>)

    static func monthly(_ day: Int) -> Repeat {
        .monthlyDays([day])
    }

    var text: String {
        switch self {
        case .days(let n): "days:\(n)"
        case .weekly(let days): "weekly:" + days.sorted().map(\.rawValue).joined(separator: ",")
        case .monthlyDays(let days): "monthly:" + days.sorted().map(String.init).joined(separator: ",")
        }
    }

    init?(text: String) {
        let parts = text.split(separator: ":", maxSplits: 1, omittingEmptySubsequences: false)
        guard parts.count == 2 else { return nil }
        let value = String(parts[1])
        let parsed: Repeat?
        switch parts[0] {
        case "days": parsed = Int(value).flatMap { $0 >= 1 ? .days($0) : nil }
        case "monthly":
            let days = value.split(separator: ",", omittingEmptySubsequences: false)
                .map { Int($0).flatMap { (1...31).contains($0) ? $0 : nil } }
            parsed = days.isEmpty || days.contains(nil) ? nil : .monthlyDays(Set(days.compactMap { $0 }))
        case "weekly":
            let days = value.split(separator: ",", omittingEmptySubsequences: false)
                .map { Weekday(rawValue: String($0)) }
            parsed = days.contains(nil) ? nil : .weekly(Set(days.compactMap { $0 }))
        default: parsed = nil
        }
        guard let parsed, parsed.text == text else { return nil }
        self = parsed
    }

    func next(after day: CalendarDay) -> CalendarDay {
        let calendar = Calendar.gregorianUTC
        switch self {
        case .days(let n):
            return day.adding(days: n, in: calendar)
        case .weekly(let days):
            return (1...7).lazy.map { day.adding(days: $0, in: calendar) }
                .first { days.contains(Weekday($0)) } ?? day.adding(days: 7, in: calendar)
        case .monthlyDays(let days):
            let sorted = days.sorted()
            let first = CalendarDay(year: day.year, month: day.month, day: 1)
            if let inThisMonth = sorted.map({ Self.day($0, inMonthOf: first) }).first(where: { $0 > day }) {
                return inThisMonth
            }
            let next = CalendarDay(
                calendar.date(byAdding: .month, value: 1, to: first.date(in: calendar)!)!, in: calendar)
            return Self.day(sorted.first ?? 1, inMonthOf: next)
        }
    }

    func firstOnOrAfter(_ day: CalendarDay) -> CalendarDay {
        if case .days = self { return day }
        return next(after: day.adding(days: -1, in: .gregorianUTC))
    }

    var title: String {
        switch self {
        case .days(1): "Daily"
        case .days(let n): "Every \(n) Days"
        case .weekly(let days) where days.count == 1: "Weekly on \(days.first!.name)"
        case .weekly(let days): "Weekly on " + days.sorted().map(\.shortName).joined(separator: ", ")
        case .monthlyDays(let days) where days.count == 1: "Monthly on Day \(days.first!)"
        case .monthlyDays(let days): "Monthly on Days " + days.sorted().map(String.init).joined(separator: ", ")
        }
    }

    private static func day(_ dayOfMonth: Int, inMonthOf first: CalendarDay) -> CalendarDay {
        let calendar = Calendar.gregorianUTC
        let length = calendar.range(of: .day, in: .month, for: first.date(in: calendar)!)!.count
        return CalendarDay(year: first.year, month: first.month, day: min(dayOfMonth, length))
    }

    init(from decoder: Decoder) throws {
        let raw = try decoder.singleValueContainer().decode(String.self)
        guard let value = Repeat(text: raw) else {
            throw DecodingError.dataCorrupted(
                .init(codingPath: decoder.codingPath, debugDescription: "bad repeat \(raw)"))
        }
        self = value
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(text)
    }
}
