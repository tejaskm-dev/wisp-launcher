import SwiftUI

// Every computer has a Friends account of its own, and this phone can have one too, by your
// gamertag. With several you're one of them at a
// time, and stay it until you pick another; the servers of all of them are always there.

extension Wisp {
    /// Who you are in Friends now.
    var account: JSON { accounts.first(where: \.now.on) ?? .null }
    /// Whether there's anyone else to be.
    var several: Bool { accounts.count > 1 }
    /// Waiting for you where you aren't now.
    var elsewhere: Int { accounts.filter { !$0.now.on }.reduce(0) { $0 + $1.waiting.int } }

    func accountName(_ account: JSON) -> String { account.name.some ?? computer(account.computer.text)?.name ?? "You" }

    /// Becomes the player another computer has.
    func become(_ one: JSON) async {
        guard !one.now.on else { return }
        await attempt {
            let now = try await Engine.call("account", ["computer": one.computer])
            take(accounts: now.accounts)
            friends = now.friends
            say("You're \(accountName(account)) now", cue: .bell)
        }
    }

    func take(accounts found: JSON) {
        let was = account.computer.some
        whoIsKnown()
        accounts = found.all
        guard let was, was != account.computer.text else { return }
        // Chats and people that are open belong to who you were.
        for (tab, path) in paths {
            if let first = path.firstIndex(where: \.isSomeones) { paths[tab] = Array(path[..<first]) }
        }
        typing = [:]
        readFriends()
    }

    func readAccounts() {
        soon("accounts") {
            guard let found = try? await Engine.call("accounts") else { return }
            self.take(accounts: found)
        }
    }

    /// The friends of the account a server's computer has: only they can be asked over from there.
    func friends(for server: ServerID) async -> [JSON] {
        if !several || account.computer.text == server.computer { return friends.friends.all }
        return (try? await Engine.call("friends", ["computer": .string(server.computer)]))?.friends.all ?? []
    }
}

private extension Route {
    var isSomeones: Bool {
        switch self {
        case .chat, .friend: true
        default: false
        }
    }
}

/// Your face, where there's more than one you could have. It has the seal when someone waits for
/// you elsewhere.
struct WhoButton: View {
    @State private var wisp = Wisp.shared
    var body: some View {
        if wisp.several {
            Button { wisp.choosing = true } label: {
                Face(name: wisp.accountName(wisp.account), face: wisp.account.face.some, size: 31)
                    .id(wisp.account.computer.text)
                    .transition(.scale(scale: 0.5).combined(with: .opacity))
                    .frame(width: 44, height: 44)
                    .background(Color.ink.opacity(0.6), in: .circle)
                    .overlay(alignment: .topTrailing) { Seal(count: wisp.elsewhere).scaleEffect(0.86).offset(x: 5, y: -4) }
                    .contentShape(.circle)
            }
            .buttonStyle(IconButton())
            .animation(.spring(duration: 0.4, bounce: 0.35), value: wisp.account.computer.text)
            .accessibilityLabel("You're \(wisp.accountName(wisp.account))")
            .accessibilityHint("Switch account")
        }
    }
}

struct ChooseAccount: View {
    @State private var wisp = Wisp.shared
    @State private var going: String?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        SheetTitle(title: "Who are you?", sub: "Your friends, chats and code change with it. Servers stay as they are.")
        Frame {
            ForEach(wisp.accounts, id: \.computer) { one in
                Button { pick(one) } label: {
                    Line(title: wisp.accountName(one), sub: about(one)) { Face(name: wisp.accountName(one), face: one.face.some, size: 48).opacity(one.enabled.on ? 1 : 0.5) } end: {
                        Seal(count: one.now.on ? 0 : one.waiting.int)
                        Lantern(lit: going.map { $0 == one.computer.text } ?? one.now.on, width: 22)
                    }
                }
                .buttonStyle(RowButton())
                .disabled(!one.enabled.on || going != nil)
                .accessibilityAddTraits(one.now.on ? .isSelected : [])
            }
            if !wisp.own.exists {
                Button { dismiss(); wisp.naming = true } label: { Line(title: "Add your Bedrock account", sub: "With your gamertag, on this iPhone") { Pic("i-plus").frame(width: 28).padding(.horizontal, 10) } end: { Chevron() } }.buttonStyle(RowButton())
            }
            Button { dismiss(); wisp.linking = true } label: { Line(title: wisp.computers.isEmpty ? "Link a computer" : "Link another computer") { Pic("i-plus").frame(width: 28).padding(.horizontal, 10) } end: { Chevron() } }.buttonStyle(RowButton())
        }
    }

    private func about(_ one: JSON) -> String {
        if one.own.on { return "Bedrock, on this iPhone" }
        let computer = wisp.computer(one.computer.text), name = computer?.name ?? "your computer"
        if one.enabled.on { return computer?.way == "off" ? "On \(name), which is off" : "On \(name)" }
        return computer?.reachable == true ? "Friends is off there. Turn it on in Wisp on \(name)." : "Turn on \(name) once to see who you are there."
    }

    private func pick(_ one: JSON) {
        if one.now.on { return dismiss() }
        going = one.computer.text
        Feel.play(.on)
        Task {
            await wisp.become(one)
            dismiss()
        }
    }
}

// MARK: Servers by computer

/// Which computer's servers are on the page: all of them, or one's.
struct Places: View {
    @Binding var place: String
    @State private var wisp = Wisp.shared
    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                plate("", "All", nil)
                ForEach(wisp.computers) { plate($0.id, $0.name, $0.reachable) }
            }
            .padding(.horizontal, 18)
        }
        .scrollIndicators(.hidden)
        .padding(.top, 12)
    }

    private func plate(_ id: String, _ name: String, _ lit: Bool?) -> some View {
        let on = place == id
        return Button {
            withAnimation(.spring(duration: 0.35, bounce: 0.2)) { place = id }
        } label: {
            HStack(spacing: 8) {
                if let lit { Lantern(lit: lit, width: 13) }
                Text(name)
            }
        }
        .buttonStyle(.shrine(on ? .paper : .wood, small: true))
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// A computer's name over its servers, and how it is.
struct ComputerHead: View {
    let computer: Computer
    let servers: [JSON]
    var body: some View {
        HStack(spacing: 13) {
            Pic("i-server").frame(width: 38)
            VStack(alignment: .leading, spacing: 1) {
                Text(computer.name).font(.pix(20, relativeTo: .headline)).foregroundStyle(Color.cream).lineLimit(1)
                Text(words).font(.fig(14.5)).foregroundStyle(Color.soft).contentTransition(.opacity)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Lantern(lit: computer.reachable, width: 18).padding(.trailing, 17)
        }
        .opacity(computer.way == "off" ? 0.75 : 1)
        .padding(.top, 24)
        .padding(.bottom, 10)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }

    private var words: String {
        switch computer.way {
        case "looking": return "Looking for it"
        case "direct", "relayed":
            let awake = servers.count { Doing($0).awake }
            let what = servers.isEmpty ? "no servers yet" : awake == 0 ? "all asleep" : awake == servers.count ? (awake == 1 ? "1 server awake" : "all \(awake) awake") : "\(awake) of \(servers.count) awake"
            return computer.way == "relayed" ? "On, but far away: \(what)" : "On, \(what)"
        default: return "Off, or Wisp is closed there"
        }
    }
}
