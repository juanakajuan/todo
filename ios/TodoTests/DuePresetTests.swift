import Foundation
import Testing

@testable import Todo

@Suite struct DuePresetTests {
    private let calendar: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "America/New_York")!
        return calendar
    }()

    @Test func presetsOffsetFromToday() {
        let today = CalendarDay(year: 2026, month: 12, day: 7)
        #expect(DuePreset.today.day(from: today, in: calendar) == today)
        #expect(DuePreset.tomorrow.day(from: today, in: calendar) == CalendarDay(year: 2026, month: 12, day: 8))
        #expect(DuePreset.nextWeek.day(from: today, in: calendar) == CalendarDay(year: 2026, month: 12, day: 14))
    }

    @Test func presetsCrossYearAndDST() {
        let newYearsEve = CalendarDay(year: 2026, month: 12, day: 31)
        #expect(DuePreset.tomorrow.day(from: newYearsEve, in: calendar) == CalendarDay(year: 2027, month: 1, day: 1))
        // US clocks spring forward on 2027-03-14.
        let beforeDST = CalendarDay(year: 2027, month: 3, day: 10)
        #expect(DuePreset.nextWeek.day(from: beforeDST, in: calendar) == CalendarDay(year: 2027, month: 3, day: 17))
    }
}
