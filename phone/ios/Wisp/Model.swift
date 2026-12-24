import BackgroundTasks
import SwiftUI
import UIKit
import WidgetKit

enum Tab: Int, CaseIterable { case home, servers, friends, you }

/// A server on one of the linked computers.
struct ServerID: Hashable, Identifiable {
    let computer: String
    let id: String
    var key: String { "\(computer)/\(id)" }
}

enum Route: Hashable {
    case server(ServerID)
    case players(ServerID), role(ServerID, String), mods(ServerID), addMods(ServerID), world(ServerID), look(ServerID), connections(ServerID), settings(ServerID), allSettings(ServerID), console(ServerID)
    case newServer(String)
    case moderate(String, JSON)
    case chat(String)
    case friend(String)
    case app
    case legal(String)

    /// Screens you write on have the bottom edge to themselves.
    var hidesDock: Bool {
        switch self {
        case .chat, .console, .addMods, .newServer: true
        default: false
        }
    }
}

struct Computer: Identifiable, Hashable {
    let id: String
    var name: String
    var way: String
    var reachable: Bool { way == "direct" || way == "relayed" }
}

struct Toast: Equatable {
    let id = UUID()
    let text: String
    var bad = false
    var open: Route?
}

struct Question: Identifiable {
    let id = UUID()
    let title: String
    let text: String
    let yes: String
    var no = "Cancel"
    var danger = true
    let action: () -> Void
}

/// Everything the screens show, kept current by what the engine tells.
@MainActor @Observable
final class Wisp {
    static let shared = Wisp()

    var ready = false
    var computers: [Computer] = [] { didSet { noted() } }
    /// By computer, in the computer's own order.
    var servers: [String: [JSON]] = [:] { didSet { hear(oldValue); noted() } }
    var helping: [String: [JSON]] = [:]
    /// What happened, by the computer that told it.
    var newsBy: [String: [JSON]] = [:]
    var friends: JSON = .null { didSet { noted() } }
    /// Who you can be in Friends: one for every computer.
    var accounts: [JSON] = [] { didSet { UserDefaults.standard.set(own.exists, forKey: "own") } }
    var progress: [String: JSON] = [:]
    var console: [String: [JSON]] = [:]
    var typing: [String: (name: String, until: Date)] = [:]
    /// Goes up when messages changed, by conversation.
    var said: [String: Int] = [:]
    /// Goes up when something about a server's ways in was written down.
    var connections = 0

    var tab = Tab.home { didSet { if tab != oldValue, paths[oldValue, default: []].isEmpty { saw(oldValue) } } }
    var paths: [Tab: [Route]] = [:] { didSet { if oldValue[tab, default: []].isEmpty, !path.isEmpty { saw(tab) } } }
    var low = false
    /// Goes up when a tab is pressed while it's open: its list goes back to the top.
    var toTop = 0
    var toast: Toast?
    var question: Question?
    var linking = false
    /// Telling Wisp's developers about someone.
    var reporting: Reported?
    /// Typing the gamertag this phone's own account goes by.
    var naming = false
    /// A friend's server you're about to join.
    var door: FriendDoor?
    /// Asking friends over, from a chat.
    var inviting: Inviting?
    /// An invite link that was opened: its code.
    var invited: Named?
    /// Picking who to be.
    var choosing = false
    /// Adding a friend.
    var adding = false
    /// The Friends page is on its other side, the chats.
    var chatting = false
    var joining: ServerID?

    @ObservationIgnored private var reading: [String: Task<Void, Never>] = [:]
    /// The links are dropped, so what comes in now says nothing about the computers.
    @ObservationIgnored private var resting = false
    private let saved = URL.applicationSupportDirectory.appending(path: "servers.json")

    var path: [Route] { paths[tab] ?? [] }
    var hidesDock: Bool { path.last?.hidesDock ?? false }

    /// Nobody yet: no computer is linked, and this phone has no account of its own. (Who you can be
    /// is only known a moment after the app opens, so what it was last time stands until then.)
    var isNew: Bool { computers.isEmpty && !own.exists && !(accounts.isEmpty && !toldWho && UserDefaults.standard.bool(forKey: "own")) }
    /// The engine said who you can be.
    private(set) var toldWho = false
    func whoIsKnown() { toldWho = true }

    // MARK: Starting

    func start() {
        guard !ready else { return }
        tab = Taste.shared.firstTab
        let dir = URL.applicationSupportDirectory
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        // What was last known shows at once; what's true now follows.
        if let data = try? Data(contentsOf: saved), case .object(let known) = JSON(parsing: data) { servers = known.mapValues(\.all) }
        let started = Engine.start(dir: dir, name: UIDevice.current.name, model: Self.model) { event in
            Task { @MainActor in Wisp.shared.heard(event) }
        }
        ready = true
        guard started else {
            say("Wisp couldn't start. Close it and open it again.", bad: true)
            return
        }
        Task { await wake() }
    }

    func wake() async {
        resting = false
        if let found = try? await Engine.call("wake") { take(computers: found) }
        readAccounts()
        readFriends()
        for computer in computers where computer.reachable { readServers(of: computer.id) }
    }

    func sleep() async {
        resting = true
        _ = try? await Engine.call("sleep")
    }

    /// The app left the screen. A server that's waking up is waited for, so its widget can light up.
    func rest() async {
        let app = UIApplication.shared, task = app.beginBackgroundTask()
        defer { app.endBackgroundTask(task) }
        tell()
        await wait(24) { app.applicationState == .active || !self.everyServer.contains { self.computer($0.id.computer)?.reachable == true && Doing($0.server).busy } }
        guard app.applicationState != .active else { return }
        tell()
        await sleep()
        Self.lookLater()
    }

    private func wait(_ seconds: Double, until done: () -> Bool) async {
        let end = Date.now + seconds
        while !done(), Date.now < end { try? await Task.sleep(for: .milliseconds(200)) }
    }

    // MARK: Widgets

    static let look = "app.wisp.phone.look"
    /// The system wakes the app now and then to look, when it thinks it's a good time.
    static func lookLater() {
        let request = BGAppRefreshTaskRequest(identifier: look)
        request.earliestBeginDate = .now + 15 * 60
        try? BGTaskScheduler.shared.submit(request)
    }

    /// Looks at how everything is without being on screen, and does something while it's at it.
    func quietly(start key: String? = nil) async {
        let app = UIApplication.shared, task = app.beginBackgroundTask()
        defer { app.endBackgroundTask(task) }
        if !ready { start() } else if app.applicationState != .active { await wake() }
        let wanted = everyServer.first { $0.id.key == key }?.id
        await wait(9) { wanted.map { self.computer($0.computer)?.reachable == true } ?? (!self.computers.isEmpty && !self.computers.contains { $0.way == "looking" }) }
        for computer in computers where computer.reachable && (wanted == nil || wanted?.computer == computer.id) {
            if let found = try? await ask(computer.id, "get_hosted_servers") { servers[computer.id] = found.all }
        }
        if let wanted {
            let server = server(wanted)
            if server.eula.on, !Doing(server).awake { await act(wanted, "start_hosted_server") }
        } else if let found = try? await Engine.call("friends") { friends = found }
        tell()
        // A server that's waking up is waited for after answering, so the widget says so at once.
        if app.applicationState == .background { Task { await rest() } }
    }

    private func noted() {
        // Not while a computer is still being looked for: it would show as off for a moment.
        guard ready, !resting else { return }
        soon("glance", after: .milliseconds(700)) { if !self.resting, !self.computers.contains(where: { $0.way == "looking" }) { self.tell() } }
    }

    /// Writes down what the widgets show, and has them draw it if it's news.
    private func tell() {
        guard ready else { return }
        var glance = Glance()
        glance.servers = everyServer.map { id, server in
            let computer = computer(id.computer)
            return .init(computer: id.computer, id: id.id, computerName: computer?.name ?? "Your computer", name: server.name.text, state: server.state.text, players: server.players.texts, here: computer?.reachable == true, agreed: server.eula.on)
        }
        glance.main = main?.key
        glance.friendsOn = friends.enabled.on
        glance.friends = friends.friends.all.sorted { Presence.rank($0) < Presence.rank($1) }.prefix(6).map {
            .init(name: $0.name.text, face: $0.face.some, on: $0.status.state.text != "offline" && $0.status.state.exists, doing: Presence.words($0))
        }
        glance.waiting = unread
        let was = Glance.read()
        glance.write()
        if was.map({ !glance.says(the: $0) || glance.at.timeIntervalSince($0.at) > 4 * 60 }) ?? true { WidgetCenter.shared.reloadAllTimelines() }
    }

    /// A link into the app, from a widget or from a computer's code.
    func visit(_ url: URL) {
        guard url.scheme == "wisp" else { return }
        let parts = url.pathComponents.filter { $0 != "/" }
        switch url.host() {
        case "link": if parts.isEmpty { linking = true } else { Task { _ = await link(url.absoluteString) } }
        case "invite":
            guard let code = Links.code(in: url.absoluteString) else { return }
            linking = false
            question = nil
            invited = Named(name: code)
        case "friends":
            linking = false
            paths[.friends] = []
            chatting = parts.first == "chats"
            tab = .friends
        case "server", "join":
            guard parts.count >= 2 else { return }
            let id = ServerID(computer: parts[0], id: parts[1])
            guard server(id).exists else { return }
            linking = false
            question = nil
            paths[.servers] = []
            open(.server(id), in: .servers)
            // A page of the server, by name.
            let pages: [String: Route] = ["players": .players(id), "mods": .mods(id), "add-mods": .addMods(id), "world": .world(id), "look": .look(id), "ways-in": .connections(id), "settings": .settings(id), "all-settings": .allSettings(id), "console": .console(id)]
            if parts.count > 2 { if let page = pages[parts[2]] { open(page) } else if parts[2] == "role", parts.count > 3 { open(.role(id, parts[3])) } }
            if url.host() == "join" { joining = id }
        default: break
        }
    }

    private static var model: String {
        var info = utsname()
        uname(&info)
        let code = withUnsafeBytes(of: &info.machine) { String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) }
        return ["iPhone18,1": "iPhone 17 Pro", "iPhone18,2": "iPhone 17 Pro Max", "iPhone18,3": "iPhone 17", "iPhone18,4": "iPhone Air"][code] ?? "iPhone"
    }

    // MARK: What the engine tells

    private func heard(_ event: JSON) {
        let computer = event.computer.text, payload = event.payload
        switch event.name.text {
        case "way", "unlinked":
            soon("computers") {
                guard let found = try? await Engine.call("computers") else { return }
                self.take(computers: found)
                self.readAccounts()
            }
            if ["direct", "relayed"].contains(payload.text) {
                readServers(of: computer)
                readFriends()
            }
        case "hosting":
            let id = payload.serverId.text
            switch payload.kind.text {
            case "progress": progress[id] = payload.update
            case "players": change(ServerID(computer: computer, id: id)) { $0["players"] = payload.players }
            case "lines":
                if console[id] != nil { console[id] = Array((console[id]! + payload.lines.all).suffix(1500)) }
            case "failed", "fixed":
                say(payload.message.text, bad: payload.kind.text == "failed")
                readServers(of: computer)
            default: readServers(of: computer)
            }
        case "missed":
            readServers(of: computer)
            readFriends()
            connections += 1
        case "accounts": readAccounts()
        case "friends", "chats", "social", "server-chats":
            readFriends()
            if event.name.text != "friends" { for key in said.keys { said[key]! += 1 } }
        case "chat":
            let conversation = payload.some ?? payload.conversation.text
            said[conversation, default: 0] += 1
            typing[conversation] = nil
            readFriends()
        case "typing": typing[payload.conversation.text] = (payload.name.text, .now + 5)
        case "said":
            if Taste.shared.signs { say("\(payload.name.text): \(payload["text"].text)", open: .chat(payload.conversation.text), cue: .chime) }
        case "connections": connections += 1
        case "notification":
            let item = payload.notification.exists ? payload.notification : payload
            // Messages are shown as they arrive.
            if let title = item.title.some, item.category.text != "messages" { say(title, cue: .chime) }
            readNews(of: computer)
        default: break
        }
    }

    /// A server that came up rings its bell, and one that went to sleep gets the drum.
    private func hear(_ was: [String: [JSON]]) {
        for (computer, list) in servers {
            for server in list {
                guard let before = was[computer]?.first(where: { $0.id.text == server.id.text })?.state.text, before != server.state.text else { continue }
                switch server.state.text {
                case "running" where before == "starting" || before == "preparing": Feel.play(.bell)
                case "stopped" where before == "stopping": Feel.play(.drum)
                case "crashed": Feel.play(.wrong)
                default: break
                }
            }
        }
    }

    func take(computers found: JSON) {
        computers = found.all.map { Computer(id: $0.id.text, name: $0.name.text, way: $0.way.text) }
        servers = servers.filter { known in computers.contains { $0.id == known.key } }
        newsBy = newsBy.filter { known in computers.contains { $0.id == known.key } }
    }

    /// One at a time, and what comes in while waiting counts as the same.
    func soon(_ what: String, after: Duration = .milliseconds(120), _ work: @escaping @MainActor () async -> Void) {
        guard reading[what] == nil else { return }
        reading[what] = Task {
            try? await Task.sleep(for: after)
            reading[what] = nil
            await work()
        }
    }

    func readServers(of computer: String) {
        soon("servers \(computer)") {
            guard let found = try? await self.ask(computer, "get_hosted_servers") else { return }
            self.servers[computer] = found.all
            for server in found.all where server.state.text == "running" || server.state.text == "stopped" { self.progress[server.id.text] = nil }
            self.save()
            self.helping[computer] = (try? await self.ask(computer, "get_moderated_servers"))?.all ?? []
        }
        readNews(of: computer)
    }

    private func readNews(of computer: String) {
        soon("news \(computer)", after: .milliseconds(400)) {
            guard let found = try? await self.ask(computer, "get_notifications") else { return }
            self.newsBy[computer] = found.items.all
        }
    }

    func readFriends() {
        soon("friends") {
            guard let found = try? await Engine.call("friends") else { return }
            self.friends = found
        }
    }

    private func save() {
        let data = JSON.object(servers.mapValues { .array($0) }).data
        try? data.write(to: saved, options: .atomic)
    }

    // MARK: Servers

    func ask(_ computer: String, _ method: String, _ params: JSON = [:]) async throws -> JSON {
        try await Engine.call("ask", ["computer": .string(computer), "method": .string(method), "params": params])
    }

    /// Asks about one server: its id goes along.
    func ask(_ server: ServerID, _ method: String, _ params: JSON = [:]) async throws -> JSON {
        var params = params
        params["id"] = .string(server.id)
        return try await ask(server.computer, method, params)
    }

    func server(_ id: ServerID) -> JSON { servers[id.computer]?.first { $0.id.text == id.id } ?? .null }
    func computer(_ id: String) -> Computer? { computers.first { $0.id == id } }

    /// Whether the friend whose server you help run seems to be there. Nil when that isn't known.
    func hostOn(_ server: JSON) -> Bool? {
        if let host = friends.friends.all.first(where: { $0.code.text == server.host.text }) { return host.status.state.text != "offline" || !host.hosting.all.isEmpty }
        return server.hostOn.exists ? server.hostOn.on : nil
    }

    var everyServer: [(id: ServerID, server: JSON)] {
        computers.flatMap { computer in (servers[computer.id] ?? []).map { (ServerID(computer: computer.id, id: $0.id.text), $0) } }
    }

    /// The one Home is about: one that's on, or else the last one that was.
    var main: ServerID? {
        let on = everyServer.first { computer($0.id.computer)?.reachable == true && Doing($0.server).awake }
        return (on ?? everyServer.max { $0.server.lastStarted.double < $1.server.lastStarted.double })?.id
    }

    func change(_ id: ServerID, _ change: (inout JSON) -> Void) {
        guard let at = servers[id.computer]?.firstIndex(where: { $0.id.text == id.id }) else { return }
        change(&servers[id.computer]![at])
    }

    /// Does something to a server and takes over what it says the server is now.
    @discardableResult
    func act(_ id: ServerID, _ method: String, _ params: JSON = [:], done: String? = nil) async -> Bool {
        await attempt {
            let now = try await self.ask(id, method, params)
            if now.state.exists, now.id.text == id.id { self.change(id) { $0 = now } } else { self.readServers(of: id.computer) }
            if let done { self.say(done) }
        }
    }

    /// Runs something, and says why when it doesn't work.
    @discardableResult
    func attempt(_ work: () async throws -> Void) async -> Bool {
        do {
            try await work()
            return true
        } catch {
            say(error.localizedDescription, bad: true)
            return false
        }
    }

    // MARK: What was seen

    /// The newest news that was on screen, and the server invites that were, or were put away. A
    /// server invite is answered on the computer, so here it only stops asking.
    private(set) var newsSeen = UserDefaults.standard.integer(forKey: "newsSeen") { didSet { UserDefaults.standard.set(newsSeen, forKey: "newsSeen") } }
    private(set) var invitesSeen = Set(UserDefaults.standard.stringArray(forKey: "invitesSeen") ?? []) { didSet { UserDefaults.standard.set(Array(invitesSeen), forKey: "invitesSeen") } }
    private(set) var invitesAway = Set(UserDefaults.standard.stringArray(forKey: "invitesAway") ?? []) { didSet { UserDefaults.standard.set(Array(invitesAway), forKey: "invitesAway") } }

    /// What happened that wasn't on screen yet. Messages show as chats.
    var lately: [JSON] { newsBy.values.joined().filter { !$0.read.on && $0.category.text != "messages" && $0.at.int > newsSeen }.sorted { $0.at.int > $1.at.int } }
    var serverInvites: [JSON] { friends.serverInvites.all.filter { !invitesAway.contains(Self.mark($0)) } }

    private static func mark(_ invite: JSON) -> String { "\(invite.from.text) \(invite.server.id.text) \(invite.at.int)" }

    func putAway(_ invite: JSON) { invitesAway.insert(Self.mark(invite)) }

    /// A tab's first page was on screen and isn't anymore, so what it told about is seen: here, and
    /// on the computers.
    private func saw(_ page: Tab) {
        guard page == .home || page == .friends else { return }
        let invites = serverInvites.map(Self.mark)
        if !invitesSeen.isSuperset(of: invites) { invitesSeen.formUnion(invites) }
        guard page == .home, let until = lately.map(\.at.int).max() else { return }
        newsSeen = until
        for computer in computers where computer.reachable { Task { _ = try? await ask(computer.id, "companion_seen", ["until": .number(Double(until))]) } }
    }

    /// The app is leaving the screen.
    func left() { if path.isEmpty { saw(tab) } }

    /// Friends' and servers' messages not read yet, and who waits for an answer.
    var unread: Int { unreadChats + waiting }

    /// What was said that wasn't read: friends, your group and servers.
    var unreadChats: Int {
        let muted = Set(friends.friends.all.filter(\.muted.on).map { "friend:\($0.code.text)" })
        let chats = friends.conversations.all.filter { !muted.contains($0.conversation.text) && !$0.conversation.text.hasPrefix("party:") }.reduce(0) { $0 + $1.unread.int }
        let servers = friends.serverChats.all.filter { !$0.muted.on }.reduce(0) { $0 + $1.unread.int }
        return chats + servers + friends.groupsIn.reduce(0) { $0 + $1.chat.unread.int }
    }

    /// Friends who ask you something.
    var waiting: Int { friends.incoming.all.count + friends.invites.all.count + serverInvites.count { !invitesSeen.contains(Self.mark($0)) } }

    // MARK: Getting around

    func say(_ text: String, bad: Bool = false, open: Route? = nil, cue: Cue? = nil) {
        guard !text.isEmpty else { return }
        toast = Toast(text: text, bad: bad, open: open)
        Feel.play(cue ?? (bad ? .wrong : .done))
    }

    func open(_ route: Route, in tab: Tab? = nil) {
        if let tab, tab != self.tab { self.tab = tab }
        guard path.last != route else { return }
        paths[self.tab, default: []].append(route)
        low = false
    }

    func back() { _ = paths[tab]?.popLast() }

    func binding(_ tab: Tab) -> Binding<[Route]> {
        Binding { self.paths[tab] ?? [] } set: { self.paths[tab] = $0; self.low = false }
    }

    /// Links from a pressed link: says how it went on a sign.
    func link(_ code: String) async -> Bool {
        await attempt { self.say("\(try await self.computer(from: code).name) is linked") }
    }

    /// Links the computer a code is from.
    func computer(from code: String) async throws -> Computer {
        let made = try await Engine.call("link", ["code": .string(code.trimmingCharacters(in: .whitespacesAndNewlines))])
        take(computers: try await Engine.call("computers"))
        readServers(of: made.id.text)
        readAccounts()
        readFriends()
        return computer(made.id.text) ?? Computer(id: made.id.text, name: made.name.text, way: "direct")
    }
}

/// What a server is doing, in words.
struct Doing {
    let state: String
    let server: JSON
    init(_ server: JSON) {
        self.server = server
        state = server.state.text
    }

    var on: Bool { state == "running" }
    var busy: Bool { ["preparing", "starting", "stopping"].contains(state) }
    var awake: Bool { on || busy }
    var players: [String] { server.players.texts }

    func words(_ progress: JSON? = nil) -> String {
        switch state {
        case "running": players.isEmpty ? "On, nobody playing" : "On, \(players.count) playing"
        case "starting": "Waking up"
        case "stopping": "Saving the world"
        case "crashed": "Stopped by itself"
        case "preparing": Self.phase(progress ?? server.progress)
        default: "Asleep"
        }
    }

    static func phase(_ update: JSON) -> String {
        switch update.phase.text {
        case "downloading":
            let total = update.totalBytes.double
            return total > 0 ? "Downloading, \(Int(update.doneBytes.double / total * 100))%" : "Downloading"
        case "installing": return "Setting up \(loader(update.loader.text))"
        case "fixing": return update.message.some ?? "Fixing something"
        case "saving": return "Saving a copy first"
        default: return "Getting ready"
        }
    }

    static func loader(_ name: String) -> String {
        ["neoforge": "NeoForge", "": "Vanilla"][name] ?? name.prefix(1).uppercased() + name.dropFirst()
    }

    /// "Fabric 26.3", "Paper 1.21.4".
    var runs: String { "\(Self.loader(server.software.some ?? server.loader.text)) \(server.gameVersion.text)" }
    var plugins: Bool { server.software.exists }
    /// Plain Minecraft takes neither mods nor plugins.
    var plain: Bool { !plugins && server.loader.text == "vanilla" }
}

/// The same inside a sentence: "last here at 8:10 PM", "played on Monday".
func agoSaid(_ date: Date?) -> String {
    let words = ago(date)
    guard let date, words != "just now", !words.hasSuffix("ago") else { return words }
    return words == "Yesterday" ? "yesterday" : (Calendar.current.isDateInToday(date) ? "at " : "on ") + words
}

func ago(_ date: Date?) -> String {
    guard let date else { return "" }
    let seconds = Date.now.timeIntervalSince(date)
    if seconds < 60 { return "just now" }
    if seconds < 3600 { return "\(Int(seconds / 60)) min ago" }
    if Calendar.current.isDateInToday(date) { return date.formatted(date: .omitted, time: .shortened) }
    if Calendar.current.isDateInYesterday(date) { return "Yesterday" }
    return date.formatted(seconds < 6 * 86400 ? .dateTime.weekday(.wide) : .dateTime.day().month())
}
