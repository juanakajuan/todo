import Foundation
import SwiftData
import Testing

@testable import Todo

/// Stands in for the Rust server: merges what it is sent and returns everything it holds.
private final class FakeServer: @unchecked Sendable {
    private let lock = NSLock()
    private var tasks: [WireID: WireTask] = [:]
    private var lists: [WireID: WireList] = [:]
    var failing = false
    var requests = 0

    func exchange(_ incoming: Snapshot) throws -> Snapshot {
        lock.lock()
        defer { lock.unlock() }
        requests += 1
        if failing { throw SyncFailure(statusCode: 500) }
        for task in incoming.tasks {
            tasks[task.id] = tasks[task.id].map { $0.merged(with: task) } ?? task
        }
        for list in incoming.lists {
            lists[list.id] = lists[list.id].map { $0.merged(with: list) } ?? list
        }
        return Snapshot(tasks: Array(tasks.values), lists: Array(lists.values))
    }
}

@MainActor
@Suite struct SyncTests {
    private func replica(_ server: FakeServer, now: @escaping () -> Date = Date.init) throws
        -> (TodoStore, SyncService)
    {
        let store = try makeStore(now: now)
        let service = SyncService(store: store, now: now) { { try server.exchange($0) } }
        return (store, service)
    }

    @Test func twoReplicasConvergeThroughTheServer() async throws {
        let server = FakeServer()
        var clock = Date(timeIntervalSince1970: 1_800_000_000)
        let (a, syncA) = try replica(server, now: { clock })
        let (b, syncB) = try replica(server, now: { clock })

        let list = try #require(a.addList(name: "Home"))
        _ = a.addTask(title: "milk", in: list.id)
        await syncA.sync()
        await syncB.sync()
        #expect(try b.snapshot().lists.map(\.name) == ["Home"])

        clock += 10
        let milk = try #require(try b.context.fetch(FetchDescriptor<TaskItem>()).first)
        b.setDone(milk, true)
        await syncB.sync()
        await syncA.sync()
        #expect(try a.snapshot().tasks.map(\.done) == [true])
        #expect(try a.snapshot() .tasks == b.snapshot().tasks)
    }

    @Test func offlineKeepsLocalEditsAndRecovers() async throws {
        let server = FakeServer()
        let (store, service) = try replica(server)
        server.failing = true
        _ = store.addTask(title: "kept", in: TodoStore.inbox)
        await service.sync()
        #expect(service.status == .offline(lastSynced: nil))
        #expect(try store.snapshot().tasks.count == 1)

        server.failing = false
        await service.sync()
        guard case .synced = service.status else {
            Issue.record("expected synced, got \(service.status)")
            return
        }
        #expect(try server.exchange(Snapshot()).tasks.count == 1)
    }

    @Test func noServerMeansLocalOnlyAndNoRequests() async throws {
        let store = try makeStore()
        let service = SyncService(store: store) { nil }
        _ = store.addTask(title: "x", in: TodoStore.inbox)
        await service.sync()
        #expect(service.status == .localOnly)
    }

    @Test func editsPushAfterTheDebounce() async throws {
        let server = FakeServer()
        let (store, service) = try replica(server)
        defer { withExtendedLifetime(service) {} }
        _ = store.addTask(title: "a", in: TodoStore.inbox)
        _ = store.addTask(title: "b", in: TodoStore.inbox)
        #expect(server.requests == 0)
        try await Task.sleep(for: .seconds(2))
        #expect(server.requests == 1)
    }

    @Test func serverURLNormalisation() {
        #expect(ServerConfig.normalize("")?.absoluteString == nil)
        #expect(ServerConfig.normalize("  ")?.absoluteString == nil)
        #expect(ServerConfig.normalize("host:8787")?.absoluteString == "http://host:8787")
        #expect(ServerConfig.normalize("http://host:8787/")?.absoluteString == "http://host:8787")
        #expect(ServerConfig.normalize("https://h.example")?.absoluteString == "https://h.example")
    }

    @Test func savingTheURLReportsOnlyRealChanges() throws {
        let defaults = try #require(UserDefaults(suiteName: "SyncTests.\(UUID())"))
        #expect(!ServerConfig.save("  ", defaults: defaults), "empty over nothing is no change")
        #expect(ServerConfig.save(" host:8787\n", defaults: defaults))
        #expect(defaults.string(forKey: ServerConfig.defaultsKey) == "host:8787")
        #expect(!ServerConfig.save("host:8787", defaults: defaults))
        #expect(ServerConfig.save("", defaults: defaults))
        #expect(ServerConfig.current(environment: [:], defaults: defaults) == nil)
    }

    @Test func environmentOverridesSavedURL() throws {
        let defaults = try #require(UserDefaults(suiteName: "SyncTests.\(UUID())"))
        defaults.set("saved:1", forKey: ServerConfig.defaultsKey)
        #expect(ServerConfig.current(environment: [:], defaults: defaults)?.absoluteString == "http://saved:1")
        #expect(
            ServerConfig.current(environment: [ServerConfig.overrideKey: "over:2"], defaults: defaults)?
                .absoluteString == "http://over:2")
    }
}
