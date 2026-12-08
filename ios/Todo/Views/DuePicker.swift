import SwiftUI

/// The quick choices offered above the calendar.
enum DuePreset: CaseIterable {
    case today, tomorrow, nextWeek

    var title: String {
        switch self {
        case .today: "Today"
        case .tomorrow: "Tomorrow"
        case .nextWeek: "Next Week"
        }
    }

    var systemImage: String {
        switch self {
        case .today: "sun.max"
        case .tomorrow: "sunrise"
        case .nextWeek: "calendar.badge.clock"
        }
    }

    func day(from today: CalendarDay, in calendar: Calendar = .current) -> CalendarDay {
        switch self {
        case .today: today
        case .tomorrow: today.adding(days: 1, in: calendar)
        case .nextWeek: today.adding(days: 7, in: calendar)
        }
    }
}

/// The one way to set a due date, used by the Due sheet and the Edit sheet. Every choice writes
/// `due` at once: a preset, a day tapped in the calendar, No Due Date, or the time. A day keeps
/// the time already set. `onPickDay` runs after a day or No Due Date is chosen, so the Due sheet
/// can close; changing the time leaves it open.
struct DuePicker: View {
    @Binding var due: Due?
    @Binding var recurrence: Repeat?
    var onPickDay: () -> Void = {}

    var body: some View {
        let today = CalendarDay(Date())
        Section {
            ForEach(DuePreset.allCases, id: \.self) { preset in
                let day = preset.day(from: today)
                Button {
                    pick(day)
                } label: {
                    HStack {
                        Label(preset.title, systemImage: preset.systemImage)
                        Spacer()
                        if due?.day == day {
                            Image(systemName: "checkmark").foregroundStyle(Theme.accent)
                        }
                    }
                }
                .accessibilityAddTraits(due?.day == day ? .isSelected : [])
            }
            if due != nil {
                Button("No Due Date", systemImage: "calendar.badge.minus") {
                    due = nil
                    recurrence = nil
                    onPickDay()
                }
            }
        }
        .listRowBackground(Theme.surface)
        if let current = due {
            Section {
                Toggle(isOn: hasTime(current)) {
                    Label("Time", systemImage: "clock")
                }
                .accessibilityIdentifier("dueTimeToggle")
                if current.time != nil {
                    DatePicker("At", selection: time(current), displayedComponents: .hourAndMinute)
                        .accessibilityIdentifier("dueTime")
                }
                Picker(selection: $recurrence) {
                    ForEach(Self.repeatChoices(for: current.day, keeping: recurrence), id: \.self) {
                        Text($0?.title ?? "Never").tag($0)
                    }
                } label: {
                    Label("Repeat", systemImage: "repeat")
                }
                .pickerStyle(.menu)
                .accessibilityIdentifier("dueRepeat")
            }
            .listRowBackground(Theme.surface)
        }
        Section {
            DatePicker("Date", selection: calendarDate, displayedComponents: .date)
                .datePickerStyle(.graphical)
                .accessibilityIdentifier("dueCalendar")
        }
        .listRowBackground(Theme.surface)
    }

    private func pick(_ day: CalendarDay) {
        due = Due(day: day, time: due?.time)
        onPickDay()
    }

    /// Turning the time on starts at the next whole hour, the likeliest next slot.
    private func hasTime(_ current: Due) -> Binding<Bool> {
        Binding(
            get: { current.time != nil },
            set: { on in
                due = Due(day: current.day, time: on ? Self.nextHour(after: Date()) : nil)
            })
    }

    private func time(_ current: Due) -> Binding<Date> {
        Binding(
            get: { current.date() ?? Date() },
            set: { due = Due(day: current.day, time: ClockTime($0)) })
    }

    /// The calendar shows `due`, or today when there is none. Picking a day sets `due`.
    private var calendarDate: Binding<Date> {
        Binding(
            get: { due?.day.date() ?? Date() },
            set: { pick(CalendarDay($0)) })
    }

    static func repeatChoices(for day: CalendarDay, keeping current: Repeat?) -> [Repeat?] {
        var choices: [Repeat?] = [nil, .days(1), .weekly([Weekday(day)]), .monthly(day.day)]
        if let current, !choices.contains(current) { choices.append(current) }
        return choices
    }

    static func nextHour(after now: Date, in calendar: Calendar = .current) -> ClockTime {
        let hour = calendar.component(.hour, from: now)
        return ClockTime(hour: min(hour + 1, 23), minute: 0)
    }
}
