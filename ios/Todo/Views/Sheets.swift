import SwiftUI

struct EditTaskSheet: View {
    let task: TaskItem

    @Environment(TodoStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var title: String
    @State private var notes: String
    @State private var hasDue: Bool
    @State private var date: Date
    @State private var priority: Priority

    init(task: TaskItem) {
        self.task = task
        _title = State(initialValue: task.title)
        _notes = State(initialValue: task.notes)
        _hasDue = State(initialValue: task.due != nil)
        _date = State(initialValue: task.due?.date() ?? Date())
        _priority = State(initialValue: task.priority)
    }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Title", text: $title).accessibilityIdentifier("editTitle")
                    TextField("Notes", text: $notes, axis: .vertical).lineLimit(3...8)
                }
                .listRowBackground(Theme.surface)
                Section {
                    Toggle("Due Date", isOn: $hasDue.animation())
                    if hasDue {
                        DatePicker("Date", selection: $date, displayedComponents: .date)
                    }
                }
                .listRowBackground(Theme.surface)
                Section {
                    Picker("Priority", selection: $priority) {
                        ForEach(Priority.allCases, id: \.self) { Text($0.rawValue.capitalized) }
                    }
                    .pickerStyle(.segmented)
                }
                .listRowBackground(Theme.surface)
            }
            .themedList()
            .navigationTitle("Edit Task")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save", action: save)
                        .disabled(title.trimmingCharacters(in: .whitespaces).isEmpty)
                }
            }
        }
        .presentationDetents([.medium, .large])
    }

    private func save() {
        store.update(
            task, title: title, notes: notes, due: hasDue ? CalendarDay(date) : nil,
            priority: priority)
        dismiss()
    }
}

struct DueSheet: View {
    let task: TaskItem

    @Environment(TodoStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var picking = false
    @State private var date = Date()

    var body: some View {
        NavigationStack {
            List {
                Section {
                    let today = CalendarDay(Date())
                    choice("Today", systemImage: "sun.max", today)
                    choice("Tomorrow", systemImage: "sunrise", today.adding(days: 1))
                    choice("Next Week", systemImage: "calendar.badge.clock", today.adding(days: 7))
                    Button("Pick Date…", systemImage: "calendar") { withAnimation { picking.toggle() } }
                    if picking {
                        DatePicker("Date", selection: $date, displayedComponents: .date)
                            .datePickerStyle(.graphical)
                        Button("Set Date") { apply(CalendarDay(date)) }
                    }
                    if task.due != nil {
                        Button("Clear", systemImage: "xmark.circle", role: .destructive) { apply(nil) }
                    }
                }
                .listRowBackground(Theme.surface)
            }
            .themedList()
            .navigationTitle("Due")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
            }
        }
        .presentationDetents([.medium, .large])
    }

    private func choice(_ title: String, systemImage: String, _ day: CalendarDay) -> some View {
        Button(title, systemImage: systemImage) { apply(day) }
    }

    private func apply(_ day: CalendarDay?) {
        store.setDue(task, day)
        dismiss()
    }
}
