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
    /// Who's in a group, without you.
    var members: [Member] = []
    /// A group's own picture, by name.
    var picture: String?
    /// How a server is, over what was said last.
    var state: String?

    struct Member: Equatable { let name: String; var face: String? }

    static func list(_ friends: JSON) -> [Talk] {
        let last = Dictionary(friends.conversations.all.map { ($0.conversation.text, $0) }, uniquingKeysWith: { $1 }), me = friends.code.text
        func words(_ message: JSON, _ who: String?) -> String {
            guard message.exists else { return "" }
            if message.kind["type"].text == "notice" { return message["text"].text }
            let mine = message.from.text == me || message.from.text == "me"
            if message.action.on { return "\(mine ? "You" : who ?? "Someone") \(message["text"].text)" }
            return (mine ? "You: " : who.map { "\($0): " } ?? "") + message["text"].text
        }
        var all = friends.serverChats.all.map { chat in
            let from = chat.last.from.text
            let on = chat.state.text == "running", inside = max(chat.players.all.count, chat.online.int), state = !on ? "Asleep" : inside == 0 ? "Nobody in the game" : "\(inside) in the game"
            return Talk(id: chat.conversation.text, kind: .server, name: chat.name.text, sub: words(chat.last, from.hasPrefix("mc:") ? String(from.dropFirst(from.hasPrefix("mc:.") ? 4 : 3)) : nil), unread: chat.muted.on ? 0 : chat.unread.int, at: chat.last.at.date, lit: on, state: state)
        }
        for group in friends.groupsIn {
            let message = group.chat.last, from = message.kind["type"].text == "notice" ? nil : group.membersShown.all.first { $0.code == message.from }?.name.text
            all.append(Talk(id: "party:\(group.id.text)", kind: .group, name: group.name.some ?? "Your group", sub: words(message, from).nonEmpty ?? (group.members.all.count == 1 ? "Just you so far" : "\(group.members.all.count) people"), unread: group.chat.unread.int, at: message.at.date ?? group.created.date, members: Member.others(in: group), picture: group.picture.some))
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
            Line(title: talk.name, sub: [talk.state, talk.sub.nonEmpty].compactMap(\.self).joined(separator: "\n")) {
                switch talk.kind {
                case .server: Lantern(lit: talk.lit).frame(width: 44)
                case .group: GroupFace(picture: talk.picture, members: talk.members)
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

/// The faces of a few people, close together: that's a group.
struct Faces: View {
    let members: [Talk.Member]
    var body: some View {
        if members.isEmpty { Pic("g-pair").frame(width: 48) } else {
            let few = Array(members.prefix(3)), size: CGFloat = few.count == 1 ? 38 : 27
            let spots: [CGSize] = few.count == 1 ? [.zero] : few.count == 2 ? [.init(width: -9, height: -7), .init(width: 9, height: 7)] : [.init(width: 0, height: -10), .init(width: -11, height: 9), .init(width: 11, height: 9)]
            ZStack { ForEach(few.indices, id: \.self) { Face(name: few[$0].name, face: few[$0].face, size: size).offset(spots[$0]) } }.frame(width: 44, height: 48)
        }
    }
}

enum Presence {
    static func words(_ friend: JSON) -> String {
        if let note = friend.note.some { return note }
        if friend.status.state.text != "playing", let server = friend.hosting.all.first { return "Hosting \(server.name.text)\(server.players.int > 0 ? ", \(server.players.int) playing" : "")" }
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
    @State private var naming = false
    @State private var writing = false
    @Environment(\.calm) private var calm

    var body: some View {
        let friends = wisp.friends
        ScrollViewReader { reader in
            ScrollView {
                VStack(spacing: 0) {
                    Top(title: "Friends", lit: true) {
                        HStack(spacing: 8) {
                            if friends.enabled.on {
                                if !wisp.chatting { Button("Add friend") { wisp.adding = true }.buttonStyle(.shrine(.wood, small: true)) }
                            }
                            WhoButton()
                        }
                    }
                    .id("top")
                    VStack(alignment: .leading, spacing: 0) {
                        if !friends.exists { Waiting() } else if !friends.enabled.on {
                            Empty(ghost: "g-pair", title: "Friends is off", sub: "Turn it on in Wisp on \(wisp.several ? wisp.computer(wisp.account.computer.text)?.name ?? "your computer" : "your computer"), under Friends. It shows here by itself.")
                        } else {
                            Sides()
                            ZStack(alignment: .top) {
                                if wisp.chatting {
                                    Chats(talks: Talk.list(friends), write: { writing = true }, start: { naming = true }).transition(side(.trailing))
                                } else {
                                    People(add: { wisp.adding = true }).transition(side(.leading))
                                }
                            }
                        }
                    }
                    .padding(.horizontal, 18)
                }
                .padding(.bottom, 150)
            }
            .ignoresSafeArea(edges: .top)
            .ducksDock()
            .keepsName(wisp.chatting ? "Chats" : "Friends", after: 62)
            .onChange(of: wisp.toTop) { if wisp.tab == .friends { withAnimation { reader.scrollTo("top", anchor: .top) } } }
            .onChange(of: wisp.chatting) { reader.scrollTo("top", anchor: .top) }
            .refreshable { wisp.readFriends() }
        }
        .clothSheet(isPresented: $wisp.adding) { AddFriend() }
        .clothSheet(isPresented: $writing) { WriteTo() }
        .clothSheet(isPresented: $naming) { GroupSheet() }
    }

    private func side(_ edge: HorizontalEdge) -> AnyTransition { calm ? .opacity : .offset(x: edge == .leading ? -40 : 40).combined(with: .opacity) }
}

/// The page's two sides: who your friends are, and what's being said.
private struct Sides: View {
    @State private var wisp = Wisp.shared
    var body: some View {
        HStack(spacing: 8) {
            plate("Friends", chats: false, count: wisp.waiting)
            plate("Chats", chats: true, count: wisp.unreadChats)
        }
        .padding(.top, 14)
    }

    private func plate(_ name: String, chats: Bool, count: Int) -> some View {
        let on = wisp.chatting == chats
        return Button(name) {
            Feel.play(.tick)
            withAnimation(.spring(duration: 0.36, bounce: 0.16)) { wisp.chatting = chats }
        }
        .buttonStyle(.shrine(on ? .paper : .wood, small: true, wide: true))
        // What's on this side is on screen already.
        .overlay(alignment: .topTrailing) { Seal(count: on ? 0 : count).offset(x: 3, y: -8) }
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

// MARK: Friends, by what they're doing

private struct People: View {
    let add: () -> Void
    @State private var wisp = Wisp.shared
    @State private var everyone = false

    var body: some View {
        let friends = wisp.friends, all = friends.friends.all.sorted { (Presence.rank($0), $0.name.text.lowercased()) < (Presence.rank($1), $1.name.text.lowercased()) }
        let dear = all.filter(\.favorite.on), rest = all.filter { !$0.favorite.on }
        // Who was here last comes first.
        let away = rest.filter { $0.status.state.text != "playing" && $0.status.state.text != "online" }.sorted { $0.lastSeen.int > $1.lastSeen.int }
        VStack(alignment: .leading, spacing: 0) {
            Waiters()
            if all.isEmpty {
                Empty(ghost: "g-wave", title: "Nobody yet", sub: "Add a friend with their code, their Minecraft name or their gamertag.")
                Button("Add a friend", action: add).buttonStyle(.shrine(.paper, wide: true)).padding(.top, 12)
            }
            section("Favourites", dear)
            section("Playing", rest.filter { $0.status.state.text == "playing" })
            section("On Wisp", rest.filter { $0.status.state.text == "online" })
            if !away.isEmpty {
                Heading("Not here")
                Frame {
                    ForEach(everyone || away.count <= 8 ? away : Array(away.prefix(6)), id: \.["code"]) { FriendRow(friend: $0) }
                    if !everyone, away.count > 8 { More(count: away.count) { everyone = true } }
                }
            }
            if !friends.outgoing.all.isEmpty {
                Heading("Waiting for an answer")
                Frame { ForEach(friends.outgoing.all, id: \.["code"]) { one in Line(title: one.profile.name.some ?? "A player", sub: "Asked \(agoSaid(one.at.date))") { Face(name: one.profile.name.text, face: one.profile.face.some, size: 36) } end: { EmptyView() } } }
            }
        }
        .animation(.spring(duration: 0.4), value: all.map { "\($0.code.text)\($0.status.state.text)\($0.favorite.on)" })
    }

    @ViewBuilder private func section(_ name: String, _ who: [JSON]) -> some View {
        if !who.isEmpty {
            Heading(name)
            Frame { ForEach(who, id: \.["code"]) { FriendRow(friend: $0) } }
        }
    }
}

/// A friend: the row is them, the plate at its end goes straight to your chat.
private struct FriendRow: View {
    let friend: JSON
    var body: some View {
        let code = friend.code.text, off = friend.status.state.text == "offline", unread = friend.muted.on ? 0 : friend.unread.int
        HStack(spacing: 8) {
            Button { Wisp.shared.open(.friend(code)) } label: {
                Line(title: friend.name.text, sub: Presence.words(friend)) {
                    Face(name: friend.name.text, face: friend.profile.face.some).opacity(off ? 0.55 : 1)
                } end: { EmptyView() }
            }
            .buttonStyle(RowButton())
            .opens(.friend(code))
            Button("Chat") { Wisp.shared.open(.chat("friend:\(code)")) }
                .buttonStyle(.shrine(unread > 0 ? .paper : .wood, small: true))
                .overlay(alignment: .topTrailing) { Seal(count: unread).offset(x: 7, y: -8) }
                .accessibilityLabel("Chat with \(friend.name.text)")
        }
    }
}

private struct More: View {
    let count: Int
    let open: () -> Void
    var body: some View {
        Button { Feel.play(.tap); withAnimation(.spring(duration: 0.4)) { open() } } label: { Text("Show all \(count)").font(.fig(15.5, .bold)).foregroundStyle(Color.amber).frame(maxWidth: .infinity, minHeight: 50) }.buttonStyle(RowButton())
    }
}

// MARK: Chats, by who reads them

private struct Chats: View {
    let talks: [Talk]
    let write: () -> Void
    let start: () -> Void
    @State private var all = false

    var body: some View {
        let friends = talks.filter { $0.kind == .friend }, groups = talks.filter { $0.kind == .group }, servers = talks.filter { $0.kind == .server }
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Button("Write to a friend", action: write).buttonStyle(.shrine(.wood, small: true, wide: true))
                Button(action: start) { HStack(spacing: 7) { Pic("i-plus").frame(width: 15); Text("New group") } }.buttonStyle(.shrine(.wood, small: true, wide: true))
            }
            .padding(.top, 20)
            Head("With friends", friends)
            if friends.isEmpty {
                Frame { Button(action: write) { Line(title: "Write to someone", sub: "Only the two of you read it") { Pic("g-wave").frame(width: 48) } end: { Chevron() } }.buttonStyle(RowButton()) }
            } else {
                Frame {
                    ForEach(all || friends.count <= 6 ? friends : Array(friends.prefix(5))) { TalkRow(talk: $0) }
                    if !all, friends.count > 6 { More(count: friends.count) { all = true } }
                }
            }
            Head("Groups", groups)
            Frame {
                ForEach(groups) { TalkRow(talk: $0) }
                if groups.isEmpty {
                    Button(action: start) { Line(title: "Make a group", sub: "One chat for a few friends") { Pic("g-pair").frame(width: 48) } end: { Chevron() } }.buttonStyle(RowButton())
                }
            }
            if !servers.isEmpty {
                Head("Server chats", servers)
                Frame { ForEach(servers) { TalkRow(talk: $0) } }
                Small("Everyone on the server reads these, in the game too.")
            }
        }
    }

    /// A heading that says how much is new under it.
    private func Head(_ text: String, _ talks: [Talk]) -> some View {
        HStack(spacing: 9) {
            Heading(text).fixedSize()
            Seal(count: talks.reduce(0) { $0 + $1.unread }).padding(.top, 17)
            Spacer()
        }
    }
}

/// Picking who to write to.
private struct WriteTo: View {
    @State private var wisp = Wisp.shared
    @State private var name = ""
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        let all = wisp.friends.friends.all.sorted { (Presence.rank($0), $0.name.text.lowercased()) < (Presence.rank($1), $1.name.text.lowercased()) }
        let found = name.isEmpty ? all : all.filter { $0.name.text.localizedCaseInsensitiveContains(name) || $0.profile.name.text.localizedCaseInsensitiveContains(name) }
        SheetTitle(title: "Write to")
        if all.isEmpty { Empty(ghost: "g-wave", title: "Nobody yet", sub: "Add a friend first, on the Friends side.") }
        if all.count > 8 { Field(placeholder: "Find a friend", text: $name).autocorrectionDisabled().padding(.bottom, 10) }
        if !found.isEmpty {
            Frame {
                ForEach(found, id: \.["code"]) { friend in
                    Button { dismiss(); wisp.open(.chat("friend:\(friend.code.text)")) } label: {
                        Line(title: friend.name.text, sub: Presence.words(friend)) { Face(name: friend.name.text, face: friend.profile.face.some).opacity(friend.status.state.text == "offline" ? 0.55 : 1) } end: { Chevron() }
                    }
                    .buttonStyle(RowButton())
                }
            }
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

struct AddFriend: View {
    /// Theirs, from an invite link: looked up at once.
    var link: String?
    @State private var wisp = Wisp.shared
    @State private var text = ""
    @State private var found: [JSON] = []
    @State private var looking = false
    /// Why nobody was found, said here: a sign would be behind this window.
    @State private var problem: String?
    @State private var asked: Set<String> = []
    var body: some View {
        SheetTitle(title: link == nil ? "Add a friend" : "Someone wants to be friends", sub: link == nil || problem != nil ? nil : "This link is from the player below. Once they accept, you can chat and join each other's servers.")
        if link == nil, let code = wisp.friends.friendCode.some {
            Copy(label: "Your friend code", value: code)
            Copy(label: "Your link, to send to a friend", value: Links.to(code)).padding(.bottom, 8)
        }
        if link == nil { HStack(spacing: 8) {
            Field(placeholder: "Their code, name or gamertag", text: $text).textInputAutocapitalization(.never).autocorrectionDisabled().onSubmit(look)
            Button("Find", action: look).buttonStyle(.shrine(.paper, small: true)).disabled(text.isEmpty || looking)
        } }
        Group { if looking { Waiting() } }.task { if let link { text = link; look() } }
        if let problem {
            Small(problem, color: .emberSoft)
            if link != nil { Button("Try again", action: look).buttonStyle(.shrine(.paper, wide: true)).padding(.top, 12) }
        }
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
        var said = text.trimmingCharacters(in: .whitespaces)
        guard !said.isEmpty else { return }
        // A pasted invite link is as good as its code.
        if let code = Links.code(in: said) {
            if code.hasPrefix("WISP-") { wisp.adding = false; wisp.invited = Named(name: code); return }
            said = code
        }
        let looked = said
        looking = true
        problem = nil
        found = []
        Task {
            // Codes have dashes or are long; names are at most 20 letters.
            let code = looked.contains("-") || looked.count > 20
            do {
                let answer = try await Engine.call("friend", ["method": code ? "look_up_friend" : "find_friends_by_name", "params": code ? ["code": .string(looked)] : ["name": .string(looked)]])
                found = code ? [answer] : answer.all
                if found.isEmpty { problem = "Nobody by that name on Wisp. Ask for their friend code." }
            } catch { problem = error.localizedDescription }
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
        let friend = wisp.friends.friends.all.first { $0.code.text == code } ?? .null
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
                Frame { ForEach(friend.hosting.all, id: \.["id"]) { server in FriendServerRow(host: friend.name.text, server: server, says: false) } }
            }
            Heading("Ask over")
            AskOver(code: code)
            Heading("Between you")
            Frame {
                Switch(title: "Favourite", sub: "Always at the top.", on: friend.favorite.on) { on in Task { await wisp.friend("set_friend_favorite", ["code": .string(code), "favorite": .flag(on)]) } }
                Switch(title: "Quiet", sub: "Messages come without a sign.", on: friend.muted.on) { on in Task { await wisp.friend("set_friend_muted", ["code": .string(code), "muted": .flag(on)]) } }
                Button { nickname = friend.nickname.text; naming = true } label: { Line("Nickname", sub: friend.nickname.some ?? "Only you see it") { Chevron() } }.buttonStyle(RowButton())
            }
            HStack(spacing: 10) {
                Button("Remove") { ask("Remove", "remove_friend", friend.name.text, "You won't see each other any more. You can add them again.") }.buttonStyle(.shrine(.danger, wide: true))
                Button("Block") { ask("Block", "block_friend", friend.name.text, "They can't ask or write to you again. Unblock them \(wisp.isOwn ? "on the You page" : "in Wisp on your computer").") }.buttonStyle(.shrine(.danger, wide: true))
            }
            .padding(.top, 26)
            Button("Report \(friend.name.text)") { wisp.reporting = Reported(name: friend.name.text, key: code, friendCode: friend.friendCode.text) }.buttonStyle(.shrine(.wood, wide: true)).padding(.top, 10)
        }
        .clothSheet(isPresented: $naming) {
            SheetTitle(title: "Nickname")
            Field(placeholder: friend.profile.name.text, text: $nickname)
            Button("Save") { naming = false; Task { await wisp.friend("set_friend_nickname", ["code": .string(code), "nickname": nickname.isEmpty ? .null : .string(nickname)]) } }.buttonStyle(.shrine(.paper, wide: true)).padding(.top, 14)
        }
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
    @State private var editing = false
    @Environment(\.calm) private var calm

    private struct Person: Identifiable, Equatable {
        let id: String
        let name: String
        var face: String?
        let on: Bool
    }

    private var server: JSON { wisp.friends.serverChats.all.first { $0.conversation.text == conversation } ?? .null }
    private var friend: JSON { wisp.friends.friends.all.first { "friend:\($0.code.text)" == conversation } ?? .null }
    private var group: JSON { wisp.friends.group(conversation) }
    private var isServer: Bool { conversation.hasPrefix("server:") }
    private var isGroup: Bool { conversation.hasPrefix("party:") }
    private var title: String { isServer ? server.name.text : isGroup ? group.name.some ?? "Your group" : friend.name.text }

    private var people: [Person] {
        if isServer { return server.players.texts.map { Person(id: $0, name: $0.hasPrefix(".") ? String($0.dropFirst()) : $0, on: true) } }
        if isGroup { return group.membersShown.all.filter { !$0.me.on }.map { Person(id: $0.code.text, name: $0.name.text, face: $0.face.some, on: $0.status.state.text != "offline") } }
        return []
    }

    /// Who can be asked over from here: this friend, or friends into the group or a server of yours.
    private var asks: Inviting? {
        if isGroup { return group.exists ? .group(group.id.text) : nil }
        if isServer { return server.kind.text == "own" ? wisp.everyServer.first { $0.id.id == server.serverId.text }.map { .server($0.id) } : nil }
        return friend.exists ? .friend(friend.code.text) : nil
    }

    private var here: String {
        if isServer {
            let inside = max(people.count, server.online.int)
            return server.state.text == "running" ? (inside == 0 ? "Nobody in the game" : "\(inside) in the game right now") : "The server is asleep"
        }
        if isGroup { return !group.exists ? "You aren't in it anymore" : people.isEmpty ? "Just you so far" : "\(people.count + 1) people" }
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
            if messages?.isEmpty == true { VStack { Pic("g-map").frame(width: 120); Text(!isServer || server.canSend.on ? "Say something first" : "Nothing to read here yet").font(.fig(16)).foregroundStyle(Color.soft) } } else if messages == nil { Waiting() }
        }
        .environment(\.openURL, OpenURLAction { Links.open($0, stranger: isServer) })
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
        .clothSheet(isPresented: $editing) { GroupSheet(group: group) }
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
                    VStack(alignment: .leading, spacing: 0) {
                        Text(title).font(.pix(21, relativeTo: .title3)).foregroundStyle(Color.cream).lineLimit(1)
                        Text(here).font(.fig(13.5)).foregroundStyle(Color(red: 0.86, green: 0.775, blue: 0.65)).lineLimit(1)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    if let asks { Button("Invite") { wisp.inviting = asks }.buttonStyle(.shrine(.wood, small: true)) }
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
            if group.leading.on, group.chat.exists, wisp.friends["groups"].exists { Button("Name and picture", systemImage: "pencil") { editing = true } }
            Button("Leave the group", systemImage: "rectangle.portrait.and.arrow.right", role: .destructive) {
                let id = group.id
                wisp.question = Question(title: "Leave \(title)?", text: leaving, yes: "Leave", no: "Stay") { Task { if await wisp.friend("leave_party", ["partyId": id]) { wisp.back() } } }
            }
        } else {
            Button("About \(title)", systemImage: "person") { wisp.open(.friend(friend.code.text)) }
        }
    }

    /// What happens to the group when you go.
    private var leaving: String {
        if people.isEmpty { return "Nobody else is in it, so that's the end of it." }
        guard group.leading.on else { return "To come back, someone in it has to ask you in." }
        return group.nextLeader.some.map { "\($0) leads it from then on." } ?? "It ends for everyone: nobody else in it has the newest Wisp, so nobody can take over."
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
        if let member = group.membersShown.all.first(where: { $0.code.text == from }) { return (member.name.text, member.face.some, false) }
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
                Text(Links.marked(message["text"].text)).font(.fig(16, .medium)).foregroundStyle(Color.paperInk).tint(.paperInk).padding(.horizontal, 17).padding(.vertical, 10).background { Parchment(edge: 9) }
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
                    Text(Links.marked(message["text"].text)).font(.fig(16)).foregroundStyle(Color.cream).tint(.cream).padding(.horizontal, 15).padding(.vertical, 9).background { Slice(name: "slot", cut: CGSize(width: 12, height: 12), edge: 8) }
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
        if !mine(message) { Button("Report", systemImage: "flag") { report(message) } }
        Button("Delete for you", systemImage: "trash", role: .destructive) { Task { if await wisp.friend("delete_chat_message", ["conversation": .string(conversation), "id": message.id]) { messages?.removeAll { $0.id == message.id } } } }
    }

    private func report(_ message: JSON) {
        let from = message.from.text, inFriends = !from.hasPrefix("mc:")
        wisp.reporting = Reported(name: name(from).name, key: inFriends ? from : "", friendCode: wisp.friends.friends.all.first { $0.code.text == from }?.friendCode.text ?? "", server: isServer ? title : "", message: message["text"].text, at: message.at.double)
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
            } else if let number = server.proof.some, server.state.text == "running" {
                let host = wisp.friends.friends.all.first { $0.code.text == server.host.text }
                let card = host?.hosting.all.first { $0.id.text == server.serverId.text }
                SayNumber(number: number, host: server.hostName.some ?? "the host", join: card.flatMap { card in card.phones.some.map { address in { wisp.joinHere(address) } } })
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
            if isGroup, group.leading.on, wisp.friends["groups"].exists {
                Button("Take them out of the group") {
                    let id = group.id
                    about = nil
                    wisp.question = Question(title: "Take \(person?.name ?? "them") out?", text: "They stop getting its messages. They can be asked in again later.", yes: "Take out") { Task { await wisp.friend("put_out_of_party", ["partyId": id, "code": .string(key)]) } }
                }
                .buttonStyle(.shrine(.wood, wide: true)).padding(.top, 10)
            }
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
                                    if wisp.isOwn { Text("On this iPhone").font(.fig(14.5)).foregroundStyle(Color.soft) } else if wisp.several, let on = wisp.computer(wisp.account.computer.text) { Text("On \(on.name)").font(.fig(14.5)).foregroundStyle(Color.soft) }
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
                                if let code = friends.friendCode.some { Copy(label: "Your link, to send to a friend", value: Links.to(code)) }
                            }
                        }
                        if wisp.isOwn { mine(friends) }
                        Heading(wisp.own.exists ? "Your computers" : "Computers and accounts")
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
                            Button { wisp.linking = true } label: { Line(title: wisp.computers.isEmpty ? "Link a computer" : "Link another computer", sub: wisp.computers.isEmpty ? "Run its servers from here" : nil) { Pic("i-plus").frame(width: 28).padding(.horizontal, 5) } end: { Chevron() } }.buttonStyle(RowButton())
                            if !wisp.own.exists {
                                Button { wisp.naming = true } label: { Line(title: "Add your Bedrock account", sub: "With your gamertag, on this iPhone") { Pic("i-plus").frame(width: 28).padding(.horizontal, 5) } end: { Chevron() } }.buttonStyle(RowButton())
                            }
                        }
                        if !wisp.computers.isEmpty { Small("Your computer has to be on, with Wisp open, for its servers. Friends and groups work without it.") }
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

    /// What only this phone's own account sets here: a computer's has it in Wisp there.
    @ViewBuilder private func mine(_ friends: JSON) -> some View {
        Heading("Your gamertag")
        Frame {
            Button { wisp.naming = true } label: { Line("Change it", sub: friends.profile.name.text) { Chevron() } }.buttonStyle(RowButton())
            Switch(title: "Friends find you by it", sub: "Off, they need your friend code.", on: friends.findableByName.on) { on in Task { await wisp.friend("set_findable_by_name", ["on": .flag(on)]) } }
            Switch(title: "Say when you've read", sub: "Off, you don't see it of others either.", on: friends.readReceipts.on) { on in Task { await wisp.friend("set_read_receipts", ["on": .flag(on)]) } }
            Button { wisp.dropOwn() } label: { Line("Remove this account", sub: "Its friends and chats go with it") { Chevron() } }.buttonStyle(RowButton())
        }
        Small("A gamertag isn't proof of who someone is. With somebody new, compare friend codes.")
        if !friends.blocked.all.isEmpty {
            Heading("Blocked")
            Frame {
                ForEach(friends.blocked.all, id: \.["code"]) { one in
                    HStack {
                        Line(one.name.some ?? "A player", sub: "Blocked \(agoSaid(one.at.date))")
                        Button("Unblock") { Task { await wisp.friend("unblock_friend", ["code": one.code], done: "Unblocked") } }.buttonStyle(.shrine(.wood, small: true))
                    }
                }
            }
        }
    }

    private func way(_ computer: Computer) -> String {
        ["direct": "Linked straight to this iPhone", "relayed": "On, reached the long way: a little slower", "looking": "Looking for it"][computer.way] ?? "Off, or Wisp is closed there"
    }
}
