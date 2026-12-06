import Foundation

/// An instant with nanosecond precision, kept as an integer so it compares exactly like Rust's
/// `DateTime<Utc>`. A `Date` is a Double and would blur the last digits the server sends.
struct Timestamp: Hashable, Comparable, Sendable {
    var nanosSinceEpoch: Int64

    init(nanosSinceEpoch: Int64) {
        self.nanosSinceEpoch = nanosSinceEpoch
    }

    /// Truncated to microseconds, the precision this app writes.
    init(_ date: Date) {
        let micros = Int64((date.timeIntervalSince1970 * 1_000_000).rounded(.down))
        self.nanosSinceEpoch = micros * 1000
    }

    var date: Date {
        Date(timeIntervalSince1970: Double(nanosSinceEpoch) / 1e9)
    }

    static func < (a: Timestamp, b: Timestamp) -> Bool {
        a.nanosSinceEpoch < b.nanosSinceEpoch
    }

    /// Accepts RFC 3339 with or without fractional seconds (any number of digits) and with `Z`
    /// or a numeric offset.
    init?(rfc3339 text: String) {
        let bytes = Array(text.utf8)
        var i = 0

        func digits(_ count: Int) -> Int? {
            guard i + count <= bytes.count else { return nil }
            var value = 0
            for byte in bytes[i..<i + count] {
                guard byte >= 48, byte <= 57 else { return nil }
                value = value * 10 + Int(byte - 48)
            }
            i += count
            return value
        }
        func expect(_ options: Character...) -> Bool {
            guard i < bytes.count, options.contains(where: { $0.asciiValue == bytes[i] }) else {
                return false
            }
            i += 1
            return true
        }

        guard let year = digits(4), expect("-"),
            let month = digits(2), expect("-"),
            let day = digits(2), expect("T", "t"),
            let hour = digits(2), expect(":"),
            let minute = digits(2), expect(":"),
            let second = digits(2),
            (1...12).contains(month), (1...31).contains(day),
            hour < 24, minute < 60, second < 61
        else { return nil }

        var fraction: Int64 = 0
        if expect(".") {
            var scale: Int64 = 100_000_000
            let start = i
            while i < bytes.count, bytes[i] >= 48, bytes[i] <= 57 {
                fraction += Int64(bytes[i] - 48) * scale
                scale /= 10
                i += 1
            }
            guard i > start else { return nil }
        }

        var offsetSeconds = 0
        if expect("Z", "z") {
            // UTC
        } else if i < bytes.count, bytes[i] == 43 || bytes[i] == 45 {
            let sign = bytes[i] == 45 ? -1 : 1
            i += 1
            guard let oh = digits(2), expect(":"), let om = digits(2) else { return nil }
            offsetSeconds = sign * (oh * 3600 + om * 60)
        } else {
            return nil
        }
        guard i == bytes.count else { return nil }

        let days = Timestamp.daysFromCivil(year: year, month: month, day: day)
        let seconds = days * 86400 + Int64(hour * 3600 + minute * 60 + second - offsetSeconds)
        self.nanosSinceEpoch = seconds * 1_000_000_000 + fraction
    }

    /// `2026-12-05T22:56:43.471227Z`: microseconds, or all nine digits when the value has them.
    var rfc3339: String {
        let seconds = floorDiv(nanosSinceEpoch, 1_000_000_000)
        let nanos = Int(nanosSinceEpoch - seconds * 1_000_000_000)
        let days = floorDiv(seconds, 86400)
        let secOfDay = Int(seconds - days * 86400)
        let (y, m, d) = Timestamp.civilFromDays(days)
        func pad(_ v: Int, _ width: Int) -> String {
            let s = String(v)
            return String(repeating: "0", count: max(0, width - s.count)) + s
        }
        let fraction = nanos % 1000 == 0 ? pad(nanos / 1000, 6) : pad(nanos, 9)
        return "\(pad(y, 4))-\(pad(m, 2))-\(pad(d, 2))T\(pad(secOfDay / 3600, 2)):"
            + "\(pad(secOfDay % 3600 / 60, 2)):\(pad(secOfDay % 60, 2)).\(fraction)Z"
    }

    private static func daysFromCivil(year: Int, month: Int, day: Int) -> Int64 {
        let y = Int64(month <= 2 ? year - 1 : year)
        let era = floorDiv(y, 400)
        let yoe = y - era * 400
        let mp = Int64((month + 9) % 12)
        let doy = (153 * mp + 2) / 5 + Int64(day) - 1
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy
        return era * 146_097 + doe - 719_468
    }

    private static func civilFromDays(_ z0: Int64) -> (Int, Int, Int) {
        let z = z0 + 719_468
        let era = floorDiv(z, 146_097)
        let doe = z - era * 146_097
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100)
        let mp = (5 * doy + 2) / 153
        let d = doy - (153 * mp + 2) / 5 + 1
        let m = mp < 10 ? mp + 3 : mp - 9
        let y = yoe + era * 400 + (m <= 2 ? 1 : 0)
        return (Int(y), Int(m), Int(d))
    }
}

private func floorDiv(_ a: Int64, _ b: Int64) -> Int64 {
    let q = a / b
    return (a % b != 0 && (a < 0) != (b < 0)) ? q - 1 : q
}
