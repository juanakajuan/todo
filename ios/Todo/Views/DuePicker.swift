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
/// `due` at once: a preset, a day tapped in the calendar, or No Due Date.
struct DuePicker: View {
    @Binding var due: CalendarDay?

    var body: some View {
        let today = CalendarDay(Date())
        Section {
            ForEach(DuePreset.allCases, id: \.self) { preset in
                let day = preset.day(from: today)
                Button {
                    due = day
                } label: {
                    HStack {
                        Label(preset.title, systemImage: preset.systemImage)
                        Spacer()
                        if due == day {
                            Image(systemName: "checkmark").foregroundStyle(Theme.accent)
                        }
                    }
                }
                .accessibilityAddTraits(due == day ? .isSelected : [])
            }
            if due != nil {
                Button("No Due Date", systemImage: "calendar.badge.minus") { due = nil }
            }
        }
        .listRowBackground(Theme.surface)
        Section {
            DatePicker("Date", selection: calendarDate, displayedComponents: .date)
                .datePickerStyle(.graphical)
                .accessibilityIdentifier("dueCalendar")
        }
        .listRowBackground(Theme.surface)
    }

    /// The calendar shows `due`, or today when there is none. Picking a day sets `due`.
    private var calendarDate: Binding<Date> {
        Binding(
            get: { due?.date() ?? Date() },
            set: { due = CalendarDay($0) })
    }
}
