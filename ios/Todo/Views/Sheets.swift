import SwiftUI

struct EditTaskSheet: View {
    let task: TaskItem

    @Environment(TodoStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var title: String
    @State private var notes: String
    @State private var due: Due?
    @State private var recurrence: Repeat?
    @State private var priority: Priority

    init(task: TaskItem) {
        self.task = task
        _title = State(initialValue: task.title)
        _notes = State(initialValue: task.notes)
        _due = State(initialValue: task.dueAt)
        _recurrence = State(initialValue: task.recurrence)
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
                DuePicker(due: $due, recurrence: $recurrence)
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
        title != task.title || notes != task.notes || due != task.dueAt
            || (due == nil ? nil : recurrence) != task.recurrence || priority != task.priority
    }

    private func save() {
        store.update(
            task, title: title, notes: notes, due: due, recurrence: recurrence, priority: priority)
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
                DuePicker(
                    due: Binding(get: { task.dueAt }, set: { store.setDue(task, $0) }),
                    recurrence: Binding(get: { task.recurrence }, set: { store.setRepeat(task, $0) }),
                    onPickDay: { dismiss() })
            }
            .themedList()
            .navigationTitle("Due")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                // Every pick applies at once, so there is nothing to cancel.
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
        .presentationDetents([.medium, .large])
    }
}
