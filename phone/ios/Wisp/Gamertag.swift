import SwiftUI

// Playing only on this phone: Friends goes by your gamertag, without a computer. And the servers
// friends host, which can be joined from here when they let phones in.

extension Wisp {
    /// The account that lives on this phone, if there is one.
    var own: JSON { accounts.first(where: \.own.on) ?? .null }
    /// Who you are now is this phone's own account.
    var isOwn: Bool { account.own.on }

    /// The servers friends host right now.
    var hosted: [FriendDoor] { friends.friends.all.flatMap { friend in friend.hosting.all.map { FriendDoor(host: friend.name.text, server: $0) } } }

    /// Makes this phone's own account, and becomes it.
    func makeOwn(_ found: JSON) async -> Bool {
        let first = !own.exists
        return await attempt {
            let now = try await Engine.call("make_account", ["name": found.name, "face": found.face])
            take(accounts: now.accounts)
            friends = now.friends
            if first {
                chatting = false
                tab = .friends
            }
            say(first ? "You're \(found.name.text). Now add a friend" : "You're \(found.name.text) now", cue: .bell)
        }
    }

    func dropOwn() {
        let name = own.name.text
        question = Question(title: "Remove \(name)?", text: "Your friends and chats as \(name) are deleted from this iPhone, and friends see you leave. It can't be undone.", yes: "Remove it", no: "Keep it") {
            Task {
                await self.attempt {
                    self.take(accounts: try await Engine.call("forget_account"))
                    self.readFriends()
                    self.say("\(name) is gone from this iPhone")
                }
            }
        }
    }

    /// Opens Minecraft on this phone and joins ("host:port").
    func joinHere(_ address: String) {
        // Minecraft on iPhone opens the link that adds a server and then adds nothing (Mojang's bug
        // MCPE-244672); this one joins.
        guard let colon = address.lastIndex(of: ":"), let link = URL(string: "minecraft://connect?serverUrl=\(address[..<colon])&serverPort=\(address[address.index(after: colon)...])") else { return }
        UIApplication.shared.open(link) { opened in if !opened { self.say("Minecraft isn't on this iPhone", bad: true) } }
    }
}

/// Typing your gamertag, seeing that it's you, and that's the account.
struct GamertagSheet: View {
    @State private var wisp = Wisp.shared
    @State private var text = ""
    @State private var found: JSON = .null
    @State private var problem: String?
    @State private var busy = false
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        Group {
            if found.exists { you } else { ask }
        }
        .transition(.opacity)
    }

    @ViewBuilder private var ask: some View {
        SheetTitle(title: "What's your gamertag?", sub: "The name you have in Minecraft on this iPhone. Friends see it, and can find you by it.")
        Field(placeholder: "Your gamertag", text: $text).textInputAutocapitalization(.never).autocorrectionDisabled().submitLabel(.search).onSubmit(look)
        if let problem { Small(problem, color: .emberSoft) }
        Button(busy ? "Looking" : "Find me", action: look).buttonStyle(.shrine(.paper, wide: true)).disabled(busy || text.trimmingCharacters(in: .whitespaces).isEmpty).padding(.top, 16)
        Small("No password and no sign-in: Wisp only looks the name up on Xbox.")
        if !wisp.own.exists { AgreeLine(to: "friends").padding(.top, 12) }
    }

    @ViewBuilder private var you: some View {
        let name = found.name.text
        SheetTitle(title: "Is this you?")
        HStack(spacing: 16) {
            Face(name: name, face: found.face.some, size: 78)
            VStack(alignment: .leading, spacing: 3) {
                Text(name).font(.pix(24, relativeTo: .title2)).foregroundStyle(Color.cream).lineLimit(2)
                Text(found.known.on ? "Found on Xbox" : "Xbox didn't answer, so this is as you typed it").font(.fig(15)).foregroundStyle(Color.soft)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.bottom, 18)
        Button("That's me") {
            busy = true
            Task {
                if await wisp.makeOwn(found) { dismiss() }
                busy = false
            }
        }
        .buttonStyle(.shrine(.paper, wide: true)).disabled(busy)
        Button("Type it again") { withAnimation { found = .null } }.buttonStyle(.shrine(.wood, wide: true)).disabled(busy).padding(.top, 10)
        Small(wisp.own.exists ? "Your friends and chats stay, and friends see the new name." : "Your friends and chats are kept on this iPhone only. Deleting the app deletes them.")
    }

    private func look() {
        let said = text.trimmingCharacters(in: .whitespaces)
        guard !said.isEmpty, !busy else { return }
        busy = true
        problem = nil
        Task {
            do {
                let one = try await Engine.call("gamertag", ["name": .string(said)])
                Feel.play(.on)
                withAnimation { found = one }
            } catch {
                Feel.play(.wrong)
                problem = error.localizedDescription
            }
            busy = false
        }
    }
}

// MARK: Friends' servers

/// A friend's server, about to be joined.
struct FriendDoor: Identifiable, Equatable {
    let host: String
    let server: JSON
    var id: String { "\(host) \(server.id.text)" }
    var address: String? { server.phones.some }
}

/// A server a friend hosts: the row says how it is, the plate joins it from this phone.
struct FriendServerRow: View {
    let host: String
    let server: JSON
    /// Says whose it is, where that isn't clear already.
    var says = true
    var body: some View {
        let door = FriendDoor(host: host, server: server)
        let playing = server.online.on ? server.players.int == 0 ? "On, nobody playing" : "\(server.players.int) of \(server.maxPlayers.int) playing" : "Waking up"
        Button { Wisp.shared.door = door } label: {
            Line(title: server.name.text, sub: says ? "\(host)'s. \(playing)" : playing) { Lantern(lit: server.online.on).padding(.horizontal, 3) } end: {
                if door.address != nil { Text("Join").font(.fig(15, .bold)).foregroundStyle(Color.amber) } else { Chevron() }
            }
        }
        .buttonStyle(RowButton())
    }
}

struct JoinFriend: View {
    let door: FriendDoor
    @State private var wisp = Wisp.shared
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let server = door.server
        SheetTitle(title: "Join \(server.name.text)", sub: "\(door.host) hosts it, on \(Doing.loader(server.software.some ?? server.loader.text)) \(server.gameVersion.text).")
        if let address = door.address {
            Button("Play on this iPhone") {
                dismiss()
                wisp.joinHere(address)
            }
            .buttonStyle(.shrine(.paper, wide: true))
            Frame { Copy(label: "Or type it in Minecraft", value: address) }.padding(.top, 14)
            Small("If Minecraft says you aren't on the list, ask \(door.host) to add your gamertag under Players.")
        } else {
            Small("Phones can't join this one yet. \(door.host) can let them in: in Wisp, on the server's page, under Ways in.", color: .cream)
        }
        if !wisp.computers.isEmpty { Small("On a computer, join it from Friends in Wisp.") }
    }
}

/// A server's chat before the host's Wisp knows which player you are: say a number in the game.
struct SayNumber: View {
    let number: String
    let host: String
    let join: (() -> Void)?
    var body: some View {
        VStack(spacing: 12) {
            HStack(spacing: 7) {
                ForEach(Array(number.enumerated()), id: \.offset) { _, digit in
                    Text(String(digit)).font(.pix(34, relativeTo: .largeTitle)).foregroundStyle(Color.paperInk).frame(width: 50, height: 58).background { Parchment(edge: 9) }
                }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(number.map(String.init).joined(separator: " "))
            Text("Say this number in the game's chat once. Then \(host)'s Wisp knows it's you, and you can write here.").font(.fig(15.5)).foregroundStyle(Color.cream).multilineTextAlignment(.center)
            if let join { Button("Join the game", action: join).buttonStyle(.shrine(.wood, small: true)) }
        }
        .frame(maxWidth: .infinity)
        .padding(EdgeInsets(top: 18, leading: 18, bottom: 16, trailing: 18))
        .background { Cloth() }
    }
}
