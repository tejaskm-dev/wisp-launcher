import SwiftUI

// Asking friends over from the chat you're in, the links that invite someone who isn't a friend
// yet, and links in what people write.

/// Who's asked where: one friend to any of your places, or any friend to one of them.
enum Inviting: Identifiable, Equatable {
    case friend(String), group(String), server(ServerID)
    var id: String {
        switch self {
        case .friend(let code): "friend \(code)"
        case .group(let id): "group \(id)"
        case .server(let id): "server \(id.key)"
        }
    }
}

/// Links in messages, and Wisp's own (`…/invite/#K7M2-9QXA-4F2P`, a server's with `WISP-` in front;
/// `wisp_core::invites` has the same ones).
enum Links {
    private static let page = "https://wisp-site-ashen.vercel.app/invite/#"
    private static let invite = try! NSRegularExpression(pattern: #"^(?:https://wisp-site-ashen\.vercel\.app/invite/?#|wisp://invite/)((?:WISP-)?[0-9A-Z]{4}-[0-9A-Z]{4}-[0-9A-Z]{4})/?$"#, options: .caseInsensitive)
    private static let link = try! NSRegularExpression(pattern: #"(?:https?://|www\.|discord\.gg/)[^\s<>"'`]+|\bWISP(?:-[0-9A-Z]{4}){3}\b"#, options: .caseInsensitive)

    static func to(_ code: String) -> String { page + code }

    /// The code in an invite link, or nil when it isn't one.
    static func code(in text: String) -> String? {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let found = invite.firstMatch(in: text, range: NSRange(text.startIndex..., in: text)), let code = Range(found.range(at: 1), in: text) else { return nil }
        return text[code].uppercased()
    }

    /// A message with its links ready to press.
    static func marked(_ text: String) -> AttributedString {
        var said = AttributedString(text)
        for found in link.matches(in: text, range: NSRange(text.startIndex..., in: text)) {
            guard var range = Range(found.range, in: text) else { continue }
            // The sentence around it keeps its punctuation.
            while let last = text[range].last {
                let part = text[range]
                let spare = ".,!?;:*_~".contains(last) || (last == ")" && part.count { $0 == ")" } > part.count { $0 == "(" }) || (last == "]" && part.count { $0 == "]" } > part.count { $0 == "[" })
                guard spare else { break }
                range = range.lowerBound..<text.index(before: range.upperBound)
            }
            guard let url = address(String(text[range])), let start = AttributedString.Index(range.lowerBound, within: said), let end = AttributedString.Index(range.upperBound, within: said) else { continue }
            said[start..<end].link = url
            said[start..<end].underlineStyle = .single
        }
        return said
    }

    /// Where a link goes, or nil for one that isn't what it looks like.
    private static func address(_ link: String) -> URL? {
        if link.lowercased().hasPrefix("wisp-") { return URL(string: to(link.uppercased())) }
        guard let url = URL(string: link.lowercased().hasPrefix("http") ? link : "https://\(link)") else { return nil }
        // "https://youtube.com@somewhere.else" goes somewhere else: not a link here.
        guard url.user() == nil, url.password() == nil, url.host()?.contains(".") == true else { return nil }
        return url
    }

    /// Wisp's own invites open here. A stranger's link says where it goes first.
    @MainActor static func open(_ url: URL, stranger: Bool) -> OpenURLAction.Result {
        if let code = code(in: url.absoluteString) {
            Wisp.shared.invited = Named(name: code)
            return .handled
        }
        guard stranger else { return .systemAction }
        Wisp.shared.question = Question(title: "Open \(url.host()?.replacing(/^www\./, with: "") ?? "this link")?", text: "Someone on the server wrote this link: \(url.absoluteString)", yes: "Open it", danger: false) { UIApplication.shared.open(url) }
        return .handled
    }
}

// MARK: Asking friends over

/// From a chat: this friend to your places, or friends to the group or the server it belongs to.
struct InviteSheet: View {
    let to: Inviting
    @State private var wisp = Wisp.shared
    var body: some View {
        switch to {
        case .server(let id): ServerInvites(id: id)
        case .group(let id): GroupInvites(id: id)
        case .friend(let code):
            SheetTitle(title: "Ask \(wisp.friends.friends.all.first { $0.code.text == code }?.name.text ?? "them") over", sub: "They get it in your chat, and join from there.")
            AskOver(code: code)
        }
    }
}

/// Your groups and your servers, to ask one friend to.
struct AskOver: View {
    let code: String
    @State private var wisp = Wisp.shared
    @State private var asked: Set<String> = []

    var body: some View {
        let name = wisp.friends.friends.all.first { $0.code.text == code }?.name.text ?? "them"
        // Another computer's servers are asked to by who you are there.
        let mine = wisp.everyServer.filter { wisp.computer($0.id.computer)?.reachable == true && (!wisp.several || $0.id.computer == wisp.account.computer.text) }
        Frame {
            if wisp.friends.roomForGroups {
                row("To a new group", "One chat for a few of you", "i-friends", "new") {
                    let me = wisp.friends.profile.name.text
                    guard let made = await wisp.makeGroup(String((me.isEmpty ? "\(name)'s group" : "\(me) and \(name)").prefix(32))) else { return false }
                    // It's in the list below from now on, and they've been asked to it.
                    asked.insert(made.id.text)
                    return await wisp.friend("invite_to_party", ["code": .string(code), "partyId": made.id], done: "Asked \(name)")
                }
            }
            ForEach(wisp.friends.groupsIn, id: \.["id"]) { group in
                let title = group.name.some ?? "Your group"
                if group.members.texts.contains(code) {
                    Line(title: title, sub: "They're in it") { GroupFace(group) } end: { EmptyView() }
                } else if let why = group.closedBecause {
                    Line(title: title, sub: why) { GroupFace(group) } end: { EmptyView() }
                } else {
                    row("To \(title)", nil, nil, group.id.text, face: GroupFace(group)) { await wisp.friend("invite_to_party", ["code": .string(code), "partyId": group.id], done: "Asked \(name)") }
                }
            }
            ForEach(mine, id: \.id) { one in
                row("To \(one.server.name.text)", one.server.invited.texts.contains(code) ? "Asked before" : nil, "i-server", one.id.key) { await wisp.act(one.id, "invite_to_server", ["code": .string(code)], done: "Asked \(name)") }
            }
        }
    }

    private func row(_ title: String, _ sub: String?, _ icon: String?, _ key: String, face: GroupFace? = nil, _ work: @escaping () async -> Bool) -> some View {
        let done = asked.contains(key)
        return Button {
            asked.insert(key)
            Task { if await !work() { asked.remove(key) } }
        } label: {
            Line(title: title, sub: sub) { if let face { face } else if let icon { Pic(icon).frame(width: 32, height: 32).frame(width: 44) } } end: { Text(done ? "Asked" : "Ask").font(.fig(15, .bold)).foregroundStyle(done ? Color.soft : .amber) }
        }
        .buttonStyle(RowButton())
        .disabled(done)
    }
}

/// Friends, to bring into the group.
private struct GroupInvites: View {
    let id: String
    @State private var wisp = Wisp.shared

    var body: some View {
        let group = wisp.friends.group("party:\(id)"), members = group.members.texts
        SheetTitle(title: "Invite to \(group.name.some ?? "your group")", sub: group.closedBecause == nil ? "They get it in your chat with them." : nil)
        if let why = group.closedBecause {
            Small(group.leading.on || group["open"].on ? "\(why)." : "\(why). Ask them to bring your friend.", color: .cream)
        } else {
            PickFriends(friends: wisp.friends.friends.all, inside: { members.contains($0.code.text) ? "In the group" : nil }) { await wisp.friend("invite_to_party", ["code": $0.code, "partyId": .string(id)]) }
            if let code = wisp.friends.friendCode.some {
                Copy(label: "Not a friend yet? Send your link", value: Links.to(code)).padding(.top, 10)
                Small("It adds you as a friend. Then you can ask them in.")
            }
        }
    }
}

/// Asking friends to a server, or giving anyone the way in.
struct ServerInvites: View {
    let id: ServerID
    @State private var wisp = Wisp.shared
    @State private var friends: [JSON] = []
    var body: some View {
        let server = wisp.server(id), on = server.friendsIn.texts
        SheetTitle(title: "Invite to \(server.name.text)")
        if let code = server.code.some { Copy(label: "Invite link, for anyone", value: Links.to(code)) }
        if let address = server.address.some { Copy(label: "Address, for people without Wisp", value: address) }
        if let code = server.code.some { Copy(label: "Wisp code", value: code) }
        Group {
            if friends.isEmpty { Small("Friends you add show here, to ask over with one press.") } else if wisp.several, let who = wisp.accounts.first(where: { $0.computer.text == id.computer }) { Small("Asked by \(wisp.accountName(who)), who you are on \(wisp.computer(id.computer)?.name ?? "that computer").") }
        }
        .task { friends = await wisp.friends(for: id) }
        PickFriends(friends: friends, inside: { on.contains($0.code.text) ? "On it now" : server.invited.texts.contains($0.code.text) ? "" : nil }) { await wisp.act(id, "invite_to_server", ["code": $0.code]) }
    }
}

/// A list of friends with a button each, and a box to find one when there are many.
private struct PickFriends: View {
    let friends: [JSON]
    /// Why this one needs no asking; empty for someone asked before.
    let inside: (JSON) -> String?
    let ask: (JSON) async -> Bool
    @State private var name = ""
    @State private var asked: Set<String> = []

    var body: some View {
        let all = friends.sorted { (Presence.rank($0), $0.name.text.lowercased()) < (Presence.rank($1), $1.name.text.lowercased()) }
        let found = name.isEmpty ? all : all.filter { $0.name.text.localizedCaseInsensitiveContains(name) || $0.profile.name.text.localizedCaseInsensitiveContains(name) }
        if all.count > 8 { Field(placeholder: "Find a friend", text: $name).autocorrectionDisabled().padding(.vertical, 8) }
        ForEach(found, id: \.["code"]) { friend in
            let code = friend.code.text, already = inside(friend), done = asked.contains(code)
            HStack {
                Line(title: friend.name.text, sub: already == "" ? "Asked before" : already ?? Presence.words(friend)) { Face(name: friend.name.text, face: friend.profile.face.some) } end: { EmptyView() }
                if already ?? "" == "" {
                    Button(done ? "Asked" : "Invite") {
                        asked.insert(code)
                        Task { if await !ask(friend) { asked.remove(code) } }
                    }
                    .buttonStyle(.shrine(.wood, small: true))
                    .disabled(done)
                    .accessibilityLabel("\(done ? "Asked" : "Invite") \(friend.name.text)")
                }
            }
        }
    }
}

// MARK: Opening an invite

/// An invite link someone sent: who it's from, or which server it's for. Nothing is sent or joined
/// until you press the button.
struct Invited: View {
    let code: String
    @State private var wisp = Wisp.shared
    var body: some View {
        if code.hasPrefix("WISP-") { InvitedToServer(code: code) } else if wisp.friends.enabled.on { AddFriend(link: code) } else if !wisp.friends.exists { Waiting() } else {
            SheetTitle(title: "Someone wants to be friends", sub: "Friends is off. Turn it on in Wisp on your computer, or add your gamertag here, then open the link again.")
            Button("Add your gamertag") { wisp.invited = nil; wisp.naming = true }.buttonStyle(.shrine(.paper, wide: true))
        }
    }
}

private struct InvitedToServer: View {
    let code: String
    @State private var wisp = Wisp.shared
    @State private var answer: JSON?
    @State private var problem: String?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        Group {
            if let server = answer?.server, server.exists { found(server) } else if answer != nil || problem != nil {
                SheetTitle(title: "No server here", sub: problem ?? "No server has \(code) any more. Ask whoever sent it to start the server.")
            } else { Waiting() }
        }
        .task {
            do { answer = try await Engine.call("server_invite", ["code": .string(code)]) } catch { problem = error.localizedDescription }
        }
    }

    @ViewBuilder private func found(_ server: JSON) -> some View {
        let playing = server.online.on ? server.players.int == 0 ? "It's on, nobody playing." : "\(server.players.int) of \(server.maxPlayers.int) playing now." : server.starting.on ? "It's waking up." : "It isn't running right now."
        SheetTitle(title: "Join \(server.name.text)", sub: "\(Doing.loader(server.software.some ?? server.loader.text)) \(server.gameVersion.text). \(playing)")
        if let address = server.phones.some {
            Button("Play on this iPhone") { dismiss(); wisp.joinHere(address) }.buttonStyle(.shrine(.paper, wide: true)).disabled(!server.online.on)
            Frame { Copy(label: "Or type it in Minecraft", value: address) }.padding(.top, 14)
            Small("If Minecraft says you aren't on the list, ask whoever sent this to add your gamertag.")
        } else {
            Small("Phones can't join this one. Open the link on a computer with Wisp, and it brings the server's mods along.", color: .cream)
            Frame { Copy(label: "The link, for your computer", value: Links.to(code)) }.padding(.top, 14)
        }
    }
}
