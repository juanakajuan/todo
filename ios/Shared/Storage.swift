import Foundation
import SwiftData

/// The SwiftData store lives in the App Group container so the widget reads the app's database.
enum Storage {
    static let appGroup = "group.com.juanakajuan.todo"

    private static var schema: Schema { Schema([TaskItem.self, TaskList.self]) }

    /// SwiftData's default location, where 4a kept the database.
    static var legacyURL: URL {
        ModelConfiguration(schema: schema).url
    }

    /// nil when the group container is unavailable (a build signed without the entitlement).
    static var groupStoreURL: URL? {
        FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: appGroup)?
            .appending(path: "Library/Application Support/todo.store")
    }

    /// Copies a 4a database into the group store, only when the group store does not exist yet.
    static func migrateLegacyStore(
        from legacy: URL, to group: URL, fileManager: FileManager = .default
    ) throws {
        guard !fileManager.fileExists(atPath: group.path),
            fileManager.fileExists(atPath: legacy.path)
        else { return }
        try fileManager.createDirectory(
            at: group.deletingLastPathComponent(), withIntermediateDirectories: true)
        for suffix in ["", "-wal", "-shm"] {
            let source = URL(filePath: legacy.path + suffix)
            guard fileManager.fileExists(atPath: source.path) else { continue }
            try fileManager.copyItem(at: source, to: URL(filePath: group.path + suffix))
        }
    }

    static func appContainer(inMemory: Bool) throws -> ModelContainer {
        if inMemory {
            return try ModelContainer(
                for: schema, configurations: ModelConfiguration(isStoredInMemoryOnly: true))
        }
        guard let group = groupStoreURL else {
            return try ModelContainer(for: schema, configurations: ModelConfiguration(schema: schema))
        }
        try? migrateLegacyStore(from: legacyURL, to: group)
        try? FileManager.default.createDirectory(
            at: group.deletingLastPathComponent(), withIntermediateDirectories: true)
        return try ModelContainer(
            for: schema, configurations: ModelConfiguration(schema: schema, url: group))
    }

    /// The widget extension's handle on the app's database. The timeline only reads; the
    /// complete-task intent writes through it, and SQLite arbitrates between the two processes.
    static func widgetContainer() throws -> ModelContainer {
        let url = groupStoreURL ?? legacyURL
        return try ModelContainer(
            for: schema, configurations: ModelConfiguration(schema: schema, url: url))
    }
}
