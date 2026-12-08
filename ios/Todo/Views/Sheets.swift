import SwiftUI

struct EditTaskSheet: View {
    let task: TaskItem

    @Environment(TodoStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var title: String
    @State private var notes: String
    @State private var due: CalendarDay?
    @State private var priority: Priority

    init(task: TaskItem) {
        self.task = task
        _title = State(initialValue: task.title)
        _notes = State(initialValue: task.notes)
        _due = State(initialValue: task.due)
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
                    Picker("Priority", selection: $priority) {
                        ForEach(Priority.allCases, id: \.self) { Text($0.rawValue.capitalized) }
                    }
                    .pickerStyle(.segmented)
                }
                .listRowBackground(Theme.surface)
                DuePicker(due: $due)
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
        .presentationDetents([.large])
        // Swiping down would drop the edits, so only Cancel or Save close a changed draft.
        .interactiveDismissDisabled(hasChanges)
    }

    private var hasChanges: Bool {
        title != task.title || notes != task.notes || due != task.due || priority != task.priority
    }

    private func save() {
        store.update(
            task, title: title, notes: notes, due: due, priority: priority)
        dismiss()
    }
}

struct DueSheet: View {
    let task: TaskItem

    @Environment(TodoStore.self) private var store
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                DuePicker(due: Binding(get: { task.due }, set: apply))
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

    private func apply(_ day: CalendarDay?) {
        store.setDue(task, day)
        dismiss()
    }
}
