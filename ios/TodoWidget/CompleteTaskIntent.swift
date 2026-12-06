import AppIntents
import SwiftData
import UserNotifications
import WidgetKit

/// The widget row's checkbox. Runs in the widget extension and writes the shared store; the
/// app picks the change up and pushes it on its next sync.
struct CompleteTaskIntent: AppIntent {
    static let title: LocalizedStringResource = "Complete Task"
    static let isDiscoverable = false

    @Parameter(title: "Task") var taskID: String

    init() {}

    init(taskID: UUID) {
        self.taskID = taskID.uuidString
    }

    func perform() async throws -> some IntentResult {
        guard let id = UUID(uuidString: taskID) else { return .result() }
        let context = ModelContext(try Storage.widgetContainer())
        guard try TaskItem.complete(id: id, in: context, at: Timestamp(.now)) != nil else {
            return .result()
        }
        let center = UNUserNotificationCenter.current()
        let pending = await center.pendingNotificationRequests().map(\.identifier)
        center.removePendingNotificationRequests(
            withIdentifiers: pending.filter { $0.hasPrefix(ReminderID.taskPrefix(id)) })
        WidgetCenter.shared.reloadAllTimelines()
        return .result()
    }
}
