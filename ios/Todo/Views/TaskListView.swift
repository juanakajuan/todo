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
    @FocusState private var quickAddFocused: Bool

    private var liveLists: [TaskList] { allLists.filter { !$0.deleted } }

    private var title: String {
        switch ref {
        case .today: "Today"
        case .inbox: "Inbox"
        case .list(let id): liveLists.first { $0.id == id }?.name ?? "List"
        }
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
        .overlay {
            if tasks.isEmpty {
                ContentUnavailableView("No Tasks", systemImage: "checklist")
            }
        }
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.large)
        .refreshable { await sync.sync() }
        .safeAreaInset(edge: .bottom) { quickAdd }
        .sheet(item: $editing) { EditTaskSheet(task: $0) }
        .sheet(item: $dueTarget) { DueSheet(task: $0) }
        .onChange(of: exists) { _, exists in
            if !exists { dismiss() }
        }
    }

    private func list(_ tasks: [TaskItem], now: Date) -> some View {
        List {
            Section {
                ForEach(tasks) { task in
                    TaskRow(task: task, now: now, onToggle: { toggle(task) }, onEdit: { editing = task })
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

    /// Inbox and Today are built in and always exist; a list goes away when it is deleted.
    private var exists: Bool {
        switch ref {
        case .today, .inbox: true
        case .list(let id): liveLists.contains { $0.id == id }
        }
    }

    private var quickAdd: some View {
        HStack(spacing: 10) {
            Image(systemName: "plus.circle.fill").foregroundStyle(Theme.accent).font(.title3)
            TextField("New task", text: $draft)
                .focused($quickAddFocused)
                .submitLabel(.send)
                .onSubmit(submit)
                .accessibilityIdentifier("quickAdd")
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .background(Theme.surface, in: Capsule())
        .overlay(Capsule().stroke(Theme.border))
        .padding(.horizontal)
        .padding(.vertical, 8)
        .background(.bar)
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
    let onToggle: () -> Void
    let onEdit: () -> Void

    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            Button(action: onToggle) {
                Image(systemName: task.done ? "checkmark.circle.fill" : "circle")
                    .font(.title2)
                    .foregroundStyle(task.done ? Theme.accent : Theme.textMuted)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(task.done ? "Mark not done" : "Mark done")

            VStack(alignment: .leading, spacing: 2) {
                Text(task.title)
                    .strikethrough(task.done)
                    .foregroundStyle(task.done ? Theme.textMuted : Theme.text)
                if let due = task.dueAt {
                    let label = dueLabel(for: due, now: now)
                    Text(label.text)
                        .font(.caption)
                        .foregroundStyle(color(label.urgency))
                }
            }
            Spacer(minLength: 0)
            if task.priority != .none {
                Image(systemName: "flag.fill")
                    .font(.caption)
                    .foregroundStyle(Theme.flag(task.priority))
                    .accessibilityLabel("\(task.priority.rawValue) priority")
            }
        }
        .contentShape(Rectangle())
        .onTapGesture(perform: onEdit)
    }

    private func color(_ urgency: Urgency) -> Color {
        task.done ? Theme.textMuted : Theme.due(urgency)
    }
}
