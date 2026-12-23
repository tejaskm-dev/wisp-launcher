import AppIntents
import SwiftUI
import WidgetKit

@main
struct WispWidgets: WidgetBundle {
    var body: some Widget {
        ServerWidget()
        FriendsWidget()
        ServerLockWidget()
    }
}

// MARK: When

struct Moment: TimelineEntry {
    let date: Date
    let glance: Glance?
    let server: Glance.Server?
    /// What's shown was true a while ago.
    var old: Bool { date.timeIntervalSince(glance?.at ?? date) > 20 * 60 }
    /// Starting takes a minute or two. Longer than that, nobody has looked since.
    var lost: Bool { server?.busy == true && date.timeIntervalSince(glance?.at ?? date) > 3 * 60 }
    var stale: Bool { old || lost }

    static let sample: Moment = {
        let server = Glance.Server(computer: "", id: "", computerName: "Your computer", name: "Maple Hollow", state: "running", players: ["Maple", "Fox"], here: true, agreed: true)
        let friends = [("MapleFox", true), ("Juniper", true), ("Birch", false), ("Clover", true)].map { Glance.Friend(name: $0.0, on: $0.1, doing: $0.1 ? "On Wisp" : "Not here") }
        return Moment(date: .now, glance: Glance(servers: [server], friends: friends, friendsOn: true, waiting: 2), server: server)
    }()

    static func timeline(_ key: String?) -> Timeline<Moment> {
        let glance = Glance.read(), server = glance?.server(key), now = Date.now, at = glance?.at ?? now
        // The same news again once it's old, so the widget says when it was true.
        let turns = [now, at + 3 * 60 + 1, at + 20 * 60 + 1].filter { $0 >= now }
        return Timeline(entries: turns.map { Moment(date: $0, glance: glance, server: server) }, policy: .after(now + 60 * 60))
    }
}

struct PickServer: WidgetConfigurationIntent {
    static let title: LocalizedStringResource = "Server"
    static let description = IntentDescription("Which server to show.")
    @Parameter(title: "Server") var server: ServerChoice?
}

struct ServerTimes: AppIntentTimelineProvider {
    func placeholder(in context: Context) -> Moment { .sample }
    func snapshot(for pick: PickServer, in context: Context) async -> Moment { context.isPreview && Glance.read()?.servers.isEmpty != false ? .sample : Moment.timeline(pick.server?.id).entries[0] }
    func timeline(for pick: PickServer, in context: Context) async -> Timeline<Moment> { Moment.timeline(pick.server?.id) }
}

struct FriendTimes: TimelineProvider {
    func placeholder(in context: Context) -> Moment { .sample }
    func getSnapshot(in context: Context, completion: @escaping (Moment) -> Void) { completion(context.isPreview && Glance.read()?.friends.isEmpty != false ? .sample : Moment.timeline(nil).entries[0]) }
    func getTimeline(in context: Context, completion: @escaping (Timeline<Moment>) -> Void) { completion(Moment.timeline(nil)) }
}

// MARK: Words

extension Moment {
    var words: String {
        guard let server else { return "Make one in Wisp" }
        let then = glance.map { " at \($0.at.formatted(date: .omitted, time: .shortened))" } ?? ""
        if !server.here { return "\(server.computerName) is off" }
        switch server.state {
        case "running": return old ? "Was on\(then)" : server.players.isEmpty ? "On, nobody playing" : "On, \(server.players.count) playing"
        case "preparing", "starting": return lost ? "Waking up\(then)" : "Waking up"
        case "stopping": return lost ? "Stopping\(then)" : "Saving the world"
        case "crashed": return "Stopped by itself"
        default: return old ? "Asleep\(then)" : "Asleep"
        }
    }
    var lit: Bool { server?.on == true }
    var page: URL? { server.flatMap { URL(string: "wisp://server/\($0.key)") } }
    var join: URL? { server.flatMap { URL(string: "wisp://join/\($0.key)") } }
}

// MARK: A server

struct ServerWidget: Widget {
    var body: some WidgetConfiguration {
        AppIntentConfiguration(kind: "server", intent: PickServer.self, provider: ServerTimes()) { ServerFace(moment: $0) }
            .configurationDisplayName("Your server")
            .description("Lit up when it's on, and a button to wake it.")
            .supportedFamilies([.systemSmall, .systemMedium, .systemLarge])
            .contentMarginsDisabled()
    }
}

struct ServerFace: View {
    let moment: Moment
    @Environment(\.widgetFamily) private var family

    var body: some View {
        Group {
            switch family {
            case .systemMedium: medium
            case .systemLarge: large
            default: small
            }
        }
        .foregroundStyle(Color.cream)
        .widgetURL(moment.page)
        .containerBackground(for: .widget) { Scenery(name: family == .systemMedium ? "medium" : family == .systemLarge ? "large" : "small", lit: moment.lit, words: family == .systemMedium ? .trailing : .bottom) }
    }

    private var ghost: some View { Pic(moment.lit ? "g-lantern" : moment.server?.busy == true ? "g-tea" : "g-sleep") }
    private var name: String { moment.server?.name ?? "No servers yet" }

    private func status(_ size: CGFloat) -> some View {
        HStack(spacing: 6) {
            Lantern(lit: moment.lit, width: size * 0.86)
            Text(moment.words).font(.fig(size, .medium)).lineLimit(1).minimumScaleFactor(0.75).invalidatableContent()
        }
    }

    private var small: some View {
        VStack(alignment: .leading, spacing: 2) {
            Spacer(minLength: 0)
            HStack(alignment: .bottom, spacing: 0) {
                ghost.frame(width: 66, height: 54, alignment: .bottomLeading)
                Spacer(minLength: 4)
                Doing(moment: moment, small: true).padding(.bottom, 5)
            }
            Text(name).font(.pix(20)).lineLimit(1).minimumScaleFactor(0.65)
            status(13)
        }
        .padding(14)
    }

    private var medium: some View {
        HStack(alignment: .bottom, spacing: 0) {
            ghost.frame(width: 84, height: 68, alignment: .bottomLeading).padding(.leading, 14)
            Spacer(minLength: 0)
            VStack(alignment: .leading, spacing: 5) {
                Text(name).font(.pix(23)).lineLimit(2).minimumScaleFactor(0.65)
                status(14)
                if moment.lit, !moment.stale, let players = moment.server?.players, !players.isEmpty { Heads(names: players) }
                Doing(moment: moment).padding(.top, 5)
            }
            .frame(width: 178, alignment: .leading)
        }
        .padding(.vertical, 15)
        .padding(.trailing, 15)
        .frame(maxHeight: .infinity)
    }

    private var large: some View {
        VStack(alignment: .leading, spacing: 5) {
            Spacer(minLength: 0)
            ghost.frame(width: 104, height: 84, alignment: .bottomLeading).padding(.bottom, -5)
            Text(name).font(.pix(30)).lineLimit(1).minimumScaleFactor(0.6)
            HStack {
                status(16)
                Spacer(minLength: 6)
                if moment.lit, !moment.stale, let players = moment.server?.players, !players.isEmpty { Heads(names: players) }
            }
            Doing(moment: moment, wide: true).padding(.top, 9)
        }
        .padding(18)
    }
}

/// The one thing to do with it now.
private struct Doing: View {
    let moment: Moment
    var small = false
    var wide = false
    var body: some View {
        if let server = moment.server {
            if moment.stale || !server.here {
                Button(intent: LookAgain()) { Plate(text: small ? nil : "Check", icon: "arrow.clockwise", wood: true, wide: wide) }.buttonStyle(.plain).accessibilityLabel("Check again")
            } else if server.on {
                // Small ones open as a whole, so there's nothing to press.
                if !small, let join = moment.join { Link(destination: join) { Plate(text: "Join", icon: "play.fill", wide: wide) } }
            } else if !server.busy, server.agreed {
                Button(intent: StartServer(server)) { Plate(text: small ? nil : "Start", icon: "play.fill", wide: wide) }.buttonStyle(.plain).accessibilityLabel("Start \(server.name)")
            }
        }
    }
}

private struct Plate: View {
    let text: String?
    let icon: String
    var wood = false
    var wide = false
    @Environment(\.widgetRenderingMode) private var mode
    var body: some View {
        // On a tinted home screen every letter turns white, which paper can't carry.
        let dark = wood || mode != .fullColor
        HStack(spacing: 7) {
            Image(systemName: icon).font(.system(size: 12, weight: .bold))
            if let text { Text(text).font(.fig(15, .bold)) }
        }
        .foregroundStyle(dark ? Color.cream : .paperInk)
        .padding(.horizontal, text == nil ? 0 : 18)
        .frame(minWidth: 42, maxWidth: wide ? .infinity : nil, minHeight: wide ? 42 : 34)
        .background { if dark { Wood(edge: 9) } else { Parchment(edge: 9) } }
    }
}

private struct Heads: View {
    let names: [String]
    var body: some View {
        HStack(spacing: -5) {
            ForEach(Array(names.prefix(5).enumerated()), id: \.offset) { Face(name: $1, size: 24) }
            if names.count > 5 { Text("+\(names.count - 5)").font(.fig(12, .semibold)).padding(.leading, 9) }
        }
    }
}

/// The gate: lamps lit when the server is on. It darkens where the words are.
private struct Scenery: View {
    let name: String
    let lit: Bool
    let words: Edge
    var body: some View {
        Image(uiImage: Art.image("\(name)-\(lit ? "lit" : "night")")).resizable().scaledToFill()
            .overlay {
                switch words {
                case .bottom: LinearGradient(stops: [.init(color: .ink.opacity(0), location: 0.3), .init(color: .ink.opacity(0.74), location: 0.68), .init(color: .ink.opacity(0.94), location: 1)], startPoint: .top, endPoint: .bottom)
                default: LinearGradient(stops: [.init(color: .ink.opacity(0), location: 0.38), .init(color: .ink.opacity(0.5), location: 0.6)], startPoint: .leading, endPoint: .trailing)
                }
            }
    }
}

// MARK: Friends

struct FriendsWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "friends", provider: FriendTimes()) { FriendsFace(moment: $0) }
            .configurationDisplayName("Friends")
            .description("A lantern for each friend, lit when they're here.")
            .supportedFamilies([.systemSmall, .systemMedium])
            .contentMarginsDisabled()
    }
}

struct FriendsFace: View {
    let moment: Moment
    @Environment(\.widgetFamily) private var family

    var body: some View {
        let small = family == .systemSmall, friends = moment.glance?.friends ?? []
        VStack(spacing: 0) {
            ZStack(alignment: .top) {
                Image(uiImage: Art.image("rope", scale: 1.5)).resizable(resizingMode: .tile).asPainted().frame(height: 8.6)
                HStack(alignment: .top, spacing: 0) {
                    ForEach(Array(friends.prefix(small ? 3 : 5).enumerated()), id: \.offset) { _, friend in
                        VStack(spacing: 2) {
                            Lantern(lit: friend.on && !moment.old, width: 28)
                                .background { if friend.on, !moment.old { RadialGradient(colors: [.amber.opacity(0.4), .clear], center: .center, startRadius: 2, endRadius: 38).frame(width: 78, height: 78) } }
                            Text(friend.name).font(.fig(small ? 11 : 12, .semibold)).foregroundStyle(friend.on && !moment.old ? Color.cream : .soft).lineLimit(1).minimumScaleFactor(0.8)
                        }
                        .padding(.horizontal, 2)
                        .frame(maxWidth: .infinity)
                    }
                }
                .padding(.horizontal, 8)
                .padding(.top, 2)
            }
            .padding(.top, 15)
            Spacer(minLength: 0)
            HStack(alignment: .bottom, spacing: 11) {
                Pic("g-pair").frame(width: small ? 58 : 84)
                VStack(alignment: .leading, spacing: 1) {
                    Text(title(friends)).font(.pix(small ? 17 : 21)).lineLimit(small ? 2 : 1).minimumScaleFactor(0.7)
                    if !small { Text(line(friends)).font(.fig(14)).foregroundStyle(Color.soft).lineLimit(1).minimumScaleFactor(0.8) }
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 14)
            .padding(.bottom, 13)
        }
        .foregroundStyle(Color.cream)
        .widgetURL(URL(string: "wisp://friends"))
        .containerBackground(for: .widget) {
            Cloth().padding(-10).overlay { LinearGradient(colors: [.ink.opacity(0), .ink.opacity(0.55)], startPoint: .top, endPoint: .bottom) }
        }
    }

    private func title(_ friends: [Glance.Friend]) -> String {
        guard moment.glance?.friendsOn == true, !friends.isEmpty else { return "Add a friend" }
        let on = friends.filter(\.on).count
        if moment.old { return "Open to look" }
        return on == 0 ? "Nobody's here" : on == 1 ? "1 friend here" : "\(on) friends here"
    }
    private func line(_ friends: [Glance.Friend]) -> String {
        guard let glance = moment.glance, !friends.isEmpty else { return "They show up here" }
        if glance.waiting > 0 { return glance.waiting == 1 ? "1 thing waiting for you" : "\(glance.waiting) things waiting for you" }
        if let one = friends.first(where: \.on), !moment.old { return "\(one.name): \(one.doing)" }
        return "Last looked at \(glance.at.formatted(date: .omitted, time: .shortened))"
    }
}

// MARK: The lock screen

struct ServerLockWidget: Widget {
    var body: some WidgetConfiguration {
        AppIntentConfiguration(kind: "server-lock", intent: PickServer.self, provider: ServerTimes()) { LockFace(moment: $0) }
            .configurationDisplayName("Your server")
            .description("Whether it's on, and how many are playing.")
            .supportedFamilies([.accessoryCircular, .accessoryRectangular, .accessoryInline])
    }
}

struct LockFace: View {
    let moment: Moment
    @Environment(\.widgetFamily) private var family
    var body: some View {
        Group {
            switch family {
            case .accessoryInline: Text("\(moment.server?.name ?? "Wisp"): \(moment.words)")
            case .accessoryRectangular:
                HStack(spacing: 9) {
                    Lantern(lit: moment.lit, width: 26).opacity(moment.lit ? 1 : 0.6)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(moment.server?.name ?? "Wisp").font(.pix(17)).lineLimit(1).minimumScaleFactor(0.7).widgetAccentable()
                        Text(moment.words).font(.fig(14)).lineLimit(1).minimumScaleFactor(0.8)
                    }
                    Spacer(minLength: 0)
                }
            default:
                ZStack {
                    AccessoryWidgetBackground()
                    VStack(spacing: -1) {
                        Lantern(lit: moment.lit, width: 18).opacity(moment.lit ? 1 : 0.6)
                        Text(moment.lit && !moment.stale ? "\(moment.server?.players.count ?? 0)" : "-").font(.pix(15)).widgetAccentable()
                    }
                }
                .accessibilityLabel("\(moment.server?.name ?? "Wisp"), \(moment.words)")
            }
        }
        .widgetURL(moment.page)
        .containerBackground(for: .widget) { Color.clear }
    }
}
