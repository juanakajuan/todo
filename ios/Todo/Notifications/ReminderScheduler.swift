import Foundation
import SwiftData
import UserNotifications

/// Shows banners while the app is in the foreground too.
final class ForegroundPresenter: NSObject, UNUserNotificationCenterDelegate {
    func userNotificationCenter(
        _ center: UNUserNotificationCenter, willPresent notification: UNNotification
    ) async -> UNNotificationPresentationOptions {
        [.banner, .list, .sound]
    }
}

/// Applies `ReminderPlanner`'s plan to the system: removes our pending requests that are no
/// longer wanted, adds the wanted ones, and records the ledger. Runs after every save.
@MainActor
final class ReminderScheduler {
    private static let ledgerKey = "reminderLedger"

    private let center: UNUserNotificationCenter
    private let defaults: UserDefaults
    private let presenter = ForegroundPresenter()
    private var running = false
    private var rerun = false

    init(center: UNUserNotificationCenter = .current(), defaults: UserDefaults = .standard) {
        self.center = center
        self.defaults = defaults
        center.delegate = presenter
    }

    func refresh(from store: TodoStore, now: Date = .now) {
        guard !running else {
            rerun = true
            return
        }
        running = true
        Task {
            repeat {
                rerun = false
                await apply(tasks: dueTasks(in: store), now: Date.now)
            } while rerun
            running = false
        }
    }

    private func dueTasks(in store: TodoStore) -> [DueTask] {
        let tasks = (try? store.context.fetch(FetchDescriptor<TaskItem>())) ?? []
        let lists = (try? store.context.fetch(FetchDescriptor<TaskList>())) ?? []
        let names = Dictionary(
            uniqueKeysWithValues: lists.filter { !$0.deleted }.map { ($0.id, $0.name) })
        return tasks.compactMap { task in
            guard !task.deleted, !task.done, let due = task.dueAt else { return nil }
            return DueTask(
                id: task.id, title: task.title,
                listName: names[task.listID] ?? "Inbox", due: due)
        }
    }

    private func apply(tasks: [DueTask], now: Date) async {
        var settings = await center.notificationSettings()
        // The system asks once: only `.notDetermined` prompts, and only when a due date exists.
        if settings.authorizationStatus == .notDetermined, !tasks.isEmpty {
            _ = try? await center.requestAuthorization(options: [.alert, .sound])
            settings = await center.notificationSettings()
        }
        guard [.authorized, .provisional].contains(settings.authorizationStatus) else { return }

        let plan = ReminderPlanner.plan(tasks: tasks, now: now, ledger: loadLedger())
        let wanted = Set(plan.reminders.map(\.id))
        let stale = await center.pendingNotificationRequests()
            .map(\.identifier)
            .filter { $0.hasPrefix(ReminderPlanner.idPrefix) && !wanted.contains($0) }
        center.removePendingNotificationRequests(withIdentifiers: stale)

        for reminder in plan.reminders {
            let content = UNMutableNotificationContent()
            content.title = reminder.title
            content.body = reminder.body
            content.sound = .default
            let trigger: UNNotificationTrigger? = switch reminder.fire {
            case .now: nil
            case .at(let date):
                UNCalendarNotificationTrigger(
                    dateMatching: Calendar.current.dateComponents(
                        [.year, .month, .day, .hour, .minute], from: date),
                    repeats: false)
            }
            do {
                try await center.add(
                    UNNotificationRequest(identifier: reminder.id, content: content, trigger: trigger))
            } catch {
                return
            }
        }
        saveLedger(plan.ledger)
    }

    private func loadLedger() -> [String: Date] {
        let raw = defaults.dictionary(forKey: Self.ledgerKey) as? [String: Double] ?? [:]
        return raw.mapValues { Date(timeIntervalSince1970: $0) }
    }

    private func saveLedger(_ ledger: [String: Date]) {
        defaults.set(ledger.mapValues(\.timeIntervalSince1970), forKey: Self.ledgerKey)
    }
}
