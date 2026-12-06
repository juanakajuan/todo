import Foundation

/// Identifiers of our pending local notifications. Shared so the widget's intent can drop a
/// task's reminders without the planner.
enum ReminderID {
    static let prefix = "todo."

    /// Every individual reminder of a task starts with this; the due date and a stamp follow.
    static func taskPrefix(_ id: UUID) -> String {
        "\(prefix)task.\(id.uuidString.lowercased())."
    }
}
