import Foundation
import Observation

/// Where the server is. Never hard-coded: it is a tailnet hostname the user types in Settings.
enum ServerConfig {
    static let defaultsKey = "serverURL"
    /// `TODO_SERVER_URL` wins over the saved value, as an environment variable (simctl launch)
    /// or a `-TODO_SERVER_URL` launch argument.
    static let overrideKey = "TODO_SERVER_URL"

    static func current(
        environment: [String: String] = ProcessInfo.processInfo.environment,
        defaults: UserDefaults = .standard
    ) -> URL? {
        let text = environment[overrideKey] ?? defaults.string(forKey: overrideKey)
            ?? defaults.string(forKey: defaultsKey)
        return text.flatMap(normalize)
    }

    static func isOverridden(
        environment: [String: String] = ProcessInfo.processInfo.environment,
        defaults: UserDefaults = .standard
    ) -> Bool {
        environment[overrideKey] != nil || defaults.string(forKey: overrideKey) != nil
    }

    /// Stores what the user typed in Settings, trimmed. Returns whether the saved value changed.
    @discardableResult
    static func save(_ text: String, defaults: UserDefaults = .standard) -> Bool {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard text != defaults.string(forKey: defaultsKey) ?? "" else { return false }
        defaults.set(text, forKey: defaultsKey)
        return true
    }

    /// `host:8787` and `http://host:8787/` both become `http://host:8787`. Empty is local-only.
    static func normalize(_ text: String) -> URL? {
        var text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return nil }
        if !text.contains("://") { text = "http://" + text }
        while text.hasSuffix("/") { text.removeLast() }
        guard let url = URL(string: text), url.host() != nil else { return nil }
        return url
    }
}

enum SyncStatus: Equatable {
    case localOnly
    case syncing
    case synced(Date)
    case offline(lastSynced: Date?)
}

struct SyncFailure: Error {
    var statusCode: Int
}

/// `PUT {server}/sync` with the whole snapshot; the response is the merged whole.
struct HTTPTransport: Sendable {
    var baseURL: URL

    func exchange(_ snapshot: Snapshot) async throws -> Snapshot {
        var request = URLRequest(url: baseURL.appending(path: "sync"), timeoutInterval: 10)
        request.httpMethod = "PUT"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONEncoder().encode(snapshot)
        let (data, response) = try await URLSession.shared.data(for: request)
        if let http = response as? HTTPURLResponse, !(200..<300).contains(http.statusCode) {
            throw SyncFailure(statusCode: http.statusCode)
        }
        return try JSONDecoder().decode(Snapshot.self, from: data)
    }
}

/// Pushes local state and merges the server's answer. Failures only change `status`; the UI
/// always works from the local copy.
@MainActor
@Observable
final class SyncService {
    typealias Exchange = @Sendable (Snapshot) async throws -> Snapshot

    private(set) var status: SyncStatus = .localOnly
    private(set) var lastSynced: Date?

    private let store: TodoStore
    private let exchange: () -> Exchange?
    private let now: () -> Date
    private var running = false
    private var rerun = false
    private var debounce: Task<Void, Never>?

    /// `exchange` is asked for a fresh transport on each run so a changed server URL applies
    /// immediately; nil means local-only.
    init(store: TodoStore, now: @escaping () -> Date = Date.init, exchange: @escaping () -> Exchange?) {
        self.store = store
        self.now = now
        self.exchange = exchange
        store.didEdit = { [weak self] in self?.scheduleSync() }
    }

    convenience init(store: TodoStore) {
        self.init(store: store) {
            ServerConfig.current().map { url in
                let transport = HTTPTransport(baseURL: url)
                return { try await transport.exchange($0) }
            }
        }
    }

    /// Waits a second so a burst of edits becomes one request.
    func scheduleSync() {
        debounce?.cancel()
        debounce = Task { [weak self] in
            try? await Task.sleep(for: .seconds(1))
            guard !Task.isCancelled else { return }
            await self?.sync()
        }
    }

    func sync() async {
        guard exchange() != nil else {
            status = .localOnly
            return
        }
        // An edit that lands mid-request is picked up by one more pass, not dropped.
        guard !running else {
            rerun = true
            return
        }
        running = true
        defer { running = false }
        repeat {
            rerun = false
            guard let exchange = exchange() else {
                status = .localOnly
                return
            }
            status = .syncing
            do {
                let remote = try await exchange(try store.snapshot())
                try store.merge(remote)
                lastSynced = now()
                status = .synced(lastSynced!)
            } catch {
                status = .offline(lastSynced: lastSynced)
            }
        } while rerun
    }
}
