import AppIntents
import Foundation

/// What the widgets know: written by the app whenever it learns something, read when a widget draws.
struct Glance: Codable, Equatable {
    struct Server: Codable, Hashable {
        var computer: String
        var id: String
        var computerName: String
        var name: String
        var state: String
        var players: [String]
        /// Its computer could be reached.
        var here: Bool
        /// Minecraft's rules were agreed to, so it can be started.
        var agreed: Bool
        var key: String { "\(computer)/\(id)" }
        var on: Bool { here && state == "running" }
        var busy: Bool { here && ["preparing", "starting", "stopping"].contains(state) }
    }
    struct Friend: Codable, Hashable {
        var name: String
        var face: String?
        var on: Bool
        var doing: String
    }

    var servers: [Server] = []
    /// The one Home is about.
    var main: String?
    var friends: [Friend] = []
    var friendsOn = false
    var waiting = 0
    var at = Date.now

    func server(_ key: String?) -> Server? { servers.first { $0.key == key } ?? servers.first { $0.key == main } ?? servers.first }

    func says(the same: Glance) -> Bool {
        var same = same
        same.at = at
        return self == same
    }

    static let group = "group.app.wisp.phone"
    private static var file: URL? { FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)?.appending(path: "glance.json") }
    static func read() -> Glance? {
        guard let file, let data = try? Data(contentsOf: file) else { return nil }
        return try? JSONDecoder().decode(Glance.self, from: data)
    }
    func write() {
        guard let file = Self.file, let data = try? JSONEncoder().encode(self) else { return }
        try? data.write(to: file, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
    }
}

/// A server, to pick for a widget or in Shortcuts.
struct ServerChoice: AppEntity {
    let id: String
    let name: String
    let computer: String
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Server"
    static let defaultQuery = Servers()
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(name)", subtitle: "\(computer)") }

    init(_ server: Glance.Server) {
        id = server.key
        name = server.name
        computer = server.computerName
    }

    struct Servers: EntityQuery {
        func entities(for ids: [String]) async throws -> [ServerChoice] { all.filter { ids.contains($0.id) } }
        func suggestedEntities() async throws -> [ServerChoice] { all }
        private var all: [ServerChoice] { (Glance.read()?.servers ?? []).map(ServerChoice.init) }
    }
}

/// Starts a server without opening the app. The system runs it in the app's own process, out of sight.
struct StartServer: LiveActivityIntent {
    static let title: LocalizedStringResource = "Start a server"
    static let description = IntentDescription("Starts one of your servers. Its computer has to be on, with Wisp open.")
    @Parameter(title: "Server") var server: ServerChoice

    init() {}
    init(_ server: Glance.Server) { self.server = ServerChoice(server) }

    func perform() async throws -> some IntentResult {
        #if !WIDGET
        await Wisp.shared.quietly(start: server.id)
        #endif
        return .result()
    }
}

/// Asks the computers how things are now.
struct LookAgain: LiveActivityIntent {
    static let title: LocalizedStringResource = "Check on your servers"
    static let description = IntentDescription("Brings Wisp's widgets up to date.")
    func perform() async throws -> some IntentResult {
        #if !WIDGET
        await Wisp.shared.quietly()
        #endif
        return .result()
    }
}
