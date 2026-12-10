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

/// Name, emoji and colour of a list. Like Edit Task it holds a draft: only Cancel or Save close
/// a changed one.
struct EditListSheet: View {
    let list: TaskList

    @Environment(TodoStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var name: String
    @State private var emoji: String
    @State private var color: ListColor?

    init(list: TaskList) {
        self.list = list
        _name = State(initialValue: list.name)
        _emoji = State(initialValue: list.emoji ?? "")
        _color = State(initialValue: list.color)
    }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Name", text: $name).accessibilityIdentifier("listName")
                    TextField("Emoji", text: $emoji)
                        .accessibilityIdentifier("listEmoji")
                        // One Character, so a flag or a family still fits.
                        .onChange(of: emoji) { _, new in
                            let one = normalizedEmoji(new) ?? ""
                            if one != new { emoji = one }
                        }
                }
                .listRowBackground(Theme.surface)
                Section("Colour") {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 14) {
                            swatch(nil)
                            ForEach(ListColor.allCases, id: \.self) { swatch($0) }
                        }
                        .padding(.vertical, 4)
                    }
                }
                .listRowBackground(Theme.surface)
            }
            .themedList()
            .navigationTitle("Edit List")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        store.edit(list, name: name, emoji: emoji, color: color)
                        dismiss()
                    }
                    .disabled(name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
        }
        .presentationDetents([.medium])
        .interactiveDismissDisabled(hasChanges)
    }

    private var hasChanges: Bool {
        name != list.name || normalizedEmoji(emoji) != list.emoji || color != list.color
    }

    private func swatch(_ option: ListColor?) -> some View {
        let label = option.map { $0.rawValue.capitalized } ?? "None"
        return Button {
            color = option
        } label: {
            ZStack {
                if let option {
                    Circle().fill(Theme.list(option))
                } else {
                    Circle().strokeBorder(Theme.textMuted, lineWidth: 1.5)
                    Image(systemName: "slash.circle").foregroundStyle(Theme.textMuted)
                }
                if color == option {
                    Circle().strokeBorder(Theme.text, lineWidth: 2).padding(-4)
                }
            }
            .frame(width: 28, height: 28)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
        .accessibilityAddTraits(color == option ? .isSelected : [])
        .accessibilityIdentifier("color-\(option?.rawValue ?? "none")")
    }
}
