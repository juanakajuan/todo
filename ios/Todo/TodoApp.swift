import SwiftData
import SwiftUI
import WidgetKit

@main
struct TodoApp: App {
    private let container: ModelContainer
    @State private var store: TodoStore
    @State private var sync: SyncService

    init() {
        let env = ProcessInfo.processInfo.environment
        let inMemory = env["TODO_IN_MEMORY"] != nil || env["XCTestConfigurationFilePath"] != nil
        let container = try! Storage.appContainer(inMemory: inMemory)
        let store = TodoStore(container: container)
        if !inMemory {
            let reminders = ReminderScheduler()
            store.didChange = { [unowned store] in
                WidgetCenter.shared.reloadAllTimelines()
                reminders.refresh(from: store)
            }
            reminders.refresh(from: store)
        }
        self.container = container
        _store = State(initialValue: store)
        _sync = State(initialValue: SyncService(store: store))
    }

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(store)
                .environment(sync)
                .modelContainer(container)
        }
    }
}

struct RootView: View {
    @Environment(TodoStore.self) private var store
    @Environment(SyncService.self) private var sync
    @Environment(\.scenePhase) private var scenePhase
    /// The app opens on Today, pushed over the lists screen so Back still reaches the lists.
    @State private var path: [ListRef] = [.today]

    var body: some View {
        NavigationStack(path: $path) {
            ListsView()
        }
        .preferredColorScheme(.dark)
        .tint(Theme.accent)
        .task(id: scenePhase) {
            guard scenePhase == .active else { return }
            store.reloadFromDisk()
            while !Task.isCancelled {
                await sync.sync()
                try? await Task.sleep(for: .seconds(30))
            }
        }
    }
}
