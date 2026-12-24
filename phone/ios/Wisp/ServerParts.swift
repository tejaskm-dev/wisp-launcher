import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

// MARK: Mods and plugins

struct Mods: View {
    let id: ServerID
    @State private var wisp = Wisp.shared
    @State private var content: JSON = .null
    @State private var updates: [JSON] = []
    @State private var picking = false
    @State private var busy = false
    @State private var changing = false

    var body: some View {
        let server = wisp.server(id), doing = Doing(server), word = content.kind.text == "plugins" ? "plugins" : "mods"
        Page(title: doing.plugins ? "Plugins" : "Mods", sub: "\(server.name.text), \(doing.runs)") {
            if !content.exists { Waiting() } else if content.kind.some == nil {
                Empty(ghost: "g-crate", title: "Plain Minecraft takes no mods", sub: "Change what it runs. The world and players stay.")
                Button("Change what it runs") { changing = true }.buttonStyle(.shrine(.paper, wide: true)).padding(.top, 10)
            } else {
                HStack(spacing: 10) {
                    Button("Add \(word)") { wisp.open(.addMods(id)) }.buttonStyle(.shrine(.paper, wide: true)).opens(.addMods(id))
                    Button("From a file") { picking = true }.buttonStyle(.shrine(.wood))
                }
                .padding(.top, 10)
                if let instance = content.instanceName.some { Small("It shares its mods with \(instance), so players who join through Wisp get the same ones.") }
                if !updates.isEmpty {
                    Heading(updates.count == 1 ? "1 update" : "\(updates.count) updates")
                    Button(busy ? "Updating" : "Update all") { update(nil) }.buttonStyle(.shrine(.wood, wide: true)).disabled(busy)
                }
                Heading("On this server")
                if content.items.all.isEmpty { Empty(ghost: "g-book", title: "No \(word) yet", sub: "Add some from Modrinth, or a file of your own.") } else {
                    Frame { ForEach(content.items.all, id: \.["file"]) { row($0) } }
                }
                if !server.setAside.all.isEmpty {
                    Heading("Set aside")
                    Small("These stopped the server from starting, so Wisp took them off.").padding(.bottom, 8)
                    Frame {
                        ForEach(server.setAside.all, id: \.["file"]) { item in
                            HStack {
                                Line(item.name.text)
                                Button("Put back") { Task { await wisp.act(id, "put_back_server_mod", ["file": item.file]); await read() } }.buttonStyle(.shrine(.wood, small: true))
                            }
                        }
                    }
                }
                Heading("What it runs")
                Frame { Button { changing = true } label: { Line(doing.runs, sub: "Change to another kind of server") { Chevron() } }.buttonStyle(RowButton()) }
                if doing.on { Small("Changes count once the server restarts.") }
            }
        }
        .task(id: "\(server.modCount.int) \(doing.runs)") { await read() }
        .fileImporter(isPresented: $picking, allowedContentTypes: [UTType(filenameExtension: "jar") ?? .data]) { result in
            guard case .success(let url) = result else { return }
            Task { await send(url) }
        }
        .clothSheet(isPresented: $changing) { Platforms(id: id) }
    }

    @ViewBuilder private func row(_ item: JSON) -> some View {
        let update = updates.first { $0.file == item.file }
        HStack(spacing: 8) {
            Menu {
                if update != nil { Button("Update to \(update!.version.text)") { self.update([item.file.text]) } }
                Button("Remove", role: .destructive) {
                    wisp.question = Question(title: "Remove \(item.name.text)?", text: Doing(wisp.server(id)).on ? "It's gone once the server restarts." : "You can add it again later.", yes: "Remove it", no: "Keep it") {
                        Task { await wisp.attempt { content = try await wisp.ask(id, "remove_server_content", ["file": item.file]) } }
                    }
                }
            } label: { Line(item.name.text, sub: update == nil ? item.version.text : "\(item.version.text), \(update!.version.text) is out") }
            Switch(title: "", on: item.enabled.on) { on in Task { await wisp.attempt { content = try await wisp.ask(id, "set_server_content_enabled", ["file": item.file, "enabled": .flag(on)]) } } }
                .frame(width: 76)
                .accessibilityLabel(item.name.text)
        }
    }

    private func read() async {
        guard await wisp.attempt({ content = try await wisp.ask(id, "get_server_content") }), content.kind.some != nil else { return }
        updates = (try? await wisp.ask(id, "get_server_content_updates"))?.all ?? []
    }

    private func update(_ files: [String]?) {
        busy = true
        Task {
            if await wisp.attempt({ content = try await wisp.ask(id, "update_server_content", ["files": files.map { JSON($0) } ?? .null]) }) { updates = (try? await wisp.ask(id, "get_server_content_updates"))?.all ?? [] }
            busy = false
        }
    }

    private func send(_ url: URL) async {
        let open = url.startAccessingSecurityScopedResource()
        defer { if open { url.stopAccessingSecurityScopedResource() } }
        guard let data = try? Data(contentsOf: url) else { return wisp.say("Couldn't read that file", bad: true) }
        wisp.say("Sending \(url.lastPathComponent)")
        if await wisp.attempt({ _ = try await wisp.ask(id, "companion_add_file", ["name": .string(url.lastPathComponent), "data": .string(data.base64EncodedString())]) }) {
            wisp.say("\(url.lastPathComponent) is on the server")
            await read()
        }
    }
}

private struct Platforms: View {
    let id: ServerID
    @State private var wisp = Wisp.shared
    @State private var busy = false
    @Environment(\.dismiss) private var dismiss
    static let all: [(id: String, name: String, about: String)] = [
        ("vanilla", "Vanilla", "Plain Minecraft"), ("paper", "Paper", "Plugins, and quick"), ("purpur", "Purpur", "Paper with more to set"), ("folia", "Folia", "Plugins, for many players"), ("spigot", "Spigot", "Plugins, the classic"),
        ("fabric", "Fabric", "Mods, light and quick"), ("quilt", "Quilt", "Mods, close to Fabric"), ("neoforge", "NeoForge", "Mods, big packs"), ("forge", "Forge", "Mods, older packs"),
    ]
    var body: some View {
        let server = wisp.server(id), now = server.software.some ?? server.loader.text
        SheetTitle(title: "What should it run?", sub: "The world, players and settings stay. A backup is a good idea first.")
        if busy { Waiting() } else {
            Frame {
                ForEach(Self.all, id: \.id) { one in
                    Button {
                        busy = true
                        Task {
                            if await wisp.act(id, "set_server_platform", ["platform": .string(one.id)], done: "It runs \(one.name) now") { dismiss() }
                            busy = false
                        }
                    } label: { Line(one.name, sub: one.about) { if one.id == now { Lantern(lit: true, width: 20) } } }
                    .buttonStyle(RowButton()).disabled(one.id == now)
                }
            }
        }
    }
}

/// Modrinth, only what works on this server.
struct AddMods: View {
    let id: ServerID
    @State private var wisp = Wisp.shared
    @State private var query = ""
    @State private var sort = "relevance"
    @State private var hits: [JSON] = []
    @State private var total = 0
    @State private var reading = true
    @State private var adding: Set<String> = []
    @State private var added: Set<String> = []
    @State private var about: JSON?

    var body: some View {
        let plugins = Doing(wisp.server(id)).plugins
        ScrollView {
            LazyVStack(spacing: 0) {
                ForEach(hits, id: \.["id"]) { hit in
                    row(hit)
                    Rectangle().fill(Color.line.opacity(0.6)).frame(height: 1)
                }
                if reading { Waiting() } else if hits.isEmpty { Empty(ghost: "g-map", title: "Nothing by that name works here", sub: "Try another word.") } else if hits.count < total {
                    Color.clear.frame(height: 40).onAppear { Task { await search(more: true) } }
                }
            }
            .padding(.horizontal, 18)
            .padding(.bottom, 30)
        }
        .scrollDismissesKeyboard(.immediately)
        .safeAreaInset(edge: .top, spacing: 0) {
            VStack(spacing: 10) {
                HStack(spacing: 6) {
                    BackButton()
                    Text(plugins ? "Add plugins" : "Add mods").font(.pix(23, relativeTo: .title2)).foregroundStyle(Color.cream)
                    Spacer()
                    Menu {
                        Picker("Sort by", selection: $sort) { ForEach([("relevance", "Best match"), ("downloads", "Most downloaded"), ("follows", "Most followed"), ("newest", "Newest"), ("updated", "Updated lately")], id: \.0) { Text($0.1).tag($0.0) } }
                    } label: { Text("Sort").font(.fig(15, .bold)).foregroundStyle(Color.cream).padding(.horizontal, 16).frame(height: 40).background { Wood() } }
                }
                Field(placeholder: "Search Modrinth", text: $query).autocorrectionDisabled().submitLabel(.search).padding(.horizontal, 8)
            }
            .padding(.horizontal, 10).padding(.bottom, 10)
            .background { Color.ink.opacity(0.96).ignoresSafeArea() }
        }
        // What's on it already says so.
        .task { if let known = try? await wisp.ask(id, "get_server_content") { added.formUnion(known.items.all.compactMap(\.projectId.some)) } }
        .task(id: [query, sort]) {
            try? await Task.sleep(for: .milliseconds(query.isEmpty ? 0 : 350))
            if !Task.isCancelled { await search(more: false) }
        }
        .clothSheet(item: Binding { about.map(Hit.init) } set: { about = $0?.hit }) { item in
            HStack(spacing: 14) { icon(item.hit, 58); Text(item.hit.title.text).font(.pix(23, relativeTo: .title2)) }.padding(.bottom, 10)
            Text(item.hit.description.text).foregroundStyle(Color.cream)
            Small("By \(item.hit.author.text). \(item.hit.downloads.int.formatted(.number.notation(.compactName))) downloads.").padding(.bottom, 16)
            Button(added.contains(item.id) ? "It's on the server" : "Add to the server") { add(item.hit); about = nil }.buttonStyle(.shrine(.paper, wide: true)).disabled(added.contains(item.id) || adding.contains(item.id))
            Link("Open on Modrinth", destination: URL(string: "https://modrinth.com/project/\(item.hit.slug.text)") ?? URL(string: "https://modrinth.com")!).font(.fig(16, .semibold)).foregroundStyle(Color.amber).frame(maxWidth: .infinity).padding(.top, 14)
        }
    }

    private struct Hit: Identifiable {
        let hit: JSON
        var id: String { hit.id.text }
    }

    private func icon(_ hit: JSON, _ size: CGFloat) -> some View {
        AsyncImage(url: URL(string: hit.iconUrl.text)) { $0.resizable().scaledToFill() } placeholder: { Pic("i-crate").padding(8).background(Color.lacquer) }
            .frame(width: size, height: size).clipShape(.rect(cornerRadius: 4))
    }

    private func row(_ hit: JSON) -> some View {
        let key = hit.id.text
        return HStack(spacing: 10) {
            Button { about = hit } label: { Line(title: hit.title.text, sub: hit.description.text) { icon(hit, 46) } end: { EmptyView() } }.buttonStyle(RowButton())
            Button(added.contains(key) ? "On it" : adding.contains(key) ? "Adding" : "Add") { add(hit) }.buttonStyle(.shrine(.paper, small: true)).disabled(added.contains(key) || adding.contains(key)).accessibilityLabel(added.contains(key) ? "\(hit.title.text) is on the server" : "Add \(hit.title.text)")
        }
    }

    private func search(more: Bool) async {
        guard !more || !reading else { return }
        reading = true
        if !more { hits = [] }
        let asked = query
        await wisp.attempt {
            let found = try await wisp.ask(id, "search_server_content", ["query": .string(asked), "offset": .number(Double(more ? hits.count : 0)), "sort": .string(sort), "categories": []])
            guard asked == query else { return }
            let known = Set(hits.map(\.id.text))
            hits += found.hits.all.filter { !known.contains($0.id.text) }
            total = found.hits.all.isEmpty ? hits.count : found.total.int
        }
        reading = false
    }

    private func add(_ hit: JSON) {
        let key = hit.id.text
        adding.insert(key)
        Task {
            if await wisp.attempt({ _ = try await wisp.ask(id, "install_server_content", ["projectId": .string(key)]) }) {
                added.insert(key)
                wisp.say(Doing(wisp.server(id)).on ? "\(hit.title.text) is added. It counts once the server restarts" : "\(hit.title.text) is added")
                wisp.readServers(of: id.computer)
            }
            adding.remove(key)
        }
    }
}

// MARK: World and backups

struct World: View {
    let id: ServerID
    @State private var wisp = Wisp.shared
    @State private var backups: JSON = .null
    @State private var saving = false
    @State private var swapping = false

    var body: some View {
        let server = wisp.server(id), doing = Doing(server)
        Page(title: "World and backups", sub: server.name.text) {
            HStack(spacing: 10) {
                Button(saving ? "Backing up" : "Back up now") {
                    saving = true
                    Task {
                        if await wisp.attempt({ _ = try await wisp.ask(id, "back_up_server") }) { wisp.say("The world is backed up"); await read() }
                        saving = false
                    }
                }
                .buttonStyle(.shrine(.paper, wide: true)).disabled(saving || !server.worldExists.on)
                Button("Swap world") { swapping = true }.buttonStyle(.shrine(.wood)).disabled(doing.awake)
            }
            .padding(.top, 10)
            if doing.awake { Small("Stop the server to swap its world or go back to a backup.") }
            Heading("Backups")
            Frame { Switch(title: "Back up by itself", sub: "Before it starts and when it stops. Only what changed takes room.", on: server.backups.on) { on in Task { await wisp.act(id, "update_hosted_server", ["changes": ["backups": .flag(on)]]) } } }.padding(.bottom, 12)
            if !backups.exists { Waiting() } else if backups.all.isEmpty { Empty(ghost: "g-book", title: "No backups yet") } else {
                Frame {
                    ForEach(backups.all, id: \.["id"]) { backup in
                        HStack {
                            Line(backup.label.some ?? ago(backup.createdAt.date), sub: "\(backup.label.some == nil ? why(backup.reason.text) : ago(backup.createdAt.date)), \(Int64(backup.totalBytes.double).formatted(.byteCount(style: .file)))")
                            Button("Go back") {
                                wisp.question = Question(title: "Go back to this backup?", text: "The world becomes what it was \(agoSaid(backup.createdAt.date)). How it is now is backed up first.", yes: "Go back", no: "Keep it as it is") {
                                    Task { if await wisp.attempt({ _ = try await wisp.ask(id, "restore_server_backup", ["backup": backup.id]) }) { wisp.say("The world is back as it was"); await read() } }
                                }
                            }
                            .buttonStyle(.shrine(.wood, small: true)).disabled(doing.awake)
                        }
                    }
                }
            }
        }
        .task(id: doing.state) { await read() }
        .clothSheet(isPresented: $swapping) { PickWorld(computer: id.computer, title: "Which world?", sub: "A copy goes on the server. What's there now is backed up first.") { world in
            swapping = false
            Task { await wisp.act(id, "set_server_world", ["source": ["instanceId": world.instanceId, "folder": world.folder]], done: "\(world.name.text) is on the server") }
        } }
    }

    private func read() async { await wisp.attempt { backups = try await wisp.ask(id, "get_server_backups") } }
    private func why(_ reason: String) -> String { ["manual": "By hand", "before-restore": "Before going back", "sync": "From sync"][reason] ?? "By itself" }
}

struct PickWorld: View {
    let computer: String
    let title: String
    let sub: String
    let pick: (JSON) -> Void
    @State private var worlds: JSON = .null
    var body: some View {
        SheetTitle(title: title, sub: sub)
        if !worlds.exists { Waiting() } else if worlds.all.isEmpty { Small("There are no worlds on that computer yet.") } else {
            Frame {
                ForEach(worlds.all, id: \.["id"]) { world in
                    Button { pick(world) } label: {
                        Line(title: world.name.text, sub: "\(world.instanceName.text), played \(agoSaid(world.lastPlayed.date))") {
                            if let icon = world.icon.some.flatMap(Art.inline) { Image(uiImage: icon).resizable().frame(width: 42, height: 42) } else { Pic("i-globe").frame(width: 38) }
                        } end: { Chevron() }
                    }
                    .buttonStyle(RowButton())
                }
            }
        }
        Color.clear.frame(height: 0).task { await Wisp.shared.attempt { worlds = try await Wisp.shared.ask(computer, "get_home").worlds } }
    }
}

// MARK: How it looks

struct ServerLook: View {
    let id: ServerID
    @State private var wisp = Wisp.shared
    @State private var message = ""
    @State private var icon: String?
    @State private var was: JSON = .null
    @State private var photo: PhotosPickerItem?
    @State private var saving = false

    private static let colours: [(code: Character, colour: Color, name: String)] = [
        ("f", .white, "White"), ("7", Color(white: 0.67), "Grey"), ("8", Color(white: 0.33), "Dark grey"), ("c", Color(red: 1, green: 0.33, blue: 0.33), "Red"), ("4", Color(red: 0.67, green: 0, blue: 0), "Dark red"), ("6", Color(red: 1, green: 0.67, blue: 0), "Gold"),
        ("e", Color(red: 1, green: 1, blue: 0.33), "Yellow"), ("a", Color(red: 0.33, green: 1, blue: 0.33), "Green"), ("2", Color(red: 0, green: 0.67, blue: 0), "Dark green"), ("b", Color(red: 0.33, green: 1, blue: 1), "Aqua"), ("3", Color(red: 0, green: 0.67, blue: 0.67), "Teal"),
        ("9", Color(red: 0.33, green: 0.33, blue: 1), "Blue"), ("1", Color(red: 0, green: 0, blue: 0.67), "Dark blue"), ("d", Color(red: 1, green: 0.33, blue: 1), "Pink"), ("5", Color(red: 0.67, green: 0, blue: 0.67), "Purple"), ("0", .black, "Black"),
    ]

    var body: some View {
        let server = wisp.server(id)
        Page(title: "How it looks", sub: server.name.text) {
            Heading("In the game's list")
            HStack(alignment: .top, spacing: 10) {
                Group { if let icon, let image = Art.inline(icon) { Image(uiImage: image).interpolation(.none).resizable() } else { Pic("i-server").padding(8) } }.frame(width: 64, height: 64).background(Color.black)
                VStack(alignment: .leading, spacing: 3) {
                    HStack { Text(server.name.text).foregroundStyle(.white).lineLimit(1); Spacer(); Text("\(Doing(server).players.count)/\(server.maxPlayers.int)").foregroundStyle(Color(white: 0.67)) }
                    Text(Self.styled(message.isEmpty ? "A Minecraft Server" : message)).lineLimit(2)
                }
                .font(.system(size: 13.5, weight: .medium, design: .monospaced))
            }
            .padding(12).background(Color.black.opacity(0.75))
            Heading("Message")
            Field(placeholder: "Two lines, any colours", text: $message, multiline: true)
            ScrollView(.horizontal) {
                HStack(spacing: 6) {
                    ForEach([("l", "Bold"), ("o", "Italic"), ("n", "Underline"), ("r", "Plain")], id: \.0) { code, name in Button(name) { message += "§\(code)" }.buttonStyle(.shrine(.wood, small: true)) }
                    ForEach(Self.colours, id: \.code) { one in
                        Button { message += "§\(one.code)" } label: { Rectangle().fill(one.colour).frame(width: 30, height: 30).border(Color.line, width: 2).frame(width: 40, height: 44) }.buttonStyle(.plain).accessibilityLabel(one.name)
                    }
                }
                .padding(.horizontal, 18)
            }
            .scrollIndicators(.hidden).padding(.horizontal, -18).padding(.top, 10)
            Small("A colour counts for what you type after it.")
            Heading("Icon")
            HStack(spacing: 10) {
                PhotosPicker(selection: $photo, matching: .images) { Text("Choose a picture") }.buttonStyle(.shrine(.wood, wide: true))
                if icon != nil { Button("Remove") { icon = nil }.buttonStyle(.shrine(.wood)) }
            }
            Button(saving ? "Saving" : "Save") { save() }.buttonStyle(.shrine(.paper, wide: true)).padding(.top, 26).disabled(saving || (message == was.motd.text && icon == was.icon.some))
            if was.waiting.on { Small("Players see it once the server restarts.") }
        }
        .task {
            await wisp.attempt { take(try await wisp.ask(id, "get_server_look")) }
        }
        .onChange(of: photo) {
            Task {
                guard let data = try? await photo?.loadTransferable(type: Data.self), let picture = UIImage(data: data) else { return }
                icon = Self.small(picture)
            }
        }
    }

    private func take(_ look: JSON) {
        was = look
        message = look.motd.text
        icon = look.icon.some
    }

    private func save() {
        saving = true
        Task {
            await wisp.attempt { take(try await wisp.ask(id, "set_server_look", ["motd": .string(message), "icon": JSON(icon)])); wisp.say("Saved") }
            saving = false
        }
    }

    /// 64 by 64, cut from the middle: what the game takes.
    private static func small(_ picture: UIImage) -> String? {
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let image = UIGraphicsImageRenderer(size: CGSize(width: 64, height: 64), format: format).pngData { _ in
            let scale = 64 / min(picture.size.width, picture.size.height), size = CGSize(width: picture.size.width * scale, height: picture.size.height * scale)
            picture.draw(in: CGRect(x: (64 - size.width) / 2, y: (64 - size.height) / 2, width: size.width, height: size.height))
        }
        return "data:image/png;base64,\(image.base64EncodedString())"
    }

    static func styled(_ text: String) -> AttributedString {
        var out = AttributedString(), colour = Color(white: 0.67), bold = false, italic = false, under = false, codes = false
        for letter in text {
            if codes {
                codes = false
                let code = Character(letter.lowercased())
                if let found = colours.first(where: { $0.code == code }) { (colour, bold, italic, under) = (found.colour, false, false, false) }
                switch code {
                case "l": bold = true
                case "o": italic = true
                case "n": under = true
                case "r": (colour, bold, italic, under) = (Color(white: 0.67), false, false, false)
                default: break
                }
                continue
            }
            if letter == "§" { codes = true; continue }
            var one = AttributedString(String(letter))
            one.foregroundColor = colour
            var font = Font.system(size: 13.5, weight: bold ? .heavy : .medium, design: .monospaced)
            if italic { font = font.italic() }
            one.font = font
            if under { one.underlineStyle = .single }
            out += one
        }
        return out
    }
}

// MARK: Ways in

struct Connections: View {
    let id: ServerID
    @State private var wisp = Wisp.shared
    @State private var playit: JSON = .null
    @State private var log: [JSON] = []
    @State private var reports: [JSON] = []
    @State private var check: JSON = .null
    @State private var busy = ""
    @State private var problemsOnly = false

    var body: some View {
        let server = wisp.server(id), place = wisp.computer(id.computer)?.name ?? "your computer"
        Page(title: "Ways in", sub: server.name.text) {
            Heading("From anywhere")
            Frame {
                if let address = server.address.some { Copy(label: "Works in any launcher", value: address) } else { Line("No address yet", sub: "Only people on your Wi-Fi can join by address.") }
                if let code = server.code.some { Copy(label: "Wisp code", value: code) }
                if let lan = server.lanAddress.some { Copy(label: "On your Wi-Fi", value: lan) }
            }
            if let problem = playit.problem.some { Small("\(problem) Open Wisp on \(place) to link it: playit asks you to sign in there.", color: .amber) }
            HStack(spacing: 10) {
                if server.address.some == nil {
                    // While Wisp tries by itself, the countdown has the button.
                    if server.addressProblem.some == nil { Button(busy == "address" ? "Getting it" : "Get an address") { run("address") { await wisp.act(id, "set_up_server_address", done: "It has an address now") } }.buttonStyle(.shrine(.paper, wide: true)) }
                } else {
                    Button(busy == "check" ? "Checking" : "Check it") { run("check") { await wisp.attempt { check = try await wisp.ask(id, "check_server_address") } } }.buttonStyle(.shrine(.wood, wide: true))
                }
            }
            .disabled(!busy.isEmpty).padding(.top, 12)
            if playit.builtIn.on, playit.linked.on, playit.problem.some == nil { Playit(id: id, playit: playit) }
            if check.exists { Small(check.reachable.on ? "It answers from the internet, as a game would see it." : check.hint.text) }

            Heading("Phones and tablets")
            Frame {
                Switch(title: "Phones can join", sub: phoneWords(server), on: server.phonePlay.exists) { on in Task { await wisp.act(id, "set_phones", ["on": .flag(on)]) } }.disabled(server.phonesCannot.some != nil || (!server.phonePlay.exists && server.phonesFit.exists && !server.phonesFit.on))
                if let host = server.phonePlay.host.some ?? server.phonePlay.lanHost.some { Copy(label: "Address for phones", value: "\(host), port \(server.phonePlay.host.some == nil ? server.phonePlay.lanPort.int : server.phonePlay.port.int)") }
            }
            if server.voiceChat.on || server.voice.exists {
                Heading("Voice chat")
                Frame {
                    HStack {
                        Line("Simple Voice Chat", sub: server.voice.exists ? server.voice.address.some ?? "Works on your Wi-Fi" : "Give it a way in, so friends hear each other")
                        Button(server.voice.exists ? "Take off" : "Set up") { run("voice") { await wisp.act(id, server.voice.exists ? "remove_voice_chat" : "set_up_voice_chat") } }.buttonStyle(.shrine(.wood, small: true)).disabled(!busy.isEmpty)
                    }
                }
            }
            Heading("How it's reached")
            Frame {
                Switch(title: "Friends join through Wisp", sub: "They press Join, and Wisp brings them the mods.", on: server.friendsJoin.on) { set("friendsJoin", .flag($0)) }
                Switch(title: "Open the router's port", sub: "A direct way in, where the router allows it.", on: server.openPort.on) { set("openPort", .flag($0)) }
            }
            if !reports.isEmpty {
                Heading("Couldn't join")
                Frame { ForEach(reports, id: \.["receivedAt"]) { got in Line(got.report.player.text, sub: "\(got.report.cause.title.text). \(got.report.cause.hostFix.text)", bad: true) { Text(ago(got.receivedAt.date)).font(.fig(13)).foregroundStyle(Color.soft) } } }
            }
            HStack(alignment: .bottom) {
                Heading("What happened")
                Button(problemsOnly ? "Show all" : "Only problems") { problemsOnly.toggle() }.buttonStyle(.shrine(.wood, small: true))
            }
            let shown = log.filter { !problemsOnly || $0.level.text != "info" }.suffix(60).reversed()
            if shown.isEmpty { Small("Nothing yet.") } else {
                Frame {
                    ForEach(Array(shown.enumerated()), id: \.offset) { _, entry in
                        HStack(alignment: .top, spacing: 10) {
                            Text(entry.at.date?.formatted(date: .omitted, time: .shortened) ?? "").font(.fig(13)).foregroundStyle(Color.soft).frame(width: 62, alignment: .leading)
                            Text(entry["text"].text).font(.fig(14.5)).foregroundStyle(entry.level.text == "problem" ? Color.emberSoft : entry.level.text == "warn" ? .amber : .cream).frame(maxWidth: .infinity, alignment: .leading)
                        }
                        .padding(.vertical, 8)
                    }
                }
            }
        }
        .task(id: wisp.connections) {
            playit = (try? await wisp.ask(id.computer, "get_playit")) ?? .null
            log = (try? await wisp.ask(id.computer, "get_connection_log", ["serverId": .string(id.id)]))?.all ?? log
            reports = (try? await wisp.ask(id.computer, "get_received_reports", ["serverId": .string(id.id)]))?.all ?? reports
        }
    }

    private func phoneWords(_ server: JSON) -> String {
        if let why = server.phonesCannot.some { return why }
        guard server.phonePlay.exists else { return server.phonesNeed.some ?? "Minecraft on phones, tablets and Windows." }
        return server.phonePlay.problem.some ?? ["ready": "Ready", "starting": "Getting ready", "restart": "Restart the server once", "stopped": "Ready when the server is on"][server.phonePlay.state.text] ?? ""
    }

    private func set(_ what: String, _ value: JSON) { Task { await wisp.act(id, "update_hosted_server", ["changes": [what: value]]) } }
    private func run(_ what: String, _ work: @escaping () async -> Bool) {
        busy = what
        Task { _ = await work(); busy = "" }
    }
}
