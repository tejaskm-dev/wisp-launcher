import SwiftUI

/// Picking one of a few: a wooden button that opens the system's menu.
struct Pick: View {
    let title: String
    var sub: String?
    let options: [(id: String, name: String)]
    let now: String
    let set: (String) -> Void
    var body: some View {
        HStack {
            Line(title, sub: sub)
            Menu {
                Picker(title, selection: Binding { now } set: { if $0 != now { Feel.play(.tick); set($0) } }) { ForEach(options, id: \.id) { Text($0.name).tag($0.id) } }
            } label: {
                Text(options.first { $0.id == now }?.name ?? now).font(.fig(15, .bold)).foregroundStyle(Color.cream).lineLimit(1).padding(.horizontal, 16).frame(minHeight: 40).background { Wood() }
            }
        }
    }
}

/// A number or words, saved when you're done with it.
struct Fill: View {
    let title: String
    var sub: String?
    let now: String
    var number = false
    let set: (String) -> Void
    @State private var text = ""
    @FocusState private var focused: Bool
    var body: some View {
        Group {
            if number { HStack { Line(title, sub: sub); box.frame(width: 104) } } else {
                VStack(alignment: .leading, spacing: 7) {
                    Text(title).font(.fig(16.5, .semibold)).foregroundStyle(Color.cream)
                    if let sub { Text(sub).font(.fig(14.5)).foregroundStyle(Color.soft) }
                    box
                }
                .padding(.vertical, 12)
            }
        }
        .onChange(of: now, initial: true) { if !focused { text = now } }
        .onChange(of: focused) { if !focused { save() } }
    }

    private var box: some View {
        TextField("", text: $text)
            .focused($focused)
            .keyboardType(number ? .numbersAndPunctuation : .default)
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled()
            .multilineTextAlignment(number ? .trailing : .leading)
            .submitLabel(.done)
            .font(.fig(16, .semibold)).foregroundStyle(Color.cream).tint(.amber)
            .padding(.horizontal, 14).frame(height: 42)
            .background { Color.ink.padding(4); Slice(name: focused ? "field-on" : "field", cut: CGSize(width: 13, height: 13), edge: 7) }
            .accessibilityLabel(title)
    }

    private func save() {
        let new = text.trimmingCharacters(in: .whitespaces)
        if new == now { return }
        if number, Int(new) == nil { text = now } else { set(new) }
    }
}

struct Settings: View {
    let id: ServerID
    @State private var wisp = Wisp.shared
    @State private var properties: [String: String] = [:]
    @State private var most: Double = 0
    @State private var fence: JSON = .null
    @State private var memory: Double?

    var body: some View {
        let server = wisp.server(id), doing = Doing(server)
        Page(title: "Settings", sub: server.name.text) {
            if doing.on { Small("The server is on, so most of these count once it restarts.") }
            Heading("The game")
            Frame {
                Fill(title: "Name", now: server.name.text) { change("name", .string($0)) }
                property("difficulty", "Difficulty", ["peaceful", "easy", "normal", "hard"])
                property("gamemode", "Game mode for new players", ["survival", "creative", "adventure", "spectator"])
                number("max-players", "Most players at once")
                flag("pvp", "Players can hurt each other")
                flag("hardcore", "Hardcore")
                flag("allow-flight", "Allow flying", "Some mods need it.")
                number("view-distance", "View distance", "In chunks. Less is easier on the computer.")
                number("simulation-distance", "Simulation distance", "In chunks.")
                number("spawn-protection", "Spawn protection", "In blocks around the start.")
                number("server-port", "Port")
                Door(icon: "i-folder", title: "Every other setting", sub: "All of server.properties", route: .allSettings(id))
            }
            Heading("Running it")
            Frame {
                VStack(alignment: .leading, spacing: 4) {
                    Switch(title: "Pick memory by itself", sub: "It gets \(gb(memory ?? server.effectiveMemoryMb.double)) now", on: server.automaticMemory.on) { on in
                        change(on ? "automaticMemory" : "memoryMb", on ? true : .number(server.effectiveMemoryMb.double))
                    }
                    if !server.automaticMemory.on, most > 1024 {
                        Slider(value: Binding { min(memory ?? server.effectiveMemoryMb.double, most) } set: { memory = $0 }, in: 1024...most, step: 512) { editing in
                            if !editing, let memory { change("memoryMb", .number(memory)) }
                        }
                        .padding(.bottom, 12)
                    }
                }
                Switch(title: "Start with Wisp", sub: "Comes on when Wisp opens on the computer.", on: server.startWithWisp.on) { change("startWithWisp", .flag($0)) }
                Pick(title: "Restart by itself", sub: "Players are warned first.", options: [("0", "Never"), ("6", "Every 6 h"), ("12", "Every 12 h"), ("24", "Every day")], now: "\(server.restartEveryHours.int)") { change("restartEveryHours", .number(Double($0) ?? 0)) }
                if fence.works.on { Switch(title: "Mods can't read your files", sub: "Keeps the server inside its own folder.", on: fence["on"].on) { on in Task { await wisp.attempt { fence = try await wisp.ask(id, "set_fence", ["whose": "server", "on": .flag(on)]) } } } }
                Pick(title: "Java", options: [("0", "By itself"), ("8", "8"), ("17", "17"), ("21", "21"), ("25", "25")], now: "\(server.javaMajor.int)") { change("javaMajor", .number(Double($0) ?? 0)) }
                Switch(title: "Smoother memory use", sub: "Aikar's flags, for servers with many players.", on: server.aikarFlags.on) { change("aikarFlags", .flag($0)) }
                Fill(title: "Extra Java options", sub: "Only if you know what they do.", now: server.jvmArgs.text) { change("jvmArgs", .string($0)) }
            }
            Button("Delete this server") {
                wisp.question = Question(title: "Delete \(server.name.text)?", text: "Its world and settings go to the Trash on \(wisp.computer(id.computer)?.name ?? "the computer").", yes: "Delete it", no: "Keep it") {
                    Task {
                        if await wisp.attempt({ _ = try await wisp.ask(id, "delete_hosted_server") }) {
                            wisp.say("\(server.name.text) is in the Trash")
                            wisp.paths[wisp.tab] = []
                            wisp.readServers(of: id.computer)
                        }
                    }
                }
            }
            .buttonStyle(.shrine(.danger, wide: true)).padding(.top, 28).disabled(doing.awake)
            if doing.awake { Small("Stop it first to delete it.") }
        }
        .task {
            await wisp.attempt { take(try await wisp.ask(id, "get_server_properties")) }
            most = ((try? await wisp.ask(id.computer, "get_system_memory"))?.double ?? 0) * 0.75
            most = (most / 512).rounded(.down) * 512
            fence = (try? await wisp.ask(id, "get_fence", ["whose": "server"])) ?? .null
        }
        .onChange(of: server.effectiveMemoryMb) { memory = nil }
    }

    private func gb(_ mb: Double) -> String { "\((mb / 1024).formatted(.number.precision(.fractionLength(0...1)))) GB" }
    private func take(_ pairs: JSON) { properties = Dictionary(pairs.all.map { ($0.all.first?.text ?? "", $0.all.last?.text ?? "") }, uniquingKeysWith: { $1 }) }
    private func change(_ what: String, _ value: JSON) { Task { await wisp.act(id, "update_hosted_server", ["changes": .object([what: value])]) } }
    private func write(_ key: String, _ value: String) {
        Task { if await wisp.attempt({ take(try await wisp.ask(id, "set_server_properties", ["values": [[.string(key), .string(value)]]])) }) { wisp.readServers(of: id.computer) } }
    }

    @ViewBuilder private func property(_ key: String, _ title: String, _ options: [String]) -> some View {
        if let now = properties[key] { Pick(title: title, options: options.map { ($0, $0.capitalized) }, now: now) { write(key, $0) } }
    }
    @ViewBuilder private func number(_ key: String, _ title: String, _ sub: String? = nil) -> some View {
        if let now = properties[key] { Fill(title: title, sub: sub, now: now, number: true) { write(key, $0) } }
    }
    @ViewBuilder private func flag(_ key: String, _ title: String, _ sub: String? = nil) -> some View {
        if let now = properties[key] { Switch(title: title, sub: sub, on: now == "true") { write(key, $0 ? "true" : "false") } }
    }
}

struct AllSettings: View {
    let id: ServerID
    @State private var wisp = Wisp.shared
    @State private var pairs: [JSON] = []
    @State private var query = ""
    var body: some View {
        Page(title: "Every setting", sub: wisp.server(id).name.text) {
            Field(placeholder: "Find one", text: $query).textInputAutocapitalization(.never).autocorrectionDisabled().padding(.vertical, 10)
            if pairs.isEmpty { Waiting() } else {
                Frame {
                    ForEach(pairs.filter { query.isEmpty || $0.all.first!.text.contains(query.lowercased()) }, id: \.self) { pair in
                        let key = pair.all.first?.text ?? "", now = pair.all.last?.text ?? ""
                        if now == "true" || now == "false" { Switch(title: key, on: now == "true") { write(key, $0 ? "true" : "false") } } else { Fill(title: key, now: now, number: Int(now) != nil) { write(key, $0) } }
                    }
                }
            }
        }
        .task { await wisp.attempt { pairs = try await wisp.ask(id, "get_server_properties").all } }
    }
    private func write(_ key: String, _ value: String) {
        Task { await wisp.attempt { pairs = try await wisp.ask(id, "set_server_properties", ["values": [[.string(key), .string(value)]]]).all } }
    }
}

/// A new server on one of the computers.
struct NewServer: View {
    @State var computer: String
    @State private var wisp = Wisp.shared
    @State private var name = ""
    @State private var runs = "vanilla"
    @State private var version = ""
    @State private var versions: [String] = []
    @State private var setups: [JSON] = []
    @State private var setup: JSON?
    @State private var world: JSON?
    @State private var everywhere = true
    @State private var agreed = false
    @State private var pickingWorld = false
    @State private var making = false

    private let kinds: [(id: String, name: String, about: String, icon: String)] = [
        ("vanilla", "Vanilla", "Plain Minecraft. Anyone can join.", "i-globe"), ("paper", "Paper", "Plugins, and quick. Phones can join too.", "i-server"), ("fabric", "Fabric", "Mods. Friends get them through Wisp.", "i-mods"),
        ("neoforge", "NeoForge", "Mods, for the big packs.", "i-crate"), ("purpur", "Purpur", "Paper, with more to set.", "i-server"), ("folia", "Folia", "Plugins, for many players at once.", "i-server"), ("spigot", "Spigot", "Plugins, the classic.", "i-server"), ("forge", "Forge", "Mods, for older packs.", "i-crate"), ("quilt", "Quilt", "Mods, close to Fabric.", "i-mods"),
    ]
    private var software: Bool { ["paper", "purpur", "folia", "spigot"].contains(runs) }

    var body: some View {
        Page(title: "New server") {
            Heading("Name")
            Field(placeholder: "What friends will call it", text: $name)
            let on = wisp.computers.filter(\.reachable)
            if on.count > 1 {
                Heading("Where")
                Frame { Pick(title: "Runs on", options: on.map { ($0.id, $0.name) }, now: computer) { computer = $0 } }
            }
            Heading("What it runs")
            Frame {
                ForEach(kinds, id: \.id) { kind in
                    choice(kind.name, kind.about, setup == nil && runs == kind.id) { Pic(kind.icon).frame(width: 34, height: 34) } press: { runs = kind.id; setup = nil }
                }
            }
            if !setups.isEmpty {
                Heading("Or one of your setups, with its mods")
                Frame {
                    ForEach(setups, id: \.["id"]) { one in
                        choice(one.name.text, "\(Doing.loader(one.loader.text)) \(one.gameVersion.text)", setup?.id == one.id) {
                            if let icon = one.icon.some.flatMap(Art.inline) { Image(uiImage: icon).resizable().frame(width: 36, height: 36) } else { Pic("i-crate").frame(width: 34, height: 34) }
                        } press: { setup = one }
                    }
                }
            }
            Heading("The rest")
            Frame {
                if setup == nil { Pick(title: "Minecraft", options: versions.map { ($0, $0) }, now: version) { version = $0 } }
                Button { pickingWorld = true } label: { Line(world == nil ? "A new world" : world!.name.text, sub: world == nil ? "Or use one of yours" : "A copy of it goes on the server") { Chevron() } }.buttonStyle(RowButton())
                Switch(title: "Friends can join from anywhere", sub: "Wisp gets it a free address through playit.gg.", on: everywhere) { everywhere = $0 }
                Switch(title: "I agree to Minecraft's EULA", sub: "Mojang's rules for running a server.", on: agreed) { agreed = $0 }
            }
            Link("Read the EULA on minecraft.net", destination: URL(string: "https://www.minecraft.net/eula")!).font(.fig(15, .semibold)).foregroundStyle(Color.amber).padding(.top, 12)
            Button(making ? "Making it" : "Make the server") { make() }
                .buttonStyle(.shrine(.paper, wide: true)).padding(.top, 24)
                .disabled(making || !agreed || name.trimmingCharacters(in: .whitespaces).isEmpty || (setup == nil && version.isEmpty))
        }
        .task(id: [computer, runs]) {
            await wisp.attempt {
                let found = software ? try await wisp.ask(computer, "get_server_software_versions", ["software": .string(runs)]).texts : try await wisp.ask(computer, "get_versions").versions.all.filter { $0.kind.text == "release" }.map(\.id.text)
                versions = Array(found.prefix(60))
                if !versions.contains(version) { version = versions.first ?? "" }
            }
        }
        .task(id: computer) { setups = (try? await wisp.ask(computer, "get_home"))?.instances.all ?? [] }
        .clothSheet(isPresented: $pickingWorld) {
            if world != nil { Button("Use a new world") { world = nil; pickingWorld = false }.buttonStyle(.shrine(.wood, wide: true)).padding(.bottom, 14) }
            PickWorld(computer: computer, title: "Which world?", sub: "A copy goes on the server. Yours stays as it is.") { world = $0; pickingWorld = false }
        }
    }

    private func choice<Icon: View>(_ title: String, _ about: String, _ on: Bool, @ViewBuilder icon: () -> Icon, press: @escaping () -> Void) -> some View {
        Button(action: press) { Line(title: title, sub: about) { icon() } end: { Lantern(lit: on, width: 20).opacity(on ? 1 : 0.35) } }.buttonStyle(RowButton()).accessibilityAddTraits(on ? .isSelected : [])
    }

    private func make() {
        making = true
        Task {
            await wisp.attempt {
                let request: JSON = [
                    "name": .string(name.trimmingCharacters(in: .whitespaces)),
                    "gameVersion": .string(setup?.gameVersion.text ?? version),
                    "loader": .string(setup?.loader.text ?? (software ? "vanilla" : runs)),
                    "loaderVersion": setup?.loaderVersion ?? .null,
                    "instanceId": setup?.id ?? .null,
                    "world": world.map { ["instanceId": $0.instanceId, "folder": $0.folder] } ?? .null,
                    "properties": [], "eula": .flag(agreed),
                    "software": setup == nil && software ? .string(runs) : .null,
                    "public": .flag(everywhere), "listIcon": nil,
                ]
                let made = try await wisp.ask(computer, "create_hosted_server", ["request": request])
                wisp.servers[computer, default: []].append(made)
                wisp.readServers(of: computer)
                wisp.say("\(made.name.text) is made")
                wisp.paths[wisp.tab] = [.server(ServerID(computer: computer, id: made.id.text))]
            }
            making = false
        }
    }
}

/// A friend's server you were given a role on.
struct Moderate: View {
    let computer: String
    let server: JSON
    @State private var wisp = Wisp.shared
    @State private var view: JSON = .null
    @State private var problem: String?
    @State private var slow = false
    @State private var command = ""
    @State private var name = ""

    var body: some View {
        let powers = Set(view.powers.texts.isEmpty ? server.powers.texts : view.powers.texts), can = { (power: String) in powers.contains(power) || powers.contains("operator") && !power.hasPrefix("wisp-") }
        Page(title: server.serverName.text, sub: "\(server.hostName.text)'s, you're \(server.role.text)") {
            if !view.exists { away } else {
                HStack(spacing: 10) {
                    Lantern(lit: view.state.text == "running", width: 20)
                    Text(view.state.text == "running" ? "On, \(view.players.all.count) of \(view.maxPlayers.int) playing" : Doing(view).words()).font(.fig(16))
                }
                .foregroundStyle(Color.cream).padding(.top, 14)
                if can("wisp-power") {
                    HStack(spacing: 10) {
                        if view.state.text == "running" {
                            Button("Restart") { act(["kind": "restart"]) }.buttonStyle(.shrine(.wood, wide: true))
                            Button("Stop") { act(["kind": "stop"]) }.buttonStyle(.shrine(.danger, wide: true))
                        } else { Button("Start") { act(["kind": "start"]) }.buttonStyle(.shrine(.paper, wide: true)) }
                    }
                    .padding(.top, 14)
                }
                Heading("Playing now")
                Frame {
                    if view.players.all.isEmpty { Line("Nobody") }
                    ForEach(view.players.texts, id: \.self) { one in
                        HStack(spacing: 8) {
                            Line(title: one) { Face(name: one, size: 36) } end: { EmptyView() }
                            if can("kick") { Button("Kick") { act(["kind": "kick", "name": .string(one)]) }.buttonStyle(.shrine(.wood, small: true)) }
                            if can("ban") { Button("Ban") { act(["kind": "ban", "name": .string(one)]) }.buttonStyle(.shrine(.danger, small: true)) }
                        }
                    }
                }
                if can("whitelist") {
                    Heading("Who gets in")
                    HStack(spacing: 8) {
                        Field(placeholder: "Minecraft name", text: $name).textInputAutocapitalization(.never).autocorrectionDisabled()
                        Button("Add") { act(["kind": "whitelist", "name": .string(name), "add": true]); name = "" }.buttonStyle(.shrine(.paper, small: true)).disabled(name.isEmpty)
                    }
                    .padding(.bottom, 10)
                    Frame { ForEach(view.whitelist.texts, id: \.self) { one in HStack { Line(one); Button("Take off") { act(["kind": "whitelist", "name": .string(one), "add": false]) }.buttonStyle(.shrine(.wood, small: true)) } } }
                }
                if can("ban"), !view.banned.all.isEmpty {
                    Heading("Banned")
                    Frame { ForEach(view.banned.texts, id: \.self) { one in HStack { Line(one); Button("Let back in") { act(["kind": "pardon", "name": .string(one)]) }.buttonStyle(.shrine(.wood, small: true)) } } }
                }
                if can("wisp-console") {
                    Heading("Console")
                    VStack(alignment: .leading, spacing: 3) { ForEach(Array(view.console.texts.suffix(40).enumerated()), id: \.offset) { Text($0.element).font(.system(size: 12, design: .monospaced)).foregroundStyle(Color.soft) } }.padding(.bottom, 10)
                    WriteBar(placeholder: "Type a command", text: $command) { act(["kind": "command", "command": .string(command)]); command = "" }
                }
            }
        }
        // Asked again at once when they come back, or the computer that asks does.
        .task(id: [wisp.hostOn(server), through?.reachable]) { while !Task.isCancelled { await look(); try? await Task.sleep(for: .seconds(8)) } }
        .task { try? await Task.sleep(for: .seconds(2.5)); slow = true }
        .refreshable { await look() }
        .animation(.easeOut(duration: 0.25), value: view.exists)
    }

    private var through: Computer? { wisp.computer(computer) }

    /// Why there's nothing to see yet. Whether they're there is known before they answer.
    @ViewBuilder private var away: some View {
        let host = server.hostName.text
        if through?.way == "off" {
            Empty(ghost: "g-sleep", title: "\(through?.name ?? "Your computer") is off", sub: "Wisp there asks \(host) for you. Turn it on and open Wisp.")
        } else if wisp.hostOn(server) == false {
            let friend = wisp.friends.friends.all.first { $0.code.text == server.host.text }, seen = friend?.lastSeen.date
            Empty(ghost: "g-sleep", title: "\(host) isn't on right now", sub: "This server is on their computer, so it can be reached once Wisp is open there.\(seen.map { " They were last here \(agoSaid($0))." } ?? "")")
            if friend != nil { Button("Write to \(host)") { wisp.open(.chat("friend:\(server.host.text)")) }.buttonStyle(.shrine(.wood, wide: true)).padding(.top, 14) }
            Small("It shows up here by itself when they're back.").padding(.top, 4)
        } else if let problem {
            Empty(ghost: "g-sleep", title: "Can't open it yet", sub: problem)
            Small("Still trying.")
        } else {
            Waiting()
            if slow { Text("Asking \(host)'s computer").font(.fig(15)).foregroundStyle(Color.soft).frame(maxWidth: .infinity).transition(.opacity) }
        }
    }

    private func ask(_ action: JSON) async throws -> JSON { try await wisp.ask(computer, "moderate_server", ["host": server.host, "serverId": server.serverId, "action": action]) }
    private func look() async {
        do { view = try await ask(["kind": "look"]); problem = nil } catch { if !view.exists { problem = error.localizedDescription } }
    }
    private func act(_ action: JSON) { Task { await wisp.attempt { view = try await ask(action) } } }
}
