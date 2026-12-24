import SwiftUI

struct Home: View {
    @State private var wisp = Wisp.shared
    private var others: [(id: ServerID, server: JSON)] { wisp.everyServer.filter { $0.id != wisp.main } }

    var body: some View {
        ScrollViewReader { reader in
            ScrollView {
                VStack(spacing: 0) {
                    Group { if let main = wisp.main { Hero(id: main) } else { NoServers() } }
                        .overlay(alignment: .topTrailing) { HStack(spacing: 4) { WhoButton(); Gear() }.padding(.top, 60).padding(.trailing, 14) }
                        .id("top")
                    VStack(alignment: .leading, spacing: 0) {
                        Waiters()
                        lately
                        if !others.isEmpty {
                            Heading(others.count == 1 ? "Your other server" : "Your other servers")
                            Frame { ForEach(others.prefix(4), id: \.id) { ServerRow(id: $0.id, server: $0.server) } }
                        }
                    }
                    .padding(.horizontal, 18)
                }
                .padding(.bottom, 150)
            }
            .ignoresSafeArea(edges: .top)
            .ducksDock()
            .keepsName(wisp.main.map { wisp.server($0).name.text } ?? "Wisp", after: 385)
            .onChange(of: wisp.toTop) { if wisp.tab == .home { withAnimation { reader.scrollTo("top", anchor: .top) } } }
            .refreshable { await wisp.wake() }
        }
    }

    @ViewBuilder private var lately: some View {
        let chats = Talk.list(wisp.friends).filter { $0.unread > 0 }
        let news = wisp.lately.prefix(4)
        if !chats.isEmpty || !news.isEmpty {
            Heading("Since you left")
            Frame {
                ForEach(chats.prefix(3)) { TalkRow(talk: $0) }
                ForEach(Array(news), id: \.["id"]) { item in Line(item.title.text, sub: item.body.some ?? ago(item.at.date)) }
            }
        }
    }
}

/// The server Home is about: how it is, and the one thing to do with it.
struct Hero: View {
    let id: ServerID
    @Environment(\.calm) private var calm
    @State private var wisp = Wisp.shared
    var body: some View {
        let server = wisp.server(id), doing = Doing(server), here = wisp.computer(id.computer)?.reachable == true
        VStack(spacing: 0) {
            ZStack(alignment: .bottomLeading) {
                ZStack(alignment: .bottomLeading) {
                    Scene(lit: doing.on && here)
                    if Taste.shared.petals, !calm { Petals().opacity(doing.on ? 1 : 0.5) }
                    LinearGradient(stops: [.init(color: .ink.opacity(0), location: 0.6), .init(color: .ink.opacity(0.72), location: 0.8), .init(color: .ink, location: 0.98)], startPoint: .top, endPoint: .bottom)
                }
                .stretches()
                VStack(alignment: .leading, spacing: 9) {
                    // It stands on the name.
                    Mascot(awake: doing.awake && here).frame(width: 84).padding(.bottom, -11)
                    Button { wisp.open(.server(id)) } label: {
                        Text(server.name.text).font(.pix(35, relativeTo: .largeTitle)).foregroundStyle(Color.cream).multilineTextAlignment(.leading).lineLimit(2).minimumScaleFactor(0.7).shadow(color: .black.opacity(0.5), radius: 0, y: 3)
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(.isHeader)
                    HStack(spacing: 9) {
                        Lantern(lit: doing.on && here, width: 20)
                        Text(here ? doing.words(wisp.progress[id.id]) + (wisp.computers.count > 1 ? ", on \(wisp.computer(id.computer)?.name ?? "")" : "") : ComputerWay.words(wisp.computer(id.computer))).font(.fig(16)).foregroundStyle(Color.cream).contentTransition(.numericText())
                        if doing.on, here { Crowd(names: doing.players) }
                    }
                    .animation(.default, value: doing.players)
                }
                .padding(.horizontal, 18)
            }
            .frame(height: 540)
            HStack(spacing: 10) {
                MainButton(id: id)
                Button("Manage") { wisp.open(.server(id)) }.buttonStyle(.wood).opens(.server(id))
            }
            .padding(.horizontal, 18)
            .padding(.top, 18)
        }
    }
}

enum ComputerWay {
    static func words(_ computer: Computer?) -> String {
        guard let computer else { return "" }
        return switch computer.way {
        case "direct": "\(computer.name) is on"
        case "relayed": "\(computer.name) is on, reached the long way"
        case "looking": "Looking for \(computer.name)"
        default: "\(computer.name) is off, or Wisp is closed there"
        }
    }
}

struct Crowd: View {
    let names: [String]
    var body: some View {
        HStack(spacing: -7) { ForEach(names.prefix(5), id: \.self) { Face(name: $0, size: 30).transition(.scale) } }
    }
}

/// Start, or join, or how far along it is.
struct MainButton: View {
    let id: ServerID
    var small = false
    var wide = true
    @State private var wisp = Wisp.shared
    @State private var joining = false
    @State private var agreeing = false
    @State private var asked = false

    var body: some View {
        let server = wisp.server(id), doing = Doing(server), here = wisp.computer(id.computer)?.reachable == true
        Button {
            if doing.on { joining = true } else if server.eula.on { start() } else { agreeing = true }
        } label: {
            HStack(spacing: 9) {
                if !small, !doing.busy, !asked { Image(systemName: "play.fill").font(.system(size: 14)) }
                Text(doing.on ? "Join" : asked && !doing.busy ? "Waking up" : doing.busy ? doing.state == "stopping" ? "Stopping" : "Starting" : "Start").contentTransition(.opacity)
            }
        }
        .buttonStyle(.shrine(.paper, small: small, wide: wide))
        .disabled(!here || doing.busy || asked)
        .clothSheet(isPresented: $joining) { JoinSheet(id: id) }
        .clothSheet(isPresented: $agreeing) {
            SheetTitle(title: "Minecraft's rules", sub: "To run a server you agree to Minecraft's End User Licence Agreement. Read it first: it's Mojang's, and it's about what servers may and may not do.")
            Link("Read it on minecraft.net", destination: URL(string: "https://www.minecraft.net/eula")!).font(.fig(16, .semibold)).foregroundStyle(Color.amber).padding(.bottom, 18)
            Button("I agree, start it") {
                agreeing = false
                Task { if await wisp.act(id, "agree_server_eula") { start() } }
            }
            .buttonStyle(.shrine(.paper, wide: true))
        }
        .onChange(of: doing.state) { asked = false }
    }

    private func start() {
        asked = true
        Task {
            await wisp.act(id, "start_hosted_server")
            asked = false
        }
    }
}

struct JoinSheet: View {
    let id: ServerID
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL
    @State private var wisp = Wisp.shared
    @State private var asking = false
    var body: some View {
        let server = wisp.server(id), phone = server.phonePlay
        SheetTitle(title: "Join \(server.name.text)")
        VStack(spacing: 10) {
            if let host = phone.host.some ?? phone.lanHost.some, phone.state.text == "ready" {
                Button("Play on this iPhone") {
                    let port = phone.host.some == nil ? phone.lanPort.int : phone.port.int
                    dismiss()
                    // Minecraft on iPhone opens the link that adds a server and then adds nothing
                    // (Mojang's bug MCPE-244672); this one joins.
                    guard let link = URL(string: "minecraft://connect?serverUrl=\(host)&serverPort=\(port)") else { return }
                    openURL(link) { opened in if !opened { wisp.say("Minecraft isn't on this iPhone", bad: true) } }
                }
                .buttonStyle(.shrine(.paper, wide: true))
                Button("Play on \(wisp.computer(id.computer)?.name ?? "the computer")") { play() }.buttonStyle(.shrine(.wood, wide: true))
            } else {
                Button("Play on \(wisp.computer(id.computer)?.name ?? "the computer")") { play() }.buttonStyle(.shrine(.paper, wide: true))
                Small(phoneWhy(server))
            }
        }
        .disabled(asking)
    }

    private func phoneWhy(_ server: JSON) -> String {
        if let why = server.phonesCannot.some { return "Phones can't join this one. \(why)" }
        if server.phonePlay.exists { return server.phonePlay.problem.some ?? (server.phonePlay.state.text == "restart" ? "Restart the server once and phones can join too." : "Phones can join in a moment.") }
        return "To play on this iPhone too, turn on phones under Ways in."
    }

    private func play() {
        asking = true
        Task {
            if await wisp.attempt({ _ = try await wisp.ask(id, "play_hosted_server") }) {
                wisp.say("Minecraft is opening on \(wisp.computer(id.computer)?.name ?? "the computer")")
                dismiss()
            }
            asking = false
        }
    }
}

struct ServerRow: View {
    let id: ServerID
    let server: JSON
    /// Says which computer it's on, where that isn't clear already.
    var says = true
    @State private var wisp = Wisp.shared
    var body: some View {
        let doing = Doing(server), here = wisp.computer(id.computer)?.reachable == true
        HStack(spacing: 10) {
            Button { wisp.open(.server(id)) } label: {
                Line(title: server.name.text, sub: here ? doing.words(wisp.progress[id.id]) + (says && wisp.computers.count > 1 ? ", on \(wisp.computer(id.computer)?.name ?? "")" : "") : doing.runs, bad: doing.state == "crashed") { Lantern(lit: doing.on && here).padding(.horizontal, 3) } end: { EmptyView() }
            }
            .buttonStyle(RowButton())
            .opens(.server(id))
            if here, !doing.on { MainButton(id: id, small: true, wide: false) } else { Chevron() }
        }
    }
}

/// People waiting for an answer from you.
struct Waiters: View {
    @State private var wisp = Wisp.shared
    var body: some View {
        let friends = wisp.friends
        VStack(spacing: 14) {
            ForEach(friends.incoming.all, id: \.["code"]) { ask in
                Card(who: ask.profile, title: "\(ask.profile.name.text) wants to be friends", sub: ask.note.some ?? ago(ask.at.date), yes: "Accept", no: "Decline", report: Reported(name: ask.profile.name.text, key: ask.code.text, message: ask.note.text, at: ask.at.double)) { yes in
                    try await act(yes ? "accept_friend" : "decline_friend", ["code": ask.code])
                }
            }
            ForEach(wisp.serverInvites, id: \.["at"]) { invite in
                // How it is now, where that's known: the invite only says how it was.
                let server = wisp.friends.friends.all.first { $0.code == invite.from }?.hosting.all.first { $0.id == invite.server.id } ?? invite.server
                Card(who: friend(invite.from.text), title: "\(friend(invite.from.text).name.text) invites you to \(invite.server.name.text)", sub: server.phones.some != nil ? "You can join from this iPhone." : wisp.isOwn ? "Phones can't join it yet." : "Join it from Wisp on your computer.", yes: server.phones.some != nil ? "Join" : nil, no: "Got it") { yes in
                    if yes { wisp.door = FriendDoor(host: friend(invite.from.text).name.text, server: server) } else { wisp.putAway(invite) }
                }
            }
            ForEach(friends.invites.all, id: \.["at"]) { invite in
                Card(who: friend(invite.from.text), title: "\(friend(invite.from.text).name.text) invites you to \(invite.party.name.some ?? "a group")", sub: invite.party.members.all.count == 1 ? "It's the two of you so far" : "\(invite.party.members.all.count) people are in it", yes: "Join", no: "Not now") { yes in
                    try await act(yes ? "join_party" : "decline_party", ["partyId": invite.party.id])
                }
            }
        }
        .padding(.top, friends.incoming.all.isEmpty && friends.invites.all.isEmpty && wisp.serverInvites.isEmpty ? 0 : 20)
        .animation(.spring(duration: 0.4), value: friends)
        .animation(.spring(duration: 0.4), value: wisp.invitesAway)
    }

    private func friend(_ code: String) -> JSON {
        let known = wisp.friends.friends.all.first { $0.code.text == code } ?? .null
        return ["name": .string(known.name.some ?? "A friend"), "face": known.profile.face]
    }

    private func act(_ method: String, _ params: JSON) async throws {
        try await Engine.call("friend", ["method": .string(method), "params": params])
        wisp.readFriends()
    }

    private struct Card: View {
        let who: JSON
        let title: String
        let sub: String
        let yes: String?
        let no: String?
        /// Asked by someone you may not know: they can be reported from here.
        var report: Reported?
        let answer: (Bool) async throws -> Void
        @State private var busy = false
        var body: some View {
            VStack(spacing: 12) {
                HStack(spacing: 13) {
                    Face(name: who.name.text, face: who.face.some)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(title).font(.fig(16.5, .semibold)).foregroundStyle(Color.cream)
                        if !sub.isEmpty { Text(sub).font(.fig(14.5)).foregroundStyle(Color.soft) }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                if yes != nil || no != nil {
                    HStack(spacing: 10) {
                        if let yes { Button(yes) { reply(true) }.buttonStyle(.shrine(.paper, small: true, wide: true)) }
                        if let no { Button(no) { reply(false) }.buttonStyle(.shrine(.wood, small: true, wide: true)) }
                    }
                    .disabled(busy)
                }
                if let report { Button("Report or block") { Wisp.shared.reporting = report }.font(.fig(14.5, .semibold)).foregroundStyle(Color.soft).buttonStyle(.plain).frame(minHeight: 30).contentShape(.rect) }
            }
            .padding(EdgeInsets(top: 17, leading: 18, bottom: 16, trailing: 18))
            .background { Cloth() }
            .transition(.scale(scale: 0.95).combined(with: .opacity))
        }
        private func reply(_ yes: Bool) {
            busy = true
            Task {
                await Wisp.shared.attempt { try await answer(yes) }
                busy = false
            }
        }
    }
}

private struct NoServers: View {
    @State private var wisp = Wisp.shared
    var body: some View {
        if wisp.computers.isEmpty { friendly } else { theirs }
    }

    /// Without a computer it's about where you can play: the servers friends have on.
    private var friendly: some View {
        let hosting = wisp.hosted.sorted { ($0.server.players.int, $1.host) > ($1.server.players.int, $0.host) }
        return VStack(alignment: .leading, spacing: 0) {
            Top(title: "Wisp", lit: !hosting.isEmpty)
            VStack(alignment: .leading, spacing: 0) {
                if hosting.isEmpty {
                    let nobody = wisp.friends.friends.all.isEmpty
                    Empty(ghost: nobody ? "g-wave" : "g-sleep", title: nobody ? "Hi, \(wisp.accountName(wisp.account))" : "No friend's server is on", sub: nobody ? "Add a friend to chat with them and to join the servers they host." : "When a friend hosts one, you join it from here.")
                    if nobody { Button("Add a friend") { wisp.chatting = false; wisp.tab = .friends; wisp.adding = true }.buttonStyle(.shrine(.paper, wide: true)).padding(.top, 12) }
                } else {
                    Heading("Play now")
                    Frame { ForEach(hosting) { FriendServerRow(host: $0.host, server: $0.server) } }
                }
            }
            .padding(.horizontal, 18)
        }
    }

    private var theirs: some View {
        VStack(alignment: .leading, spacing: 0) {
            Top(title: "Wisp", lit: false)
            VStack(alignment: .leading, spacing: 0) {
                let here = wisp.computers.first { $0.reachable }
                Empty(ghost: "g-crate", title: here == nil ? ComputerWay.words(wisp.computers.first) : "No server yet", sub: here == nil ? "Turn it on and open Wisp, and your servers show here." : "Make one on \(here!.name) and play with friends.")
                if let here { Button("Make a server") { wisp.open(.newServer(here.id)) }.buttonStyle(.shrine(.paper, wide: true)).opens(.newServer(here.id)).padding(.top, 12) }
            }
            .padding(.horizontal, 18)
        }
    }
}

struct Servers: View {
    @State private var wisp = Wisp.shared
    @Bindable private var taste = Taste.shared
    var body: some View {
        let several = wisp.computers.count > 1
        let one = several ? wisp.computer(taste.place) : nil
        let shown = one.map { [$0] } ?? wisp.computers
        ScrollViewReader { reader in
            ScrollView {
                VStack(spacing: 0) {
                    Top(title: "Servers", lit: wisp.everyServer.contains { Doing($0.server).on }) {
                        if let first = shown.first(where: \.reachable) ?? wisp.computers.first(where: \.reachable) {
                            Button("New") {
                                wisp.open(.newServer(first.id))
                            }
                            .buttonStyle(.shrine(.wood, small: true))
                            .opens(.newServer(first.id))
                        }
                    }
                    .id("top")
                    if several { Places(place: Binding { one?.id ?? "" } set: { taste.place = $0 }) }
                    VStack(alignment: .leading, spacing: 0) {
                        ForEach(shown) { computer in
                            let servers = wisp.servers[computer.id] ?? []
                            VStack(alignment: .leading, spacing: 0) {
                                if several { ComputerHead(computer: computer, servers: servers) } else {
                                    Heading("Yours")
                                    if !computer.reachable { Small(ComputerWay.words(computer)).padding(.bottom, 10) }
                                }
                                if !servers.isEmpty {
                                    Frame { ForEach(servers, id: \.["id"]) { ServerRow(id: ServerID(computer: computer.id, id: $0.id.text), server: $0, says: false) } }
                                        .opacity(several && computer.way == "off" ? 0.7 : 1)
                                } else if computer.reachable, !several || one != nil {
                                    Empty(ghost: "g-crate", title: "No server here yet", sub: "Press New to make one.")
                                }
                            }
                            .transition(.opacity)
                        }
                        let helping = shown.flatMap { computer in (wisp.helping[computer.id] ?? []).map { (computer.id, $0) } }
                        if !helping.isEmpty {
                            Heading("You help run")
                            Frame {
                                ForEach(helping, id: \.1) { computer, server in
                                    Door(icon: "i-lantern", title: server.serverName.text, sub: "\(server.hostName.text)'s, \(wisp.hostOn(server) == false ? "who isn't on right now" : "you're \(server.role.text)")", route: .moderate(computer, server))
                                }
                            }
                        }
                        if !wisp.hosted.isEmpty, one == nil {
                            Heading("From friends")
                            Frame { ForEach(wisp.hosted) { FriendServerRow(host: $0.host, server: $0.server) } }
                        }
                        if wisp.computers.isEmpty {
                            Heading("Yours")
                            Empty(ghost: "g-crate", title: "Servers need a computer", sub: "Link one with Wisp on it, and you start and manage its servers from here.")
                            Button("Link a computer") { wisp.linking = true }.buttonStyle(.shrine(.wood, wide: true)).padding(.top, 12)
                        }
                    }
                    .padding(.horizontal, 18)
                }
                .padding(.bottom, 150)
            }
            .ignoresSafeArea(edges: .top)
            .ducksDock()
            .keepsName("Servers", after: 62)
            .onChange(of: wisp.toTop) { if wisp.tab == .servers { withAnimation { reader.scrollTo("top", anchor: .top) } } }
            .refreshable { await wisp.wake() }
        }
    }
}
