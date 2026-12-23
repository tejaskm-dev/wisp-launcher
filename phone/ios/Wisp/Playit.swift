import SwiftUI

/// "Trying again in 8 seconds", counted down, with a way not to wait.
struct Retry: View {
    let at: Date?
    let trying: Bool
    let now: () -> Void

    var body: some View {
        if trying || at != nil {
            HStack(spacing: 12) {
                TimelineView(.periodic(from: .now, by: 1)) { time in
                    Text(words(time.date)).font(.fig(14.5, .semibold)).foregroundStyle(Color.cream).monospacedDigit().contentTransition(.numericText())
                }
                Spacer(minLength: 0)
                if !trying { Button("Try now", action: now).buttonStyle(.shrine(.wood, small: true)) }
            }
            .padding(.top, 10)
        }
    }

    private func words(_ time: Date) -> String {
        guard !trying, let at else { return "Trying now…" }
        let left = Int(at.timeIntervalSince(time).rounded(.up))
        if left <= 0 { return "Trying again now…" }
        return left < 90 ? "Trying again in \(left) second\(left == 1 ? "" : "s")" : "Trying again in \(Int((Double(left) / 60).rounded())) minutes"
    }
}

/// playit from the phone: why there's no address, when Wisp tries again, making room, and the
/// owner's own hand on it.
struct Playit: View {
    let id: ServerID
    let playit: JSON
    @State private var wisp = Wisp.shared
    @State private var account: JSON = .null
    @State private var busy = ""
    @State private var open = false

    var body: some View {
        let server = wisp.server(id), full = server.accountFull.on
        VStack(alignment: .leading, spacing: 0) {
            if server.address.some == nil, let old = server.lostAddress.some { Small("Its old address, \(old), stopped working.") }
            if let problem = server.addressProblem.some {
                Small(problem, color: .amber)
                Retry(at: server.addressRetryAt.date, trying: server.addressAsking.on) { Task { await wisp.act(id, "set_up_server_address", done: "It has an address now") } }
            }
            if full { holds(room: true) }
            Button { withAnimation(.snappy) { open.toggle() } } label: {
                HStack(spacing: 6) {
                    Text("Do it yourself").font(.fig(14.5, .semibold))
                    Pic("i-chevron").frame(width: 12).rotationEffect(.degrees(open ? 90 : 0))
                }
                .foregroundStyle(Color.soft).frame(minHeight: 44)
            }
            .buttonStyle(.plain).padding(.top, 6)
            if open {
                Frame {
                    row("Connect to playit.gg again", "If friends can't get in though this looks right.", "Reconnect", "reconnect") {
                        await wisp.attempt { _ = try await wisp.ask(id.computer, "reconnect_playit") }
                    }
                    row("Get a different address", server.address.some == nil ? "Asks for a new one from scratch." : "The one it has now stops working for good.", "New address", "renew") {
                        await wisp.act(id, "renew_server_address", done: "It has a new address")
                    }
                    if !server.playitOff.on {
                        row("Keep it private", "No public address until you want one.", "Make private", "private") { await wisp.act(id, "leave_server_private") }
                    }
                }
                if !full { holds(room: false) }
            }
        }
        .task(id: "\(open) \(full) \(server.address.text) \(server.addressProblem.text)") { if open || full { await load() } }
    }

    private func load() async { account = (try? await wisp.ask(id.computer, "get_playit_account")) ?? account }

    @ViewBuilder private func holds(room: Bool) -> some View {
        let tunnels = account.tunnels.all.filter { !room || ($0.kind.text != "voice" && $0.address.some != nil) }
        if account.exists {
            Small("\(account.used.int) of \(account.allowed.int) addresses used on your playit account.").padding(.bottom, 6)
            if !tunnels.isEmpty {
                Frame {
                    ForEach(tunnels, id: \.["id"]) { tunnel in
                        Line(tunnel.name.some ?? "A tunnel without a name", sub: tunnel.server.some.map { "Used by your server \($0)" } ?? (tunnel.here.on ? "On your computer, but no server uses it" : tunnel.computer.some.map { "Another computer or an old link (\($0))" } ?? "No computer uses it")) {
                            Button("Remove") {
                                wisp.question = Question(title: "Remove \(tunnel.name.some ?? "it")?", text: tunnel.address.some.map { "\($0) stops working for good." } ?? "It has no address yet.", yes: "Remove it", no: "Keep it", danger: true) {
                                    Task { await wisp.attempt { _ = try await wisp.ask(id.computer, "remove_playit_tunnel", ["id": tunnel["id"]]) }; await load() }
                                }
                            }
                            .buttonStyle(.shrine(.wood, small: true))
                        }
                    }
                }
            }
        }
    }

    private func row(_ title: String, _ sub: String, _ word: String, _ what: String, _ work: @escaping () async -> Bool) -> some View {
        Line(title, sub: sub) {
            Button(busy == what ? "One moment" : word) {
                busy = what
                Task { _ = await work(); busy = "" }
            }
            .buttonStyle(.shrine(.wood, small: true)).disabled(!busy.isEmpty)
        }
    }
}
