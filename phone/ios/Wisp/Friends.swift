import SwiftUI

/// Any conversation: with a friend, a group, or a server's chat.
struct Talk: Identifiable, Equatable {
    enum Kind { case friend, group, server }
    let id: String
    let kind: Kind
    let name: String
    var face: String?
    var sub: String
    var unread: Int
    var at: Date?
    var lit = false

    static func list(_ friends: JSON) -> [Talk] {
        let last = Dictionary(friends.conversations.all.map { ($0.conversation.text, $0) }, uniquingKeysWith: { $1 }), me = friends.code.text
        func words(_ message: JSON, _ who: String?) -> String {
            guard message.exists else { return "" }
            let mine = message.from.text == me || message.from.text == "me"
            if message.action.on { return "\(mine ? "You" : who ?? "Someone") \(message["text"].text)" }
            return (mine ? "You: " : who.map { "\($0): " } ?? "") + message["text"].text
        }
        var all = friends.serverChats.all.map { chat in
            let from = chat.last.from.text
            return Talk(id: chat.conversation.text, kind: .server, name: chat.name.text, sub: words(chat.last, from.hasPrefix("mc:") ? String(from.dropFirst(3)) : nil).nonEmpty ?? (chat.state.text == "running" ? "\(chat.players.all.count) playing" : "Asleep"), unread: chat.muted.on ? 0 : chat.unread.int, at: chat.last.at.date, lit: chat.state.text == "running")
        }
        if friends.party.exists {
            let party = friends.party, message = friends.partyChat.last, from = party.membersShown.all.first { $0.code == message.from }?.name.text
            all.append(Talk(id: "party:\(party.id.text)", kind: .group, name: party.name.some ?? "Your group", sub: words(message, from).nonEmpty ?? "\(party.members.all.count) people", unread: friends.partyChat.unread.int, at: message.at.date ?? party.created.date))
        }
        for friend in friends.friends.all {
            let id = "friend:\(friend.code.text)", chat = last[id]
            guard let message = chat?.last, message.exists else { continue }
            all.append(Talk(id: id, kind: .friend, name: friend.name.text, face: friend.profile.face.some, sub: words(message, nil), unread: friend.muted.on ? 0 : chat?.unread.int ?? 0, at: message.at.date, lit: friend.status.state.text != "offline"))
        }
        return all.sorted { ($0.at ?? .distantPast) > ($1.at ?? .distantPast) }
    }
}

private extension String { var nonEmpty: String? { isEmpty ? nil : self } }

struct TalkRow: View {
    let talk: Talk
    var body: some View {
        Button { Wisp.shared.open(.chat(talk.id)) } label: {
            Line(title: talk.name, sub: talk.sub) {
                switch talk.kind {
                case .server: Lantern(lit: talk.lit).frame(width: 44)
                case .group: Pic("g-pair").frame(width: 48)
                case .friend: Face(name: talk.name, face: talk.face)
                }
            } end: {
                VStack(alignment: .trailing, spacing: 4) {
                    Text(ago(talk.at)).font(.fig(13)).foregroundStyle(Color.soft)
                    Seal(count: talk.unread)
                }
            }
        }
        .buttonStyle(RowButton())
        .opens(.chat(talk.id))
    }
}

enum Presence {
    static func words(_ friend: JSON) -> String {
        if let note = friend.note.some { return note }
        switch friend.status.state.text {
        case "playing": return "Playing \(friend.status.world.some ?? friend.status.label.some ?? "Minecraft")"
        case "online": return ["away": "Away", "busy": "Busy"][friend.availability.text] ?? "On Wisp"
        default: return friend.lastSeen.date.map { "Last here \(agoSaid($0))" } ?? "Not here"
        }
    }
    static func rank(_ friend: JSON) -> Int { (friend.favorite.on ? 0 : 4) + (["playing": 0, "online": 1][friend.status.state.text] ?? 2) }
}

struct Friends: View {
    @State private var wisp = Wisp.shared
    @State private var adding = false
    @State private var naming = false
    @State private var group = ""

    var body: some View {
        let friends = wisp.friends, talks = Talk.list(friends)
        ScrollViewReader { reader in
            ScrollView {
                VStack(spacing: 0) {
                    Top(title: "Friends", lit: true) {
                        HStack(spacing: 8) {
                            if friends.enabled.on { Button("Add friend") { adding = true }.buttonStyle(.shrine(.wood, small: true)) }
                            WhoButton()
                        }
                    }
                    .id("top")
                    VStack(alignment: .leading, spacing: 0) {
                        if !friends.exists { Waiting() } else if !friends.enabled.on {
                            Empty(ghost: "g-pair", title: "Friends is off", sub: "Turn it on in Wisp on \(wisp.several ? wisp.computer(wisp.account.computer.text)?.name ?? "your computer" : "your computer"), under Friends. It shows here by itself.")
                        } else {
                            Waiters()
                            if !talks.isEmpty {
                                Heading("Chats")
                                Frame { ForEach(talks) { TalkRow(talk: $0) } }
                            }
                            Heading("People")
                            if friends.friends.all.isEmpty { Empty(ghost: "g-wave", title: "Nobody yet", sub: "Add a friend with their code or their Minecraft name.") } else {
                                Frame {
                                    ForEach(friends.friends.all.sorted { (Presence.rank($0), $0.name.text) < (Presence.rank($1), $1.name.text) }, id: \.["code"]) { friend in
                                        Button { wisp.open(.friend(friend.code.text)) } label: {
                                            Line(title: friend.name.text, sub: Presence.words(friend)) { Face(name: friend.name.text, face: friend.profile.face.some).opacity(friend.status.state.text == "offline" ? 0.6 : 1) } end: { Lantern(lit: friend.status.state.text != "offline", width: 16) }
                                        }
                                        .buttonStyle(RowButton())
                                        .opens(.friend(friend.code.text))
                                    }
                                }
                            }
                            if !friends.party.exists { Button("Start a group") { naming = true }.buttonStyle(.shrine(.wood, wide: true)).padding(.top, 18) }
                            if !friends.outgoing.all.isEmpty {
                                Heading("Waiting for an answer")
                                Frame { ForEach(friends.outgoing.all, id: \.["code"]) { one in Line(title: one.profile.name.some ?? "A player", sub: "Asked \(agoSaid(one.at.date))") { Face(name: one.profile.name.text, face: one.profile.face.some, size: 36) } end: { EmptyView() } } }
                            }
                        }
                    }
                    .padding(.horizontal, 18)
                }
                .padding(.bottom, 150)
            }
            .ignoresSafeArea(edges: .top)
            .ducksDock()
            .keepsName("Friends", after: 62)
            .onChange(of: wisp.toTop) { if wisp.tab == .friends { withAnimation { reader.scrollTo("top", anchor: .top) } } }
            .refreshable { wisp.readFriends() }
        }
        .clothSheet(isPresented: $adding) { AddFriend() }
        .clothSheet(isPresented: $naming) {
            SheetTitle(title: "Start a group", sub: "A chat for a few of you. Then ask friends in from their page.")
            Field(placeholder: "Name of the group", text: $group)
            Button("Start it") { naming = false; Task { await wisp.friend("create_party", ["name": .string(group)]) } }.buttonStyle(.shrine(.paper, wide: true)).disabled(group.isEmpty).padding(.top, 14)
        }
    }
}

extension Wisp {
    @discardableResult
    func friend(_ method: String, _ params: JSON, done: String? = nil) async -> Bool {
        await attempt {
            try await Engine.call("friend", ["method": .string(method), "params": params])
            self.readFriends()
            if let done { self.say(done) }
        }
    }
}

private struct AddFriend: View {
    @State private var wisp = Wisp.shared
    @State private var text = ""
    @State private var found: [JSON] = []
    @State private var looking = false
    @State private var asked: Set<String> = []
    var body: some View {
        SheetTitle(title: "Add a friend")
        if let code = wisp.friends.friendCode.some { Copy(label: "Your friend code", value: code).padding(.bottom, 8) }
        HStack(spacing: 8) {
            Field(placeholder: "Their code or Minecraft name", text: $text).textInputAutocapitalization(.never).autocorrectionDisabled().onSubmit(look)
            Button("Find", action: look).buttonStyle(.shrine(.paper, small: true)).disabled(text.isEmpty || looking)
        }
        if looking { Waiting() }
        ForEach(found, id: \.["key"]) { one in
            HStack {
                Line(title: one.name.some ?? one.minecraft.some ?? "A player", sub: one.friendCode.text) { Face(name: one.name.text, face: one.face.some) } end: { EmptyView() }
                let state = one.already.text, sent = asked.contains(one.key.text)
                Button(state == "friend" ? "Friends" : state == "me" ? "That's you" : sent || state == "asked" ? "Asked" : "Add") {
                    Task { if await wisp.friend("add_friend", ["code": one.friendCode.some == nil ? one.key : one.friendCode, "note": nil], done: "Asked") { asked.insert(one.key.text) } }
                }
                .buttonStyle(.shrine(.wood, small: true)).disabled(sent || ["friend", "me", "asked", "blocked"].contains(state))
            }
        }
    }

    private func look() {
        let said = text.trimmingCharacters(in: .whitespaces)
        guard !said.isEmpty else { return }
        looking = true
        found = []
        Task {
            // Codes have dashes or are long; names are at most 16 letters.
            let code = said.contains("-") || said.count > 16
            await wisp.attempt {
                let answer = try await Engine.call("friend", ["method": code ? "look_up_friend" : "find_friends_by_name", "params": code ? ["code": .string(said)] : ["name": .string(said)]])
                found = code ? [answer] : answer.all
                if found.isEmpty { wisp.say("Nobody by that name on Wisp. Ask for their friend code", bad: true) }
            }
            looking = false
        }
    }
}

struct FriendPage: View {
    let code: String
    @State private var wisp = Wisp.shared
    @State private var naming = false
    @State private var nickname = ""

    var body: some View {
        let friend = wisp.friends.friends.all.first { $0.code.text == code } ?? .null, party = wisp.friends.party
        Page(title: friend.name.text, sub: friend.nickname.some == nil ? nil : friend.profile.name.text) {
            HStack(spacing: 16) {
                Face(name: friend.name.text, face: friend.profile.face.some, size: 78)
                VStack(alignment: .leading, spacing: 6) {
                    Text(Presence.words(friend)).font(.fig(17)).foregroundStyle(Color.cream)
                    HStack(spacing: 7) { Lantern(lit: friend.status.state.text != "offline", width: 16); Text(friend.status.state.text == "offline" ? "Not here" : "Here now").font(.fig(14.5)).foregroundStyle(Color.soft) }
                }
            }
            .padding(.top, 14)
            Button("Message") { wisp.open(.chat("friend:\(code)")) }.buttonStyle(.shrine(.paper, wide: true)).opens(.chat("friend:\(code)")).padding(.top, 18)
            if !friend.hosting.all.isEmpty {
                Heading("Hosting")
                Frame { ForEach(friend.hosting.all, id: \.["id"]) { server in Line(title: server.name.text, sub: "\(server.players.int) of \(server.maxPlayers.int) playing. Join it from Wisp on your computer.") { Lantern(lit: server.online.on).padding(.horizontal, 3) } end: { EmptyView() } } }
            }
            // Another computer's servers are asked to by who you are there.
            let mine = wisp.everyServer.filter { wisp.computer($0.id.computer)?.reachable == true && (!wisp.several || $0.id.computer == wisp.account.computer.text) }
            Heading("Ask over")
            Frame {
                if party.exists, !party.members.texts.contains(code) { action("To \(party.name.some ?? "your group")", "i-friends") { await wisp.friend("invite_to_party", ["code": .string(code)], done: "Asked \(friend.name.text)") } }
                ForEach(mine, id: \.id) { one in action("To \(one.server.name.text)", "i-server") { await wisp.act(one.id, "invite_to_server", ["code": .string(code)], done: "Asked \(friend.name.text)") } }
                if mine.isEmpty, !party.exists { Line("Nothing to ask them to yet", sub: "Start a group or a server first.") }
            }
            Heading("Between you")
            Frame {
                Switch(title: "Favourite", sub: "Always at the top.", on: friend.favorite.on) { on in Task { await wisp.friend("set_friend_favorite", ["code": .string(code), "favorite": .flag(on)]) } }
                Switch(title: "Quiet", sub: "Messages come without a sign.", on: friend.muted.on) { on in Task { await wisp.friend("set_friend_muted", ["code": .string(code), "muted": .flag(on)]) } }
                Button { nickname = friend.nickname.text; naming = true } label: { Line("Nickname", sub: friend.nickname.some ?? "Only you see it") { Chevron() } }.buttonStyle(RowButton())
            }
            HStack(spacing: 10) {
                Button("Remove") { ask("Remove", "remove_friend", friend.name.text, "You won't see each other any more. You can add them again.") }.buttonStyle(.shrine(.danger, wide: true))
                Button("Block") { ask("Block", "block_friend", friend.name.text, "They can't ask or write to you again. Unblock them in Wisp on your computer.") }.buttonStyle(.shrine(.danger, wide: true))
            }
            .padding(.top, 26)
        }
        .clothSheet(isPresented: $naming) {
            SheetTitle(title: "Nickname")
            Field(placeholder: friend.profile.name.text, text: $nickname)
            Button("Save") { naming = false; Task { await wisp.friend("set_friend_nickname", ["code": .string(code), "nickname": nickname.isEmpty ? .null : .string(nickname)]) } }.buttonStyle(.shrine(.paper, wide: true)).padding(.top, 14)
        }
    }

    private func action(_ title: String, _ icon: String, _ work: @escaping () async -> Bool) -> some View {
        Button { Task { _ = await work() } } label: { Line(title: title) { Pic(icon).frame(width: 32, height: 32) } end: { Text("Ask").font(.fig(15, .bold)).foregroundStyle(Color.amber) } }.buttonStyle(RowButton())
    }

    private func ask(_ word: String, _ method: String, _ name: String, _ text: String) {
        wisp.question = Question(title: "\(word) \(name)?", text: text, yes: word, no: "Keep them") {
            Task { if await wisp.friend(method, ["code": .string(code)]) { wisp.back() } }
        }
    }
}

// MARK: Chat

/// The shrine's top, a rope of lanterns that show who's on, paper for what you say.
struct Chat: View {
    let conversation: String
    @State private var wisp = Wisp.shared
    @State private var messages: [JSON]?
    @State private var text = ""
    @State private var replying: JSON?
    @State private var about: Named?
    @Environment(\.calm) private var calm

    private struct Person: Identifiable, Equatable {
        let id: String
        let name: String
        var face: String?
        let on: Bool
    }

    private var server: JSON { wisp.friends.serverChats.all.first { $0.conversation.text == conversation } ?? .null }
    private var friend: JSON { wisp.friends.friends.all.first { "friend:\($0.code.text)" == conversation } ?? .null }
    private var isServer: Bool { conversation.hasPrefix("server:") }
    private var isGroup: Bool { conversation.hasPrefix("party:") }
    private var title: String { isServer ? server.name.text : isGroup ? wisp.friends.party.name.some ?? "Your group" : friend.name.text }

    private var people: [Person] {
        if isServer { return server.players.texts.map { Person(id: $0, name: $0.hasPrefix(".") ? String($0.dropFirst()) : $0, on: true) } }
        if isGroup { return wisp.friends.party.membersShown.all.filter { !$0.me.on }.map { Person(id: $0.code.text, name: $0.name.text, face: $0.face.some, on: $0.status.state.text != "offline") } }
        return []
    }

    private var here: String {
        if isServer { return server.state.text == "running" ? (people.isEmpty ? "Nobody in the game" : "\(people.count) in the game right now") : "The server is asleep" }
        if isGroup { return "\(people.count + 1) people" }
        return Presence.words(friend)
    }

    var body: some View {
        let list = messages ?? []
        ScrollView {
            LazyVStack(spacing: 3) {
                ForEach(Array(list.enumerated()), id: \.element.id) { at, message in
                    let before = at > 0 ? list[at - 1] : .null
                    if newDay(before, message) { note(message.at.date.map { Calendar.current.isDateInToday($0) ? "Today" : $0.formatted(.dateTime.weekday(.wide).day().month()) } ?? "") }
                    bubble(message, before)
                }
                if let writing { typing(writing) }
            }
            .padding(.horizontal, 16)
            .padding(.top, people.isEmpty ? 66 : 118)
            .padding(.bottom, 34)
            .animation(calm ? nil : .spring(duration: 0.42, bounce: 0.3), value: list.count)
        }
        .defaultScrollAnchor(.bottom)
        .defaultScrollAnchor(.bottom, for: .sizeChanges)
        .scrollDismissesKeyboard(.interactively)
        .overlay {
            if messages?.isEmpty == true { VStack { Pic("g-map").frame(width: 120); Text("Say something first").font(.fig(16)).foregroundStyle(Color.soft) } } else if messages == nil { Waiting() }
        }
        .overlay(alignment: .top) { header }
        .safeAreaInset(edge: .bottom, spacing: 0) { write }
        .task(id: wisp.said[conversation, default: 0]) { await read() }
        .onAppear { Task { try? await Engine.call("looking", ["conversation": .string(conversation)]) } }
        .onDisappear {
            Task { try? await Engine.call("looking", ["conversation": nil]) }
            wisp.readFriends()
        }
        .onChange(of: text) { if !text.isEmpty { Task { try? await Engine.call("typing", ["conversation": .string(conversation)]) } } }
        .clothSheet(item: $about) { one in who(one.name) }
    }

    private var writing: String? {
        guard let known = wisp.typing[conversation], known.until > .now else { return nil }
        return known.name
    }

    // MARK: The top

    private var header: some View {
        ZStack(alignment: .top) {
            Scene(lit: !isServer || server.state.text == "running", up: 88, zoom: 1.2)
                .overlay { LinearGradient(colors: [.ink.opacity(0.35), .ink.opacity(0.62)], startPoint: .top, endPoint: .bottom) }
                .background(Color.ink)
                .mask { LinearGradient(stops: [.init(color: .black, location: 0.68), .init(color: .clear, location: 1)], startPoint: .top, endPoint: .bottom) }
                .frame(height: people.isEmpty ? 146 : 214)
                .ignoresSafeArea(edges: .top)
                .allowsHitTesting(false)
            VStack(spacing: 3) {
                HStack(spacing: 8) {
                    BackButton()
                    VStack(spacing: 0) {
                        Text(title).font(.pix(21, relativeTo: .title3)).foregroundStyle(Color.cream).lineLimit(1)
                        Text(here).font(.fig(13.5)).foregroundStyle(Color(red: 0.86, green: 0.775, blue: 0.65)).lineLimit(1)
                    }
                    .frame(maxWidth: .infinity)
                    Menu { menu } label: { Pic("i-more").frame(width: 20).frame(width: 44, height: 44).background(Color.ink.opacity(0.6), in: .circle) }.accessibilityLabel("More")
                }
                .padding(.horizontal, 10)
                if !people.isEmpty {
                    ZStack(alignment: .top) {
                        Rope()
                        ScrollView(.horizontal) {
                            HStack(alignment: .top, spacing: 0) {
                                ForEach(Array(people.enumerated()), id: \.element.id) { at, person in
                                    Hanging(name: person.name, lit: person.on, delay: 0.16 + Double(at) * 0.07) { about = Named(name: person.id) }
                                }
                            }
                            .frame(minWidth: UIScreen.main.bounds.width)
                        }
                        .scrollIndicators(.hidden)
                        .padding(.top, 2)
                    }
                    .frame(height: 74)
                }
            }
        }
    }

    @ViewBuilder private var menu: some View {
        if isServer {
            let muted = server.muted.on
            Button(muted ? "Show signs again" : "Quiet", systemImage: muted ? "bell" : "bell.slash") { through("set_server_chat_muted", ["conversation": .string(conversation), "muted": .flag(!muted)]) }
            if let id = server.serverId.some, server.kind.text == "own" {
                Button(server.shared.on ? "Only people in the game see it" : "Friends on Wisp see it too", systemImage: "person.2") { through("set_server_chat_shared", ["serverId": .string(id), "shared": .flag(!server.shared.on)]) }
                if let one = wisp.everyServer.first(where: { $0.id.id == id }) { Button("Open the server", systemImage: "server.rack") { wisp.open(.server(one.id)) } }
            }
        } else if isGroup {
            Button("Leave the group", systemImage: "rectangle.portrait.and.arrow.right", role: .destructive) {
                wisp.question = Question(title: "Leave \(title)?", text: "Someone has to ask you in again.", yes: "Leave", no: "Stay") { Task { if await wisp.friend("leave_party", [:]) { wisp.back() } } }
            }
        } else {
            Button("About \(title)", systemImage: "person") { wisp.open(.friend(friend.code.text)) }
        }
    }

    private func through(_ method: String, _ params: JSON) { Task { await wisp.friend(method, params) } }

    // MARK: What was said

    private func mine(_ message: JSON) -> Bool { message.from.text == wisp.friends.code.text || message.from.text == "me" }
    private func newDay(_ before: JSON, _ message: JSON) -> Bool {
        guard let now = message.at.date else { return false }
        return before.at.date.map { !Calendar.current.isDate($0, inSameDayAs: now) } ?? true
    }

    private func name(_ from: String) -> (name: String, face: String?, game: Bool) {
        if from.hasPrefix("mc:") { let name = String(from.dropFirst(3)); return (name.hasPrefix(".") ? String(name.dropFirst()) : name, nil, true) }
        if let member = wisp.friends.party.membersShown.all.first(where: { $0.code.text == from }) { return (member.name.text, member.face.some, false) }
        if let known = wisp.friends.friends.all.first(where: { $0.code.text == from }) { return (known.name.text, known.profile.face.some, false) }
        return ("Someone", nil, false)
    }

    private func note(_ text: String) -> some View { Text(text).font(.fig(13.5)).foregroundStyle(Color.soft).padding(.top, 14).padding(.bottom, 2) }

    @ViewBuilder private func bubble(_ message: JSON, _ before: JSON) -> some View {
        let who = name(message.from.text), again = before.from == message.from && !newDay(before, message) && (message.at.double - before.at.double) < 300_000
        let kind = message.kind["type"].text
        if kind == "notice" { note(message["text"].text) } else if kind == "server-invite" || kind == "party-invite" {
            note("\(mine(message) ? "You asked them" : "\(who.name) asked you") to \(kind == "server-invite" ? message.kind.server.name.text : message.kind.partyName.some ?? "a group")")
            // Answered right here while it still stands.
            if kind == "party-invite", !mine(message), wisp.friends.invites.all.contains(where: { $0.party.id == message.kind.partyId }) {
                HStack(spacing: 10) {
                    Button("Join") { Task { if await wisp.friend("join_party", ["partyId": message.kind.partyId], done: "You're in \(message.kind.partyName.some ?? "the group")") { wisp.readFriends() } } }.buttonStyle(.shrine(.paper, small: true))
                    Button("Not now") { Task { if await wisp.friend("decline_party", ["partyId": message.kind.partyId]) { wisp.readFriends() } } }.buttonStyle(.shrine(.wood, small: true))
                }
                .padding(.top, 4).padding(.bottom, 8)
            }
        } else if message.action.on { note("\(mine(message) ? "You" : who.name) \(message["text"].text)") } else if mine(message) {
            VStack(alignment: .trailing, spacing: 2) {
                quote(message)
                Text(message["text"].text).font(.fig(16, .medium)).foregroundStyle(Color.paperInk).padding(.horizontal, 17).padding(.vertical, 10).background { Parchment(edge: 9) }
                    .contentShape(.contextMenuPreview, .rect(cornerRadius: 6)).contextMenu { choices(message) }
                let failed = message.delivery.text == "failed" || message.problem.some != nil
                if failed || message.delivery.text == "sending" { Text(failed ? message.problem.some ?? "Didn't go. Hold it to try again" : "Sending").font(.fig(12.5)).foregroundStyle(failed ? Color.emberSoft : .soft) }
            }
            .frame(maxWidth: .infinity, alignment: .trailing)
            .padding(.leading, 56).padding(.top, again ? 0 : 8)
            .transition(.asymmetric(insertion: .offset(y: 26).combined(with: .scale(scale: 0.9, anchor: .bottomTrailing)).combined(with: .opacity), removal: .opacity))
        } else {
            HStack(alignment: .bottom, spacing: 9) {
                Face(name: who.name, face: who.face, size: 36)
                VStack(alignment: .leading, spacing: 3) {
                    if !again, isServer || isGroup {
                        HStack(spacing: 5) {
                            Text(who.name)
                            if who.game { Pic("i-globe").frame(width: 15); Text("in the game") }
                        }
                        .font(.fig(13)).foregroundStyle(Color.soft)
                    }
                    quote(message)
                    Text(message["text"].text).font(.fig(16)).foregroundStyle(Color.cream).padding(.horizontal, 15).padding(.vertical, 9).background { Slice(name: "slot", cut: CGSize(width: 12, height: 12), edge: 8) }
                        .contentShape(.contextMenuPreview, .rect(cornerRadius: 6)).contextMenu { choices(message) }
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.trailing, 46).padding(.top, again ? 0 : 10)
            .transition(.offset(y: 18).combined(with: .opacity))
        }
    }

    @ViewBuilder private func quote(_ message: JSON) -> some View {
        if let to = message.replyTo.some, let said = messages?.first(where: { $0.id.text == to }) {
            Text("\(mine(said) ? "You" : name(said.from.text).name): \(said["text"].text)").font(.fig(13)).foregroundStyle(Color.soft).lineLimit(1).padding(.leading, 8).overlay(alignment: .leading) { Rectangle().fill(Color.ember).frame(width: 2) }
        }
    }

    @ViewBuilder private func choices(_ message: JSON) -> some View {
        if message.delivery.text == "failed" || message.problem.some != nil {
            Button("Try again", systemImage: "arrow.clockwise") { Task { if await wisp.friend("retry_chat", ["conversation": .string(conversation), "id": message.id]) { await read() } } }
        }
        if !isServer { Button("Reply", systemImage: "arrowshape.turn.up.left") { replying = message } }
        Button("Copy", systemImage: "doc.on.doc") { UIPasteboard.general.string = message["text"].text }
        Button("Delete for you", systemImage: "trash", role: .destructive) { Task { if await wisp.friend("delete_chat_message", ["conversation": .string(conversation), "id": message.id]) { messages?.removeAll { $0.id == message.id } } } }
    }

    private func typing(_ name: String) -> some View {
        HStack(alignment: .bottom, spacing: 9) {
            Face(name: name, face: friend.profile.face.some, size: 36)
            Dots().padding(.horizontal, 15).padding(.vertical, 9).background { Slice(name: "slot", cut: CGSize(width: 12, height: 12), edge: 8) }
        }
        .frame(maxWidth: .infinity, alignment: .leading).padding(.top, 10)
        .task(id: wisp.typing[conversation]?.until) { try? await Task.sleep(for: .seconds(5)); if !Task.isCancelled { wisp.typing[conversation] = nil } }
        .accessibilityLabel("\(name) is writing")
    }

    // MARK: Writing

    private var write: some View {
        let can = !isServer || server.canSend.on
        return VStack(alignment: .leading, spacing: 6) {
            if let replying {
                HStack {
                    Text("Replying to \(mine(replying) ? "yourself" : name(replying.from.text).name): \(replying["text"].text)").font(.fig(13.5)).foregroundStyle(Color.soft).lineLimit(1)
                    Spacer()
                    Button { self.replying = nil } label: { Pic("i-close").frame(width: 14).frame(width: 32, height: 28) }.accessibilityLabel("Don't reply")
                }
            }
            if can {
                WriteBar(placeholder: isServer ? "Message everyone on it" : "Message", text: $text, multiline: !isServer, send: say)
                    .background(alignment: .topTrailing) {
                        // The ghost looks over the edge, and ducks while you write.
                        Pic("g-map").frame(width: 62).offset(y: text.isEmpty ? 0 : 26).frame(width: 62, height: 45, alignment: .top).clipped().offset(x: -60, y: -42)
                            .animation(calm ? nil : .spring(duration: 0.45, bounce: 0.2), value: text.isEmpty)
                    }
            } else { Text(server.why.some ?? "You can read here, but not write.").font(.fig(14.5)).foregroundStyle(Color.soft).frame(maxWidth: .infinity).padding(.vertical, 12) }
        }
        .padding(.horizontal, 12).padding(.top, 6).padding(.bottom, 8)
        .background { LinearGradient(stops: [.init(color: .ink.opacity(0), location: 0), .init(color: .ink, location: 0.4)], startPoint: .top, endPoint: .bottom).ignoresSafeArea() }
    }

    private func say() {
        let said = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !said.isEmpty else { return }
        text = ""
        Feel.play(.send)
        let to = replying?.id.text
        replying = nil
        Task {
            if await !wisp.attempt({ messages = try await Engine.call("say", ["conversation": .string(conversation), "text": .string(said), "replyTo": JSON(to)]).all }) { text = said }
        }
    }

    private func read() async {
        do {
            let was = messages?.last?.id.text, now = try await Engine.call("chat", ["conversation": .string(conversation)]).all
            if messages != nil, let last = now.last, last.id.text != was, !mine(last) { Feel.play(.chime, volume: 0.7) }
            messages = now
        } catch {
            if messages == nil { messages = [] }
            wisp.say(error.localizedDescription, bad: true)
        }
    }

    @ViewBuilder private func who(_ key: String) -> some View {
        if isServer, let id = server.serverId.some, let one = wisp.everyServer.first(where: { $0.id.id == id }) { PlayerSheet(id: one.id, name: key) } else {
            let person = people.first { $0.id == key }
            HStack(spacing: 14) { Face(name: person?.name ?? key, face: person?.face, size: 58); Text(person?.name ?? key).font(.pix(25, relativeTo: .title2)) }.padding(.bottom, 10)
            if wisp.friends.friends.all.contains(where: { $0.code.text == key }) { Button("Open their page") { about = nil; wisp.open(.friend(key)) }.buttonStyle(.shrine(.paper, wide: true)) } else { Small(isServer ? "In the game right now." : "In this group.") }
        }
    }
}

private struct Rope: View {
    var body: some View {
        Image(uiImage: Art.image("rope", scale: 1.5)).resizable(resizingMode: .tile).frame(height: 8.6).accessibilityHidden(true)
    }
}

/// Someone's lantern on the rope. It swings when it's touched.
private struct Hanging: View {
    let name: String
    let lit: Bool
    let delay: Double
    let press: () -> Void
    @State private var swings = 0
    @Environment(\.calm) private var calm
    var body: some View {
        Button { swings += 1; press() } label: {
            VStack(spacing: 1) {
                Lantern(lit: lit, width: 31).background { if lit { RadialGradient(colors: [.amber.opacity(0.32), .clear], center: .center, startRadius: 2, endRadius: 44).frame(width: 90, height: 90) } }
                Text(name).font(.fig(12.5, .medium)).foregroundStyle(lit ? Color.cream : .soft).lineLimit(1).shadow(color: .black, radius: 3, y: 1)
            }
            .frame(width: 66)
            .keyframeAnimator(initialValue: 0.0, trigger: swings) { $0.rotationEffect(.degrees($1), anchor: .top) } keyframes: { _ in
                CubicKeyframe(9, duration: 0.22); CubicKeyframe(-6, duration: 0.34); CubicKeyframe(3.5, duration: 0.33); CubicKeyframe(-1.5, duration: 0.3); CubicKeyframe(0, duration: 0.3)
            }
        }
        .buttonStyle(IconButton())
        .frame(maxWidth: .infinity)
        .task { guard !calm else { return }; try? await Task.sleep(for: .seconds(delay)); swings += 1 }
        .accessibilityLabel("\(name), \(lit ? "here" : "not here")")
    }
}

private struct Dots: View {
    @State private var at = 0
    var body: some View {
        HStack(spacing: 4) { ForEach(0..<3, id: \.self) { Rectangle().fill(Color.soft).frame(width: 6, height: 6).offset(y: at == $0 ? -5 : 0) } }
            .frame(height: 22)
            .task { while !Task.isCancelled { try? await Task.sleep(for: .seconds(0.22)); at = (at + 1) % 4 } }
    }
}

// MARK: You

struct You: View {
    @State private var wisp = Wisp.shared

    var body: some View {
        let friends = wisp.friends
        ScrollViewReader { reader in
            ScrollView {
                VStack(spacing: 0) {
                    Top(title: "You", lit: wisp.computers.contains(where: \.reachable)) { Gear() }.id("top")
                    VStack(alignment: .leading, spacing: 0) {
                        if friends.enabled.on {
                            HStack(spacing: 16) {
                                Face(name: friends.profile.name.text, face: friends.profile.face.some, size: 66)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(friends.profile.name.text).font(.pix(24, relativeTo: .title2)).foregroundStyle(Color.cream)
                                    if wisp.several, let on = wisp.computer(wisp.account.computer.text) { Text("On \(on.name)").font(.fig(14.5)).foregroundStyle(Color.soft) }
                                }
                                .frame(maxWidth: .infinity, alignment: .leading)
                                if wisp.several {
                                    Button("Switch") { wisp.choosing = true }.buttonStyle(.shrine(.wood, small: true))
                                        .overlay(alignment: .topTrailing) { Seal(count: wisp.elsewhere).offset(x: 6, y: -8) }
                                }
                            }
                            .padding(.top, 10)
                            Heading("How friends see you")
                            Frame {
                                Pick(title: "You're", options: [("online", "Here"), ("away", "Away"), ("busy", "Busy"), ("invisible", "Hidden")], now: friends.availability.text) { new in Task { await wisp.friend("set_availability", ["availability": .string(new)]) } }
                                Fill(title: "A line about you", now: friends.statusText.text) { new in Task { await wisp.friend("set_status_text", ["text": new.isEmpty ? .null : .string(new)]) } }
                                if let code = friends.friendCode.some { Copy(label: "Your friend code", value: code) }
                            }
                        }
                        Heading("Your computers")
                        Frame {
                            ForEach(wisp.computers) { computer in
                                Menu {
                                    Button("Unlink \(computer.name)", role: .destructive) {
                                        wisp.question = Question(title: "Unlink \(computer.name)?", text: "This iPhone can't control it any more\(wisp.several ? ", and who you are there leaves it, friends and chats too. They stay on the computer." : ".") Link it again with a new code.", yes: "Unlink it", no: "Keep it") { Task { await wisp.attempt { wisp.take(computers: try await Engine.call("unlink", ["id": .string(computer.id)])) } } }
                                    }
                                } label: {
                                    Line(title: computer.name, sub: way(computer)) { Pic("i-server").frame(width: 38) } end: { Lantern(lit: computer.reachable, width: 18) }
                                }
                                .buttonStyle(RowButton())
                            }
                            Button { wisp.linking = true } label: { Line(title: "Link another computer") { Pic("i-plus").frame(width: 28).padding(.horizontal, 5) } end: { Chevron() } }.buttonStyle(RowButton())
                        }
                        Small("Your computer has to be on, with Wisp open, for its servers. Friends and groups work without it.")
                    }
                    .padding(.horizontal, 18)
                }
                .padding(.bottom, 150)
            }
            .ignoresSafeArea(edges: .top)
            .ducksDock()
            .keepsName("You", after: 62)
            .onChange(of: wisp.toTop) { if wisp.tab == .you { withAnimation { reader.scrollTo("top", anchor: .top) } } }
        }
    }

    private func way(_ computer: Computer) -> String {
        ["direct": "Linked straight to this iPhone", "relayed": "On, reached the long way: a little slower", "looking": "Looking for it"][computer.way] ?? "Off, or Wisp is closed there"
    }
}
