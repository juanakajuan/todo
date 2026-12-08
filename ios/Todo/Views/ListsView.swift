import SwiftData
import SwiftUI

enum ListRef: Hashable {
    case inbox
    case list(UUID)

    var id: UUID {
        switch self {
        case .inbox: TodoStore.inbox
        case .list(let id): id
        }
    }
}

struct ListsView: View {
    @Environment(TodoStore.self) private var store
    @Environment(SyncService.self) private var sync
    @Query private var allLists: [TaskList]
    @Query private var allTasks: [TaskItem]

    @State private var showingNewList = false
    @State private var showingSettings = false
    @State private var renaming: TaskList?
    @State private var pendingDelete: TaskList?
    @State private var draft = ""

    private var lists: [TaskList] { displayOrder(allLists.filter { !$0.deleted }) }

    private var openCounts: [UUID: Int] {
        let live = Set(lists.map(\.id))
        return allTasks.reduce(into: [:]) { counts, task in
            guard !task.deleted, !task.done else { return }
            counts[home(of: task.listID, liveLists: live), default: 0] += 1
        }
    }

    var body: some View {
        let counts = openCounts
        List {
            Section {
                NavigationLink(value: ListRef.inbox) {
                    row("Inbox", systemImage: "tray", count: counts[TodoStore.inbox] ?? 0)
                }
                .listRowBackground(Theme.surface)
                ForEach(lists) { list in
                    NavigationLink(value: ListRef.list(list.id)) {
                        row(list.name, systemImage: "list.bullet", count: counts[list.id] ?? 0)
                    }
                    .listRowBackground(Theme.surface)
                    .contextMenu {
                        renameButton(list)
                        deleteButton(list)
                    }
                    .swipeActions(edge: .trailing, allowsFullSwipe: false) {
                        deleteButton(list)
                        renameButton(list).tint(Theme.accent)
                    }
                }
            }
        }
        .themedList()
        .navigationTitle("Lists")
        .navigationDestination(for: ListRef.self) { TaskListView(ref: $0) }
        .refreshable { await sync.sync() }
        .toolbar {
            ToolbarItem(placement: .topBarLeading) {
                Button("Settings", systemImage: "gearshape") { showingSettings = true }
                    .accessibilityIdentifier("settings")
            }
            ToolbarItem(placement: .topBarTrailing) {
                Button("New List", systemImage: "plus") {
                    draft = ""
                    showingNewList = true
                }
                .accessibilityIdentifier("addList")
            }
            ToolbarItem(placement: .bottomBar) { SyncStatusLabel() }
        }
        .alert("New List", isPresented: $showingNewList) {
            TextField("Name", text: $draft)
            Button("Cancel", role: .cancel) {}
            Button("Create") { store.addList(name: draft) }
                .disabled(draftIsBlank)
        }
        .alert("Rename List", isPresented: renamingBinding) {
            TextField("Name", text: $draft)
            Button("Cancel", role: .cancel) {}
            Button("Rename") { if let list = renaming { store.rename(list, to: draft) } }
                .disabled(draftIsBlank)
        }
        .confirmationDialog(
            "Delete “\(pendingDelete?.name ?? "")”?", isPresented: deleteBinding,
            titleVisibility: .visible
        ) {
            Button("Delete List and Tasks", role: .destructive) {
                if let list = pendingDelete { store.delete(list) }
            }
        } message: {
            Text("Its tasks are deleted too.")
        }
        .sheet(isPresented: $showingSettings) { SettingsView() }
    }

    // Swipe and long-press offer the same actions, so either gesture finds them all.
    private func renameButton(_ list: TaskList) -> some View {
        Button("Rename", systemImage: "pencil") {
            draft = list.name
            renaming = list
        }
    }

    private func deleteButton(_ list: TaskList) -> some View {
        Button("Delete", systemImage: "trash", role: .destructive) { pendingDelete = list }
    }

    private func row(_ title: String, systemImage: String, count: Int) -> some View {
        HStack {
            Label(title, systemImage: systemImage).foregroundStyle(Theme.text)
            Spacer()
            if count > 0 {
                Text("\(count)").foregroundStyle(Theme.textMuted).monospacedDigit()
            }
        }
    }

    private var draftIsBlank: Bool { draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    private var renamingBinding: Binding<Bool> {
        Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } })
    }

    private var deleteBinding: Binding<Bool> {
        Binding(get: { pendingDelete != nil }, set: { if !$0 { pendingDelete = nil } })
    }
}

/// "Offline", "Synced 2 min. ago" and so on: informative, never blocking.
struct SyncStatusLabel: View {
    @Environment(SyncService.self) private var sync

    var body: some View {
        TimelineView(.periodic(from: .now, by: 15)) { context in
            Text(text(at: context.date))
                .font(.footnote)
                .foregroundStyle(Theme.textMuted)
                .accessibilityIdentifier("syncStatus")
        }
    }

    private func text(at now: Date) -> String {
        switch sync.status {
        case .localOnly: return "Local only"
        case .syncing: return "Syncing…"
        case .offline: return "Offline"
        case .synced(let date):
            guard now.timeIntervalSince(date) > 10 else { return "Synced just now" }
            let formatter = RelativeDateTimeFormatter()
            formatter.unitsStyle = .short
            return "Synced " + formatter.localizedString(for: date, relativeTo: now)
        }
    }
}
