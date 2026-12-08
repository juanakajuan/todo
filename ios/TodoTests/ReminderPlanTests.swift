import Foundation
import Testing

@testable import Todo

@Suite struct ReminderPlanTests {
    let calendar: Calendar = {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = TimeZone(identifier: "America/New_York")!
        return c
    }()

    func day(_ d: Int) -> CalendarDay { CalendarDay(year: 2026, month: 12, day: d) }

    func at(_ d: Int, _ hour: Int, _ minute: Int = 0) -> Date {
        calendar.date(from: DateComponents(year: 2026, month: 12, day: d, hour: hour, minute: minute))!
    }

    func task(_ title: String, due: Int, id: UUID = UUID()) -> DueTask {
        DueTask(id: id, title: title, listName: "Inbox", due: Due(day: day(due)))
    }

    func timed(_ title: String, due: Int, _ hour: Int, _ minute: Int = 0, id: UUID = UUID()) -> DueTask {
        DueTask(
            id: id, title: title, listName: "Inbox",
            due: Due(day: day(due), time: ClockTime(hour: hour, minute: minute)))
    }

    @Test func aTimedTaskIsScheduledAtItsTimeNotAtNine() {
        let result = plan([timed("call", due: 5, 13, 30), timed("early", due: 6, 7)], now: at(5, 8))
        #expect(result.reminders.map(\.fire) == [.at(at(5, 13, 30)), .at(at(6, 7))])
        #expect(
            result.reminders[0].body.replacingOccurrences(of: "\u{202F}", with: " ")
                == "Inbox · due 1:30 PM")
    }

    @Test func aTimedTaskWhoseTimePassedFiresNowOnce() {
        let t = timed("call", due: 5, 7)
        let first = plan([t], now: at(5, 7, 30))
        #expect(first.reminders.map(\.fire) == [.now])
        #expect(plan([t], now: at(5, 8), ledger: first.ledger).reminders.isEmpty)
    }

    @Test func aTimedTaskFromAnEarlierDayFiresNowEvenBeforeNine() {
        let result = plan([timed("late", due: 4, 22)], now: at(5, 1))
        #expect(result.reminders.map(\.fire) == [.now])
        #expect(result.reminders[0].body == "Inbox · overdue")
    }

    @Test func changingTheTimeRearms() {
        let id = UUID()
        let first = plan([timed("a", due: 5, 10, id: id)], now: at(5, 10, 30))
        #expect(first.reminders.count == 1)
        let moved = plan([timed("a", due: 5, 11, id: id)], now: at(5, 10, 31), ledger: first.ledger)
        #expect(moved.reminders.map(\.fire) == [.at(at(5, 11))])
    }

    @Test func summariesAtDifferentTimesOnOneDayKeepTheirOwnIds() {
        let tasks = (1...4).map { timed("m\($0)", due: 6, 8) } + (1...4).map { timed("a\($0)", due: 6, 14) }
        let ids = plan(tasks, now: at(5, 10)).reminders.map(\.id)
        #expect(ids.count == 2)
        #expect(Set(ids).count == 2)
    }

    func plan(_ tasks: [DueTask], now: Date, ledger: [String: Date] = [:]) -> ReminderPlan {
        ReminderPlanner.plan(tasks: tasks, now: now, ledger: ledger, calendar: calendar)
    }

    @Test func dueTodayBeforeNineIsScheduledAtNine() {
        let result = plan([task("a", due: 5)], now: at(5, 8, 30))
        #expect(result.reminders.map(\.fire) == [.at(at(5, 9))])
        #expect(result.reminders[0].title == "a")
        #expect(result.reminders[0].body == "Inbox · due today")
    }

    @Test func dueLaterIsScheduledForNineOnItsDueDate() {
        let result = plan([task("a", due: 9)], now: at(5, 14))
        #expect(result.reminders.map(\.fire) == [.at(at(9, 9))])
    }

    @Test func dueTodayAfterNineFiresPromptlyOnce() {
        let t = task("a", due: 5)
        let first = plan([t], now: at(5, 10))
        #expect(first.reminders.map(\.fire) == [.now])
        let second = plan([t], now: at(5, 10, 1), ledger: first.ledger)
        #expect(second.reminders.isEmpty)
    }

    @Test func overdueFiresPromptlyAndSaysOverdue() {
        let result = plan([task("a", due: 1)], now: at(5, 10))
        #expect(result.reminders.map(\.fire) == [.now])
        #expect(result.reminders[0].body == "Inbox · overdue")
    }

    @Test func overdueSeenBeforeNineWaitsForNineToday() {
        let result = plan([task("a", due: 1)], now: at(5, 7))
        #expect(result.reminders.map(\.fire) == [.at(at(5, 9))])
    }

    @Test func aScheduledReminderThatFiredWhileClosedDoesNotRepeat() {
        let t = task("a", due: 9)
        let scheduled = plan([t], now: at(5, 14))
        let later = plan([t], now: at(9, 12), ledger: scheduled.ledger)
        #expect(later.reminders.isEmpty)
    }

    @Test func aScheduledReminderStaysWantedUntilItFires() {
        let t = task("a", due: 9)
        let first = plan([t], now: at(5, 14))
        let again = plan([t], now: at(6, 14), ledger: first.ledger)
        #expect(again.reminders == first.reminders)
    }

    @Test func changingTheDueDateRearms() {
        let id = UUID()
        let first = plan([task("a", due: 5, id: id)], now: at(5, 10))
        let moved = plan([task("a", due: 6, id: id)], now: at(5, 11), ledger: first.ledger)
        #expect(moved.reminders.map(\.fire) == [.at(at(6, 9))])
    }

    @Test func oneToThreeAreIndividualAndMoreCollapseIntoASummary() {
        let three = (1...3).map { task("t\($0)", due: 5) }
        #expect(plan(three, now: at(5, 10)).reminders.count == 3)

        let four = (1...4).map { task("t\($0)", due: $0 == 1 ? 1 : 5) }
        let summary = plan(four, now: at(5, 10)).reminders
        #expect(summary.count == 1)
        #expect(summary[0].title == "4 tasks due")
        #expect(summary[0].body == "3 due today, 1 overdue")
    }

    @Test func groupingIsPerFireDay() {
        let tasks = (1...4).map { task("t\($0)", due: 9) } + [task("solo", due: 10)]
        let reminders = plan(tasks, now: at(5, 10)).reminders
        #expect(reminders.map(\.title) == ["4 tasks due", "solo"])
    }

    @Test func aNewTaskAfterTheSummaryFiredNotifiesOnlyItself() {
        let old = (1...4).map { task("t\($0)", due: 5) }
        let first = plan(old, now: at(5, 10))
        let extra = task("new", due: 5)
        let second = plan(old + [extra], now: at(5, 11), ledger: first.ledger)
        #expect(second.reminders.map(\.title) == ["new"])
    }

    @Test func replanningIsIdempotent() {
        let tasks = [task("a", due: 8), task("b", due: 9)]
        let first = plan(tasks, now: at(5, 10))
        let second = plan(tasks, now: at(5, 12), ledger: first.ledger)
        #expect(first.reminders.map(\.id) == second.reminders.map(\.id))
        #expect(first.ledger == second.ledger)
    }

    @Test func schedulingStaysUnderTheSystemLimit() {
        let tasks = (0..<100).map { task("t\($0)", due: 6 + $0 % 20) }
        let scheduled = plan(tasks, now: at(5, 10)).reminders
        #expect(scheduled.count <= ReminderPlanner.maxScheduled)
    }
}
