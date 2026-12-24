import SwiftUI

/// One server: how it is, who's on it, and the way to everything about it.
struct ServerPage: View {
    let id: ServerID
    @State private var wisp = Wisp.shared
    @State private var inviting = false
    @State private var player: Named?
    @State private var watching = false

    var body: some View {
        let server = wisp.server(id), doing = Doing(server), here = wisp.computer(id.computer)?.reachable == true
        ScrollView {
            VStack(spacing: 0) {
                ZStack(alignment: .bottomLeading) {
                    ZStack {
                        Scene(lit: doing.on && here, up: 150, zoom: 1.36)
                        LinearGradient(stops: [.init(color: .ink.opacity(0.35), location: 0), .init(color: .ink.opacity(0), location: 0.35), .init(color: .ink.opacity(0.75), location: 0.76), .init(color: .ink, location: 1)], startPoint: .top, endPoint: .bottom)
                    }
                    .stretches()
                    VStack(alignment: .leading, spacing: 9) {
                        Text(server.name.text).font(.pix(35, relativeTo: .largeTitle)).foregroundStyle(Color.cream).lineLimit(2).minimumScaleFactor(0.7).shadow(color: .black.opacity(0.5), radius: 0, y: 3).accessibilityAddTraits(.isHeader)
                        HStack(spacing: 9) {
                            Lantern(lit: doing.on && here, width: 20)
                            Text(line(server, doing, here)).font(.fig(16)).foregroundStyle(Color.cream).lineLimit(2)
                        }
                    }
                    .padding(.horizontal, 18)
                }
                .frame(height: 350)
                VStack(alignment: .leading, spacing: 0) {
                    HStack(spacing: 10) {
                        MainButton(id: id)
                        Button("Invite") { inviting = true }.buttonStyle(.wood)
                    }
                    .padding(.top, 18)
                    if server.worldExists.on, here { Button("Spectate") { watching = true }.buttonStyle(.shrine(.wood, wide: true)).padding(.top, 10) }
                    if let failure = server.failure.some, !doing.awake { Small(failure, color: .emberSoft) }
                    if doing.on, here { on(server, doing) }
                    Heading("Everything on it")
                    doors(server, doing)
                    if doing.awake, here {
                        HStack(spacing: 10) {
                            Button("Restart") { ask(restart: true, server, doing) }.buttonStyle(.shrine(.wood, wide: true)).disabled(!doing.on)
                            Button("Stop") { ask(restart: false, server, doing) }.buttonStyle(.shrine(.danger, wide: true)).disabled(doing.state == "stopping")
                        }
                        .padding(.top, 26)
                    }
                }
                .padding(.horizontal, 18)
                .padding(.bottom, 150)
            }
        }
        .ignoresSafeArea(edges: .top)
        .ducksDock()
        .refreshable { wisp.readServers(of: id.computer) }
        .keepsName(server.name.text, after: 190)
        .overlay(alignment: .topLeading) { BackButton().padding(.leading, 10) }
        .clothSheet(isPresented: $inviting) { Invite(id: id) }
        .fullScreenCover(isPresented: $watching) { Spectate(id: id) }
        .clothSheet(item: $player) { PlayerSheet(id: id, name: $0.name) }
        .onChange(of: server.exists) { if !server.exists { wisp.back() } }
    }

    private func line(_ server: JSON, _ doing: Doing, _ here: Bool) -> String {
        guard here else { return ComputerWay.words(wisp.computer(id.computer)) }
        let place = wisp.computer(id.computer)?.name ?? ""
        if doing.on, let since = server.readyAt.date { return "On since \(since.formatted(date: .omitted, time: .shortened)), on \(place)" }
        return "\(doing.words(wisp.progress[id.id])), on \(place)"
    }

    @ViewBuilder private func on(_ server: JSON, _ doing: Doing) -> some View {
        Heading("Playing now")
        Frame {
            if doing.players.isEmpty { Line("Nobody yet", sub: "Invite a friend, or join it yourself.") }
            ForEach(doing.players, id: \.self) { name in
                Button { player = Named(name: name) } label: {
                    Line(title: name.hasPrefix(".") ? String(name.dropFirst()) : name, sub: name.hasPrefix(".") ? "Playing on a phone or console" : role(of: name, server)) { Face(name: name) } end: { Pic("i-more").frame(width: 22) }
                }
                .buttonStyle(RowButton())
            }
        }
        Heading("Quick commands")
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                ForEach([("Make it day", "time set day", "It's morning now"), ("Make it night", "time set night", "It's night now"), ("Stop the rain", "weather clear", "The rain has stopped"), ("Save now", "save-all", "World saved")], id: \.0) { title, command, done in
                    Button(title) { Task { if await wisp.attempt({ _ = try await wisp.ask(id, "send_server_command", ["command": .string(command)]) }) { wisp.say(done) } } }.buttonStyle(.shrine(.wood, small: true))
                }
            }
            .padding(.horizontal, 18)
        }
        .scrollIndicators(.hidden)
        .padding(.horizontal, -18)
    }

    private func role(of name: String, _ server: JSON) -> String? {
        guard let member = server.roles.members.all.first(where: { $0.name.text.lowercased() == name.lowercased() }) else { return nil }
        return server.roles.roles.all.first { $0.id.text == member.role.text }?.name.text
    }

    private func doors(_ server: JSON, _ doing: Doing) -> some View {
        Frame {
            Door(icon: "i-friends", title: "Players and roles", sub: server.whitelist.on ? "Only people on the list get in" : "Anyone with the address gets in", route: .players(id))
            Door(icon: "i-mods", title: doing.plain ? "Mods and plugins" : doing.plugins ? "Plugins" : "Mods", sub: doing.plain ? "It's plain Minecraft: change what it runs" : server.modCount.int == 0 ? "None yet" : "\(server.modCount.int) on it", route: .mods(id))
            Door(icon: "i-globe", title: "World and backups", sub: server.backups.on ? "Backed up when it stops" : "Backups are off", route: .world(id))
            Door(icon: "i-camera", title: "How it looks", sub: "Its message and icon in the game's list", route: .look(id))
            Door(icon: "i-link", title: "Ways in", sub: server.addressProblem.some ?? server.address.some ?? "Only on your Wi-Fi", bad: server.addressProblem.some != nil, route: .connections(id))
            Door(icon: "i-book", title: "Console", sub: "What it says, and commands", route: .console(id))
            Door(icon: "i-gear", title: "Settings", sub: "Difficulty, memory, restarts and more", route: .settings(id))
        }
    }

    private func ask(restart: Bool, _ server: JSON, _ doing: Doing) {
        let there = doing.players.count, who = there == 0 ? "" : "\(there == 1 ? "1 person is" : "\(there) people are") playing and will be sent out. "
        wisp.question = Question(title: "\(restart ? "Restart" : "Stop") \(server.name.text)?", text: "\(who)The world is saved first.", yes: restart ? "Restart it" : "Stop it", no: "Keep it on", danger: !restart) {
            Task { await wisp.act(id, restart ? "restart_hosted_server" : "stop_hosted_server") }
        }
    }
}

struct Named: Identifiable {
    let name: String
    var id: String { name }
}

/// Asking friends over, or giving anyone the address.
private struct Invite: View {
    let id: ServerID
    @State private var wisp = Wisp.shared
    @State private var asked: Set<String> = []
    @State private var friends: [JSON] = []
    var body: some View {
        let server = wisp.server(id)
        SheetTitle(title: "Invite to \(server.name.text)")
        if let address = server.address.some { Copy(label: "Address, for anyone", value: address) }
        if let code = server.code.some { Copy(label: "Wisp code, for people with Wisp", value: code) }
        Group {
            if friends.isEmpty { Small("Friends you add show here, to ask over with one press.") } else if wisp.several, let who = wisp.accounts.first(where: { $0.computer.text == id.computer }) { Small("Asked by \(wisp.accountName(who)), who you are on \(wisp.computer(id.computer)?.name ?? "that computer").") }
        }
        .task { friends = await wisp.friends(for: id) }
        ForEach(friends, id: \.["code"]) { friend in
            let code = friend.code.text
            HStack {
                Line(title: friend.name.text) { Face(name: friend.name.text, face: friend.profile.face.some) } end: { EmptyView() }
                Button(asked.contains(code) ? "Asked" : "Invite") {
                    asked.insert(code)
                    Task { if await !wisp.act(id, "invite_to_server", ["code": .string(code)]) { asked.remove(code) } }
                }
                .buttonStyle(.shrine(.wood, small: true))
                .disabled(asked.contains(code))
            }
        }
    }
}

/// Something to copy or send on.
struct Copy: View {
    let label: String
    let value: String
    @State private var copied = false
    var body: some View {
        HStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 2) {
                Text(label).font(.fig(13.5)).foregroundStyle(Color.soft)
                Text(value).font(.fig(16, .semibold)).foregroundStyle(Color.cream).lineLimit(1).minimumScaleFactor(0.6).textSelection(.enabled)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Button(copied ? "Copied" : "Copy") {
                UIPasteboard.general.string = value
                copied = true
                Task { try? await Task.sleep(for: .seconds(1.6)); copied = false }
            }
            .buttonStyle(.shrine(.paper, small: true))
            .onChange(of: copied) { if copied { Feel.play(.done) } }
            ShareLink(item: value) { Image(systemName: "square.and.arrow.up").font(.system(size: 17, weight: .semibold)).foregroundStyle(Color.cream).frame(width: 40, height: 40) }.accessibilityLabel("Share")
        }
        .padding(.vertical, 9)
    }
}

/// What can be done about someone on the server.
struct PlayerSheet: View {
    let id: ServerID
    let name: String
    @State private var wisp = Wisp.shared
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        let server = wisp.server(id), roles = server.roles.roles.all
        let member = server.roles.members.all.first { $0.name.text.lowercased() == name.lowercased() }
        HStack(spacing: 14) {
            Face(name: name, size: 58)
            Text(name).font(.pix(25, relativeTo: .title2)).foregroundStyle(Color.cream)
        }
        .padding(.bottom, 12)
        Frame {
            ForEach(roles, id: \.["id"]) { role in
                let has = member?.role.text == role.id.text
                Button { set(has ? nil : role.id.text) } label: {
                    Line(has ? "Take away \(role.name.text)" : "Make \(role.name.text)", sub: Powers.words(role.powers.texts))
                }
                .buttonStyle(RowButton())
            }
        }
        HStack(spacing: 10) {
            Button("Kick") { say("kick \(name)", "\(name) was sent out") }.buttonStyle(.shrine(.danger, wide: true))
            Button("Ban") {
                dismiss()
                Task { await wisp.attempt { _ = try await wisp.ask(id, "set_server_player", ["list": "banned", "name": .string(name), "add": true]); wisp.say("\(name) is banned") } }
            }
            .buttonStyle(.shrine(.danger, wide: true))
        }
        .padding(.top, 16)
    }

    private func set(_ role: String?) {
        dismiss()
        Task { await wisp.setMember(id, name, role: role) }
    }

    private func say(_ command: String, _ done: String) {
        dismiss()
        Task { await wisp.attempt { _ = try await wisp.ask(id, "send_server_command", ["command": .string(command)]); wisp.say(done) } }
    }
}

extension Wisp {
    func setMember(_ id: ServerID, _ name: String, role: String?) async {
        await attempt {
            let now = try await self.ask(id, "set_server_member", ["name": .string(name), "role": JSON(role), "friend": nil])
            self.take(roles: now, for: id)
        }
    }

    func take(roles now: JSON, for id: ServerID) {
        if now.server.state.exists { change(id) { $0 = now.server } }
        let added = now.added.texts
        say(now.restart.on ? "Counts once the server restarts" : added.isEmpty ? "Done" : "Done, with \(added.joined(separator: ", ")) added")
    }
}

enum Powers {
    static let all: [(id: String, name: String)] = [
        ("operator", "Everything in the game"), ("kick", "Kick players"), ("ban", "Ban and unban"), ("whitelist", "Manage who gets in"), ("game-mode", "Change game mode"), ("teleport", "Teleport"),
        ("give", "Give and clear items"), ("time-weather", "Time and weather"), ("wisp-console", "Use the console from Wisp"), ("wisp-power", "Start, stop and restart it from Wisp"),
    ]
    static func words(_ powers: [String]) -> String {
        let names = all.filter { powers.contains($0.id) }.map(\.name)
        return names.isEmpty ? "No powers yet" : names.joined(separator: ", ")
    }
}

struct Players: View {
    let id: ServerID
    @State private var wisp = Wisp.shared
    @State private var lists: JSON = .null
    @State private var player: Named?
    @State private var adding = false
    @State private var roleName = ""

    var body: some View {
        let server = wisp.server(id), doing = Doing(server)
        Page(title: "Players and roles", sub: server.name.text) {
            if doing.on, !doing.players.isEmpty {
                Heading("Playing now")
                Frame {
                    ForEach(doing.players, id: \.self) { one in
                        Button { player = Named(name: one) } label: { Line(title: one) { Face(name: one) } end: { Pic("i-more").frame(width: 22) } }.buttonStyle(RowButton())
                    }
                }
            }
            Heading("Who gets in")
            Frame {
                Switch(title: "Only people on the list", sub: "Friends who join through Wisp are added by themselves.", on: server.whitelist.on) { on in
                    Task { await wisp.attempt { _ = try await wisp.ask(id, "set_server_properties", ["values": [["white-list", on ? "true" : "false"]]]); wisp.readServers(of: id.computer) } }
                }
            }
            if !server.phonePlay.knocks.texts.isEmpty, server.whitelist.on {
                Heading("At the door")
                Frame {
                    ForEach(server.phonePlay.knocks.texts, id: \.self) { one in
                        HStack {
                            Line(title: playerLabel(one), sub: "Tried to join on a phone") { Face(name: one, size: 34) } end: { EmptyView() }
                            Button("Let in") { set("whitelist", one, true) }.buttonStyle(.shrine(.paper, small: true))
                        }
                    }
                }
            }
            AddPlayer(phones: server.phonePlay.exists) { set("whitelist", $0, true) }
            if lists.exists {
                if !lists.whitelist.all.isEmpty { Frame { ForEach(lists.whitelist.all, id: \.["name"]) { one in entry(one.name.text, "whitelist", "Take off") } } }
                Heading("Roles")
                Frame {
                    ForEach(server.roles.roles.all, id: \.["id"]) { role in
                        Door(icon: "i-lantern", title: role.name.text, sub: "\(who(role, server)). \(Powers.words(role.powers.texts))", route: .role(id, role.id.text))
                    }
                    Button { adding = true } label: { Line(title: "New role") { Pic("i-plus").frame(width: 26).padding(.horizontal, 4) } end: { EmptyView() } }.buttonStyle(RowButton())
                }
                if !lists.banned.all.isEmpty {
                    Heading("Banned")
                    Frame { ForEach(lists.banned.all, id: \.["name"]) { one in entry(one.name.text, "banned", "Let back in") } }
                }
            } else { Waiting() }
        }
        .task(id: doing.players) { await read() }
        .clothSheet(item: $player) { PlayerSheet(id: id, name: $0.name) }
        .clothSheet(isPresented: $adding) {
            SheetTitle(title: "New role", sub: "Give it a name, then pick what it may do.")
            Field(placeholder: "Name, like Builder", text: $roleName)
            Button("Make it") {
                let plain = roleName.trimmingCharacters(in: .whitespaces), key = plain.lowercased().filter { $0.isLetter || $0.isNumber }
                adding = false
                roleName = ""
                Task {
                    let roles = server.roles.roles.all + [["id": .string(key + "\(Int.random(in: 100...999))"), "name": .string(plain), "powers": []]]
                    await wisp.attempt { wisp.take(roles: try await wisp.ask(id, "set_server_roles", ["roles": .array(roles)]), for: id) }
                }
            }
            .buttonStyle(.shrine(.paper, wide: true)).disabled(roleName.trimmingCharacters(in: .whitespaces).isEmpty).padding(.top, 14)
        }
    }

    private func who(_ role: JSON, _ server: JSON) -> String {
        let names = server.roles.members.all.filter { $0.role.text == role.id.text }.map { playerLabel($0.name.text) }
        return names.isEmpty ? "Nobody" : names.joined(separator: ", ")
    }

    private func entry(_ name: String, _ list: String, _ off: String) -> some View {
        HStack {
            Line(title: playerLabel(name), sub: name.hasPrefix(".") ? "Plays on a phone" : nil) { Face(name: name, size: 34) } end: { EmptyView() }
            Button(off) { set(list, name, false) }.buttonStyle(.shrine(.wood, small: true))
        }
    }

    private func read() async { await wisp.attempt { lists = try await wisp.ask(id, "get_server_players") } }
    private func set(_ list: String, _ name: String, _ add: Bool) {
        Task {
            await wisp.attempt {
                lists = try await wisp.ask(id, "set_server_player", ["list": .string(list), "name": .string(name), "add": .flag(add)])
                let known = name.replacingOccurrences(of: " ", with: "_").lowercased()
                if add, lists.waiting.all.contains(where: { $0.list.text == list && $0.name.text.lowercased() == known }) {
                    wisp.say("Ask \(playerLabel(name)) to join now. They're turned away once, then let in.")
                }
            }
        }
    }
}

/// A player's name as people know it: a phone player's gamertag, without what the server needs.
func playerLabel(_ name: String) -> String {
    name.hasPrefix(".") ? name.dropFirst().replacingOccurrences(of: "_", with: " ") : name
}

/// Where someone's name goes, and whether they play on a phone: those are found by their gamertag.
struct AddPlayer: View {
    let phones: Bool
    let add: (String) -> Void
    @State private var name = ""
    @State private var onPhone = false

    var body: some View {
        VStack(spacing: 8) {
            if phones { Frame { Switch(title: "They play on a phone or tablet", on: onPhone) { onPhone = $0 } } }
            HStack(spacing: 8) {
                Field(placeholder: phones && onPhone ? "Their gamertag" : "Minecraft name", text: $name).textInputAutocapitalization(.never).autocorrectionDisabled().onSubmit(done)
                Button("Add", action: done).buttonStyle(.shrine(.paper, small: true)).disabled(name.trimmingCharacters(in: .whitespaces).isEmpty)
            }
        }
        .padding(.vertical, 10)
    }

    private func done() {
        let who = name.trimmingCharacters(in: .whitespaces)
        guard !who.isEmpty else { return }
        name = ""
        add(phones && onPhone && !who.hasPrefix(".") ? ".\(who)" : who)
    }
}

struct RolePage: View {
    let id: ServerID
    let role: String
    @State private var wisp = Wisp.shared

    var body: some View {
        let server = wisp.server(id), mine = server.roles.roles.all.first { $0.id.text == role } ?? .null
        let members = server.roles.members.all.filter { $0.role.text == role }
        Page(title: mine.name.text, sub: "Role on \(server.name.text)") {
            Heading("Who has it")
            Frame {
                if members.isEmpty { Line("Nobody yet") }
                ForEach(members, id: \.["name"]) { member in
                    HStack {
                        Line(title: playerLabel(member.name.text), sub: member.name.text.hasPrefix(".") ? "Plays on a phone" : nil) { Face(name: member.name.text, size: 34) } end: { EmptyView() }
                        Button("Take away") { Task { await wisp.setMember(id, member.name.text, role: nil) } }.buttonStyle(.shrine(.wood, small: true))
                    }
                }
            }
            AddPlayer(phones: server.phonePlay.exists) { who in Task { await wisp.setMember(id, who, role: role) } }
            Heading("What it may do")
            Frame {
                ForEach(Powers.all, id: \.id) { power in
                    Switch(title: power.name, on: mine.powers.texts.contains(power.id)) { on in
                        var powers = mine.powers.texts.filter { $0 != power.id }
                        if on { powers.append(power.id) }
                        save(server.roles.roles.all.map { one in
                            var one = one
                            if one.id.text == role { one["powers"] = JSON(powers) }
                            return one
                        })
                    }
                }
            }
            if server.roles.levelsOnly.on { Small("Plain Minecraft only knows levels of power, so a role here gets the closest level.") }
            Button("Delete this role") {
                wisp.question = Question(title: "Delete \(mine.name.text)?", text: "People who have it lose its powers.", yes: "Delete it", no: "Keep it") {
                    save(server.roles.roles.all.filter { $0.id.text != role })
                    wisp.back()
                }
            }
            .buttonStyle(.shrine(.danger, wide: true)).padding(.top, 26)
        }
    }

    private func save(_ roles: [JSON]) {
        Task { await wisp.attempt { wisp.take(roles: try await wisp.ask(id, "set_server_roles", ["roles": .array(roles)]), for: id) } }
    }
}

struct Console: View {
    let id: ServerID
    @State private var wisp = Wisp.shared
    @State private var command = ""
    @State private var read = false

    var body: some View {
        let lines = wisp.console[id.id] ?? []
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 2) {
                ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                    Text(line["text"].text)
                        .font(.system(size: 12.5, design: .monospaced))
                        .foregroundStyle(colour(line.level.text))
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .textSelection(.enabled)
                }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
        }
        .overlay { if lines.isEmpty && !read { Waiting() } else if lines.isEmpty { Empty(ghost: "g-sleep", title: "Quiet so far", sub: "What the server says shows up here once it runs.").padding(.horizontal, 24) } }
        .defaultScrollAnchor(.bottom)
        .scrollDismissesKeyboard(.interactively)
        .safeAreaInset(edge: .top, spacing: 0) {
            HStack(spacing: 6) {
                BackButton()
                Text("Console").font(.pix(23, relativeTo: .title2)).foregroundStyle(Color.cream)
                Spacer()
            }
            .padding(.horizontal, 10).padding(.bottom, 4).background { Color.ink.ignoresSafeArea() }
        }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            WriteBar(placeholder: Doing(wisp.server(id)).on ? "Type a command" : "Start it to type commands", text: $command, send: run)
                .disabled(!Doing(wisp.server(id)).on)
                .padding(.horizontal, 12).padding(.vertical, 8)
                .background { Color.ink.ignoresSafeArea() }
        }
        .task {
            wisp.console[id.id] = wisp.console[id.id] ?? []
            await wisp.attempt { wisp.console[id.id] = try await wisp.ask(id, "get_server_console").all }
            read = true
        }
        .onDisappear { wisp.console[id.id] = nil }
    }

    private func colour(_ level: String) -> Color {
        switch level {
        case "warn", "wisp": .amber
        case "error": .emberSoft
        case "input": .cream
        default: Color(red: 0.85, green: 0.765, blue: 0.64)
        }
    }

    private func run() {
        let said = command.trimmingCharacters(in: .whitespaces)
        guard !said.isEmpty else { return }
        command = ""
        Task { await wisp.attempt { _ = try await wisp.ask(id, "send_server_command", ["command": .string(said.hasPrefix("/") ? String(said.dropFirst()) : said)]) } }
    }
}

/// Where you write, with the paper button that sends it.
struct WriteBar: View {
    let placeholder: String
    @Binding var text: String
    var multiline = false
    let send: () -> Void
    @FocusState private var writing: Bool
    var body: some View {
        HStack(alignment: .bottom, spacing: 8) {
            // Sending keeps the keyboard, for the next one.
            Field(placeholder: placeholder, text: $text, multiline: multiline).focused($writing).onSubmit { send(); writing = true }.submitLabel(.send)
            Button(action: send) { Image(systemName: "play.fill").font(.system(size: 17)).foregroundStyle(Color.paperInk).frame(width: 50, height: 50).background { Parchment() } }
                .buttonStyle(Pressed())
                .disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                .accessibilityLabel("Send")
        }
    }
    private struct Pressed: ButtonStyle {
        func makeBody(configuration: Configuration) -> some View { configuration.label.scaleEffect(configuration.isPressed ? 0.92 : 1).animation(.spring(duration: 0.2, bounce: 0.5), value: configuration.isPressed) }
    }
}
