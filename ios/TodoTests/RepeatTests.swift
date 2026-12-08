import Foundation
import Testing

@testable import Todo

private func day(_ month: Int, _ day: Int, year: Int = 2026) -> CalendarDay {
    CalendarDay(year: year, month: month, day: day)
}

@Suite struct RepeatTests {
    @Test func wireStringsRoundTripAndRejectNonCanonicalForms() {
        let cases: [(Repeat, String)] = [
            (.days(1), "days:1"),
            (.days(14), "days:14"),
            (.weekly([.thu, .mon]), "weekly:mon,thu"),
            (.weekly([.sun]), "weekly:sun"),
            (.monthly(31), "monthly:31"),
        ]
        for (value, text) in cases {
            #expect(value.text == text)
            #expect(Repeat(text: text) == value)
        }
        for bad in [
            "", "days", "days:0", "days:01", "days:-1", "weekly:", "weekly:thu,mon",
            "weekly:mon,mon", "weekly:Mon", "monthly:0", "monthly:32", "yearly:1",
        ] {
            #expect(Repeat(text: bad) == nil, "\(bad)")
        }
    }

    @Test func nextOccurrenceIsStrictlyAfterTheDay() {
        #expect(Weekday(day(12, 5)) == .sat)
        #expect(Repeat.days(1).next(after: day(12, 5)) == day(12, 6))
        #expect(Repeat.days(3).next(after: day(12, 30)) == day(1, 2, year: 2027))
        let monThu = Repeat.weekly([.mon, .thu])
        #expect(monThu.next(after: day(12, 5)) == day(12, 7))
        #expect(monThu.next(after: day(12, 7)) == day(12, 10))
        #expect(Repeat.weekly([.sat]).next(after: day(12, 5)) == day(12, 12))
        #expect(Repeat.monthly(15).next(after: day(12, 5)) == day(12, 15))
        #expect(Repeat.monthly(15).next(after: day(12, 15)) == day(1, 15, year: 2027))
        #expect(Repeat.monthly(31).next(after: day(1, 31)) == day(2, 28))
        #expect(Repeat.monthly(31).next(after: day(2, 28)) == day(3, 31))
        #expect(Repeat.monthly(30).next(after: day(4, 30)) == day(5, 30))
    }

    @Test func firstOccurrenceMayBeTheDayItself() {
        #expect(Repeat.days(2).firstOnOrAfter( day(12, 5)) == day(12, 5))
        #expect(Repeat.weekly([.sat]).firstOnOrAfter( day(12, 5)) == day(12, 5))
        #expect(Repeat.weekly([.mon]).firstOnOrAfter( day(12, 5)) == day(12, 7))
        #expect(Repeat.monthly(5).firstOnOrAfter( day(12, 5)) == day(12, 5))
        #expect(Repeat.monthly(4).firstOnOrAfter( day(12, 5)) == day(1, 4, year: 2027))
    }

    @Test func weekdayOfACalendarDay() {
        #expect(Weekday(day(12, 5)) == .sat)
        #expect(Weekday(day(12, 7)) == .mon)
        #expect(Weekday(day(12, 6)) == .sun)
    }

    @Test func titlesReadAsMenuItems() {
        #expect(Repeat.days(1).title == "Daily")
        #expect(Repeat.days(3).title == "Every 3 Days")
        #expect(Repeat.weekly([.mon]).title == "Weekly on Monday")
        #expect(Repeat.weekly([.thu, .mon]).title == "Weekly on Mon, Thu")
        #expect(Repeat.monthly(15).title == "Monthly on Day 15")
    }

    @Test func repeatChoicesFollowTheDueDayAndKeepACustomRepeat() {
        let sat = day(12, 5)
        #expect(DuePicker.repeatChoices(for: sat, keeping: nil) == [nil, .days(1), .weekly([.sat]), .monthly(5)])
        #expect(DuePicker.repeatChoices(for: sat, keeping: .days(1)).count == 4)
        #expect(DuePicker.repeatChoices(for: sat, keeping: .weekly([.mon, .thu])).last == .weekly([.mon, .thu]))
    }

    @Test func decodesWhatRustWritesAndOmitsNothing() throws {
        let json = """
            {"id":"00000000-0000-4000-8000-000000000001","list_id":"5f0c8a1e-2b7d-4c39-9e61-a3d417b0c5e2",
             "title":"vacuum","notes":"","due":"2026-12-05","due_time":null,"priority":"none",
             "done":false,"repeat":"weekly:mon,fri","updated_at":"2026-12-05T10:00:00Z","deleted":false}
            """
        let task = try JSONDecoder().decode(WireTask.self, from: Data(json.utf8))
        #expect(task.recurrence == .weekly([.mon, .fri]))
        let written = try JSONSerialization.jsonObject(with: JSONEncoder().encode(task)) as! [String: Any]
        #expect(written["repeat"] as? String == "weekly:mon,fri")

        var plain = task
        plain.recurrence = nil
        let none = try JSONSerialization.jsonObject(with: JSONEncoder().encode(plain)) as! [String: Any]
        #expect(none["repeat"] is NSNull)

        let older = json.replacingOccurrences(of: #""repeat":"weekly:mon,fri","#, with: "")
        #expect(try JSONDecoder().decode(WireTask.self, from: Data(older.utf8)).recurrence == nil)
        let bad = json.replacingOccurrences(of: "weekly:mon,fri", with: "weekly:")
        #expect(throws: DecodingError.self) { try JSONDecoder().decode(WireTask.self, from: Data(bad.utf8)) }
    }
}

@MainActor
@Suite struct RepeatingTaskTests {
    @Test func checkingOffMovesTheDueAfterTodayAndAfterTheOldDate() throws {
        var clock = Date(timeIntervalSince1970: 1_800_000_000)
        let store = try makeStore(now: { clock })
        let today = CalendarDay(clock)
        let task = try #require(store.addTask(title: "vacuum", in: TodoStore.inbox))
        store.setDue(task, Due(day: today.adding(days: -4), time: ClockTime(hour: 9, minute: 0)))
        store.setRepeat(task, .days(2))
        clock += 5
        let before = task.updatedAt

        store.setDone(task, true)
        #expect(!task.done)
        #expect(task.dueAt == Due(day: today.adding(days: 2), time: ClockTime(hour: 9, minute: 0)))
        #expect(task.updatedAt > before)

        store.setDone(task, true)
        #expect(task.due == today.adding(days: 4), "early: counts from the old date")
        let sent = try #require(store.snapshot().tasks.first)
        #expect(!sent.done && sent.recurrence == .days(2))
    }

    @Test func theWidgetIntentAdvancesARepeatingTaskToo() throws {
        let clock = Date(timeIntervalSince1970: 1_800_000_000)
        let store = try makeStore(now: { clock })
        let today = CalendarDay(clock)
        let task = try #require(store.addTask(title: "sheets", in: TodoStore.inbox, due: today))
        store.setRepeat(task, .days(7))

        let checked = try TaskItem.complete(id: task.id, in: store.context, at: Timestamp(clock))
        #expect(checked?.id == task.id)
        #expect(!task.done && task.due == today.adding(days: 7))
    }

    @Test func clearingTheDueDateClearsTheRepeat() throws {
        let store = try makeStore()
        let task = try #require(store.addTask(title: "vacuum", in: TodoStore.inbox, due: CalendarDay(Date())))
        store.setRepeat(task, .days(1))
        #expect(task.recurrence == .days(1))
        store.setDue(task, nil)
        #expect(task.recurrence == nil && task.repeatText == nil)
        store.setRepeat(task, .days(1))
        #expect(task.recurrence == nil, "a repeat needs a due date")

        store.update(task, title: "vacuum", notes: "", due: nil, recurrence: .days(1), priority: .none)
        #expect(task.recurrence == nil)
        store.setDone(task, true)
        #expect(task.done, "without a repeat it checks off")
    }
}
