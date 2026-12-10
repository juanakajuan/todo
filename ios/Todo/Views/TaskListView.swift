import SwiftData
import SwiftUI

struct TaskListView: View {
    let ref: ListRef

    @Environment(TodoStore.self) private var store
    @Environment(SyncService.self) private var sync
    @Environment(\.dismiss) private var dismiss
    @Query private var allLists: [TaskList]
    @Query private var allTasks: [TaskItem]

    @State private var draft = ""
    @State private var today = CalendarDay(Date())
    @State private var editing: TaskItem?
    @State private var dueTarget: TaskItem?
    @State private var editingList: TaskList?
    @State private var pendingDelete: TaskList?
    /// The Add task row at the end of the list is open as the new-task field.
    @State private var adding = false
    @FocusState private var quickAddFocused: Bool

    private var liveLists: [TaskList] { allLists.filter { !$0.deleted } }

    private var title: String {
        switch ref {
        case .today: "Today"
        case .inbox: "Inbox"
        case .list: currentList?.title ?? "List"
        }
    }

    /// The stored list this view shows. Nil for Today and Inbox, which have no list actions.
    private var currentList: TaskList? {
        guard case .list(let id) = ref else { return nil }
        return liveLists.first { $0.id == id }
    }

    private var tasks: [TaskItem] {
        if ref == .today { return dueNow(allTasks, today: today) }
        let live = Set(liveLists.map(\.id))
        return displayOrder(
            allTasks.filter { !$0.deleted && home(of: $0.listID, liveLists: live) == ref.id })
    }

    var body: some View {
        let tasks = tasks
        // Redraws each minute, so a timed task turns overdue when its time passes.
        TimelineView(.everyMinute) { timeline in
            list(tasks, now: timeline.date)
        }
        .tracksToday($today)
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.large)
        .refreshable { await sync.sync() }
        .toolbar {
            if adding {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { quickAddFocused = false }
                        .accessibilityIdentifier("doneAdding")
                }
            } else {
                ToolbarItem(placement: .topBarTrailing) { viewMenu(tasks) }
            }
        }
        .sheet(item: $editing) { EditTaskSheet(task: $0) }
        .sheet(item: $dueTarget) { DueSheet(task: $0) }
        .sheet(item: $editingList) { EditListSheet(list: $0) }
        .confirmsListDelete($pendingDelete)
        .onChange(of: exists) { _, exists in
            if !exists { dismiss() }
        }
    }

    private func list(_ tasks: [TaskItem], now: Date) -> some View {
        let live = Set(liveLists.map(\.id))
        return List {
            Section {
                ForEach(tasks) { task in
                    TaskRow(
                        task: task, now: now,
                        list: badge(for: task, live: live),
                        onToggle: { toggle(task) }, onEdit: { editing = task })
                        .listRowBackground(Theme.surface)
                        .contextMenu {
                            doneButton(task)
                            dueButton(task)
                            Button("Edit", systemImage: "square.and.pencil") { editing = task }
                            Divider()
                            deleteButton(task)
                        }
                        .swipeActions(edge: .leading, allowsFullSwipe: true) {
                            doneButton(task).tint(Theme.accent)
                        }
                        .swipeActions(edge: .trailing, allowsFullSwipe: true) {
                            deleteButton(task).tint(Theme.danger)
                            dueButton(task).tint(Theme.warning)
                        }
                }
                addRow.listRowBackground(Theme.surface)
            } header: {
                if ref == .today {
                    Text("✓ \(tasks.count) \(tasks.count == 1 ? "task" : "tasks")")
                        .font(.subheadline)
                        .foregroundStyle(Theme.textMuted)
                        .textCase(nil)
                        .accessibilityIdentifier("todaySummary")
                }
            }
        }
        .themedList()
    }

    /// The "…" menu: list actions for a stored list, then actions every view has.
    private func viewMenu(_ tasks: [TaskItem]) -> some View {
        let done = tasks.filter(\.done)
        return Menu {
            if let list = currentList {
                Section {
                    Button("Edit List", systemImage: "pencil") { editingList = list }
                    Button("Delete List", systemImage: "trash", role: .destructive) {
                        pendingDelete = list
                    }
                }
            }
            Button("Sync Now", systemImage: "arrow.triangle.2.circlepath") {
                Task { await sync.sync() }
            }
            .disabled(sync.status == .localOnly)
            Button("Delete Completed Tasks", systemImage: "checkmark.circle") {
                store.delete(done)
            }
            .disabled(done.isEmpty)
        } label: {
            Label("More", systemImage: "ellipsis")
        }
        .accessibilityIdentifier("viewMenu")
    }

    /// Inbox and Today are built in and always exist; a list goes away when it is deleted.
    private var exists: Bool {
        switch ref {
        case .today, .inbox: true
        case .list(let id): liveLists.contains { $0.id == id }
        }
    }

    /// Today gathers every list, so it names each row's list; a list view names none of its own.
    private func badge(for task: TaskItem, live: Set<UUID>) -> ListBadge? {
        let homeID = home(of: task.listID, liveLists: live)
        guard let id = listLabel(home: homeID, viewing: ref == .today ? nil : ref.id) else {
            return nil
        }
        if id == WireID.inbox.uuid { return .inbox }
        return .list(title: liveLists.first { $0.id == id }?.title ?? "")
    }

    /// The last row of every list: an accent plus and a muted "Add task". A tap turns it into
    /// the new-task field in place; it closes when the field loses focus, as Done does.
    @ViewBuilder
    private var addRow: some View {
        if adding {
            HStack(spacing: 12) {
                addIcon
                TextField("Task name", text: $draft)
                    .focused($quickAddFocused)
                    .submitLabel(.done)
                    .onSubmit(submit)
                    .accessibilityIdentifier("quickAdd")
                    .onAppear { quickAddFocused = true }
            }
            .listRowSeparatorTint(Theme.border)
            .onChange(of: quickAddFocused) { _, focused in
                if !focused { adding = false }
            }
        } else {
            Button {
                adding = true
            } label: {
                HStack(spacing: 12) {
                    addIcon
                    Text("Add task").foregroundStyle(Theme.textMuted)
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("addTask")
            .listRowSeparatorTint(Theme.border)
        }
    }

    /// A plus in the space a task row's checkbox takes, so "Add task" lines up with the titles.
    private var addIcon: some View {
        Image(systemName: "circle")
            .font(.title2)
            .hidden()
            .overlay {
                Image(systemName: "plus")
                    .font(.title3.weight(.medium))
                    .foregroundStyle(Theme.accent)
            }
    }

    private func submit() {
        // A task added in Today goes to Inbox and is due today, so it stays in view.
        store.addTask(title: draft, in: ref.id, due: ref == .today ? today : nil)
        draft = ""
        // Return dismisses the keyboard by default; keep it up for the next task.
        quickAddFocused = true
    }

    // Swipe and long-press offer the same actions, so either gesture finds them all.
    private func doneButton(_ task: TaskItem) -> some View {
        Button(
            task.done ? "Undo" : "Done",
            systemImage: task.done ? "arrow.uturn.backward" : "checkmark"
        ) { toggle(task) }
    }

    private func dueButton(_ task: TaskItem) -> some View {
        Button("Due", systemImage: "calendar") { dueTarget = task }
    }

    private func deleteButton(_ task: TaskItem) -> some View {
        Button("Delete", systemImage: "trash", role: .destructive) { store.delete(task) }
    }

    private func toggle(_ task: TaskItem) {
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        store.setDone(task, !task.done)
    }
}

struct TaskRow: View {
    let task: TaskItem
    let now: Date
    var list: ListBadge?
    let onToggle: () -> Void
    let onEdit: () -> Void

    private var notesLine: String { NotesPreview.firstLine(task.notes) }
    private var due: DueLabel? { task.dueAt.map { dueLabel(for: $0, now: now) } }

    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            Button(action: onToggle) {
                Image(systemName: task.done ? "checkmark.circle.fill" : "circle")
                    .font(.title2)
                    .foregroundStyle(task.done ? Theme.accent : Theme.textMuted)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(task.done ? "Mark not done" : "Mark done")

            VStack(alignment: .leading, spacing: 3) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(task.title)
                        .strikethrough(task.done)
                        .foregroundStyle(task.done ? Theme.textMuted : Theme.text)
                    Spacer(minLength: 0)
                    if task.priority != .none {
                        Image(systemName: "flag.fill")
                            .font(.caption)
                            .foregroundStyle(Theme.flag(task.priority))
                            .accessibilityLabel("\(task.priority.rawValue) priority")
                    }
                }
                if !notesLine.isEmpty {
                    Text(NotesPreview.attributed(notesLine))
                        .font(.subheadline)
                        .foregroundStyle(Theme.textMuted)
                        .lineLimit(1)
                }
                if due != nil || list != nil {
                    HStack(spacing: 8) {
                        if let due {
                            HStack(spacing: 4) {
                                Label(due.text, systemImage: "calendar")
                                    .labelStyle(MetaLabelStyle())
                                    .foregroundStyle(color(due.urgency))
                                if let recurrence = task.recurrence {
                                    Image(systemName: "repeat")
                                        .foregroundStyle(Theme.success)
                                        .accessibilityLabel("Repeats \(recurrence.title.lowercased())")
                                }
                            }
                        }
                        Spacer(minLength: 0)
                        if let list { listLabelView(list) }
                    }
                    .font(.caption)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            // The divider starts at the title, not under the checkbox.
            .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
        }
        .contentShape(Rectangle())
        .onTapGesture(perform: onEdit)
        .listRowSeparatorTint(Theme.border)
    }

    @ViewBuilder
    private func listLabelView(_ badge: ListBadge) -> some View {
        switch badge {
        case .inbox:
            Label("Inbox", systemImage: "tray")
                .labelStyle(MetaLabelStyle())
                .foregroundStyle(Theme.textMuted)
        case .list(let title):
            Text("#\(title)").foregroundStyle(Theme.textMuted)
        }
    }

    private func color(_ urgency: Urgency) -> Color {
        task.done ? Theme.textMuted : Theme.due(urgency)
    }
}

/// An icon snug against its text, for a row's metadata line.
private struct MetaLabelStyle: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 4) {
            configuration.icon
            configuration.title
        }
    }
}
