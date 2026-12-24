import SwiftUI
import WebKit

/// The server's world, as somebody floating over it would see it. The world is drawn by the page
/// in phone/spectate (the same one the desktop uses); the buttons are the app's own.
struct Spectate: View {
    let id: ServerID
    @State private var watch: Watch
    @State private var wisp = Wisp.shared
    @Environment(\.dismiss) private var dismiss
    /// The phone is on its side.
    @Environment(\.verticalSizeClass) private var height
    private var wide: Bool { height == .compact }
    @State private var edges = EdgeInsets()

    init(id: ServerID) {
        self.id = id
        _watch = State(initialValue: Watch(id: id))
    }

    var body: some View {
        let server = wisp.server(id)
        ZStack {
            WorldPage(watch: watch).ignoresSafeArea()
            if let problem = watch.problem {
                cover {
                    Text("Can't show this world").font(.pix(24, relativeTo: .title2)).foregroundStyle(Color.cream)
                    Text(problem).font(.fig(16)).foregroundStyle(Color.soft)
                    Button("Try again") { watch.begin() }.buttonStyle(.paper).padding(.top, 8)
                }
            } else if watch.loading {
                cover {
                    Lantern(lit: true, width: 46)
                    Text("Reading the world").font(.pix(24, relativeTo: .title2)).foregroundStyle(Color.cream)
                    Text("The first look at a new Minecraft version can take a minute.").font(.fig(16)).foregroundStyle(Color.soft)
                }
                .transition(.opacity)
            }
        }
        .animation(.easeOut(duration: 0.35), value: watch.loading)
        .overlay(alignment: .top) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(server.name.text).font(.pix(18, relativeTo: .headline)).foregroundStyle(Color.cream).lineLimit(1)
                    Text(doing(server)).font(.fig(14)).foregroundStyle(Color.soft).lineLimit(1)
                }
                .padding(.horizontal, 14).padding(.vertical, 9)
                .background(Color.ink.opacity(0.66), in: .rect(cornerRadius: 8))
                Spacer(minLength: 0)
                Button(wide ? "Portrait" : "Landscape") { Turning.allow(wide ? .portrait : .landscape, now: true) }
                    .buttonStyle(.shrine(.wood, small: true)).accessibilityLabel(wide ? "Turn upright" : "Turn sideways")
                Button {
                    Turning.allow(.portrait, now: true)
                    dismiss()
                } label: { Pic("i-close").frame(width: 18).frame(width: 44, height: 44).background(Color.ink.opacity(0.66), in: .circle).contentShape(.circle) }
                    .buttonStyle(IconButton()).accessibilityLabel("Stop watching")
            }
            .padding(.horizontal, 14).padding(.top, 6)
        }
        .overlay(alignment: .bottom) {
            if !watch.loading, watch.problem == nil {
                VStack(spacing: 14) {
                    if !wide, let name = watch.name { HStack(spacing: 8) { sides(name) } }
                    ScrollView(.horizontal) {
                        HStack(spacing: 8) {
                            choice("Fly around", on: watch.name == nil) { watch.fly() }
                            ForEach(watch.players, id: \.self) { name in
                                Button { watch.follow(name) } label: {
                                    HStack(spacing: 8) {
                                        if let face = watch.faces[name] { Image(uiImage: face).interpolation(.none).resizable().frame(width: 24, height: 24).clipShape(.rect(cornerRadius: 3)) }
                                        Text(name)
                                    }
                                }
                                .buttonStyle(.shrine(watch.name == name ? .paper : .wood, small: true))
                                .accessibilityAddTraits(watch.name == name ? .isSelected : [])
                            }
                            if wide, let name = watch.name {
                                line
                                sides(name)
                            }
                            if watch.places.count > 1 {
                                line
                                ForEach(watch.places, id: \.self) { place in choice(Watch.called(place), on: watch.place == place) { watch.visit(place) } }
                            }
                        }
                        .padding(.horizontal, 14)
                    }
                    .scrollIndicators(.hidden)
                    // On its side, the stick and the buttons are left and right of these.
                    .padding(.leading, wide && watch.name == nil ? 150 : 0).padding(.trailing, wide && watch.name == nil ? 84 : 0)
                }
                .padding(.bottom, 8)
            }
        }
        .onGeometryChange(for: EdgeInsets.self) { $0.safeAreaInsets } action: { edges = $0 }
        .onChange(of: [edges.leading, edges.trailing, edges.bottom, wide ? 1 : 0], initial: true) {
            // Upright, the buttons are under the stick.
            watch.room = (edges.leading + (wide ? 14 : 22), edges.trailing + (wide ? 14 : 22), edges.bottom + (wide ? 10 : 70))
        }
        .background(Color.ink.ignoresSafeArea())
        .statusBarHidden()
        .persistentSystemOverlays(.hidden)
        .defersSystemGestures(on: .all)
        .onAppear {
            UIApplication.shared.isIdleTimerDisabled = true
            Turning.allow(.allButUpsideDown)
        }
        .onDisappear {
            UIApplication.shared.isIdleTimerDisabled = false
            Turning.allow(.portrait, now: true)
            watch.end()
        }
    }

    private func doing(_ server: JSON) -> String {
        if server.state.text != "running" { return "It's off: this is the last save" }
        if let name = watch.name { return watch.eyes ? "Seeing what \(name) sees" : "Following \(name)" }
        return watch.players.isEmpty ? "Nobody is on right now" : "Flying around"
    }

    private var line: some View { Rectangle().fill(Color.cream.opacity(0.25)).frame(width: 1, height: 24) }

    @ViewBuilder private func sides(_ name: String) -> some View {
        choice("From behind", on: !watch.eyes) { watch.follow(name) }
        choice("Their view", on: watch.eyes) { watch.follow(name, eyes: true) }
    }

    private func choice(_ title: String, on: Bool, press: @escaping () -> Void) -> some View {
        Button(title, action: press).buttonStyle(.shrine(on ? .paper : .wood, small: true)).accessibilityAddTraits(on ? .isSelected : [])
    }

    private func cover<Content: View>(@ViewBuilder _ content: () -> Content) -> some View {
        VStack(spacing: 10, content: content).multilineTextAlignment(.center).padding(30).frame(maxWidth: .infinity, maxHeight: .infinity).background(Color.ink.opacity(0.86).ignoresSafeArea())
    }
}

/// What's being watched, and the page that draws it.
@Observable @MainActor final class Watch: NSObject, WKScriptMessageHandlerWithReply, WKNavigationDelegate {
    let id: ServerID
    private(set) var players: [String] = []
    private(set) var faces: [String: UIImage] = [:]
    private(set) var places: [String] = []
    private(set) var place = "minecraft:overworld"
    private(set) var name: String?
    private(set) var eyes = false
    private(set) var loading = true
    private(set) var problem: String?
    @ObservationIgnored weak var page: WKWebView?
    /// What the stick and its buttons stay clear of: left, right and bottom.
    @ObservationIgnored var room: (Double, Double, Double) = (22, 22, 96) { didSet { makeRoom() } }

    init(id: ServerID) { self.id = id }

    static func called(_ place: String) -> String {
        ["minecraft:overworld": "Overworld", "minecraft:the_nether": "The Nether", "minecraft:the_end": "The End"][place] ?? (place.split(separator: ":").last.map { $0.replacingOccurrences(of: "_", with: " ").capitalized } ?? place)
    }

    func begin() {
        (loading, problem) = (true, nil)
        makeRoom()
        // Further out where the phone is sure to keep up.
        run("start(id, reach)", ["id": id.id, "reach": ProcessInfo.processInfo.physicalMemory > 7_000_000_000 ? 10 : 7])
    }
    func fly() { run("fly()") }
    func follow(_ name: String, eyes: Bool = false) { run("follow(name, eyes)", ["name": name, "eyes": eyes]) }
    func visit(_ place: String) { run("visit(place)", ["place": place]) }
    private func makeRoom() { run("room(left, right, bottom)", ["left": room.0, "right": room.1, "bottom": room.2]) }
    func end() {
        run("end()")
        page?.configuration.userContentController.removeAllScriptMessageHandlers()
    }

    private func run(_ call: String, _ values: [String: Any] = [:]) { page?.callAsyncJavaScript("window.wisp?.\(call)", arguments: values, in: nil, in: .page) }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) async -> (Any?, String?) {
        guard let said = message.body as? [String: Any] else { return (nil, "Not understood") }
        if let told = said["told"] as? String {
            heard(JSON(parsing: Data(told.utf8)))
            return ("null", nil)
        }
        // Only what the view needs, and only about this server.
        guard let method = said["method"] as? String, method.hasPrefix("spectate_"), let params = said["params"] as? String else { return (nil, "Not something this page may ask") }
        do {
            let answer = try await Wisp.shared.ask(id, method, JSON(parsing: Data(params.utf8)))
            return (String(decoding: answer.data, as: UTF8.self), nil)
        } catch { return (nil, error.localizedDescription) }
    }

    private func heard(_ told: JSON) {
        if told.ready.on { return begin() }
        if told.tick.on { return Feel.play(.tick) }
        if let name = told.face.some {
            faces[name] = told.picture.some.flatMap(Art.inline)
            return
        }
        players = told.players.texts
        places = told.places.texts
        place = told.place.text
        name = told.mode.name.some
        eyes = told.mode.kind.text == "eyes"
        loading = told.loading.on
        problem = told.problem.some
    }

    func webView(_ page: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy { action.request.url?.isFileURL == true ? .allow : .cancel }
    func webViewWebContentProcessDidTerminate(_ page: WKWebView) { page.reload() }
}

private struct WorldPage: UIViewRepresentable {
    let watch: Watch
    func makeUIView(context: Context) -> WKWebView {
        let setup = WKWebViewConfiguration()
        setup.websiteDataStore = .nonPersistent()
        setup.userContentController.addScriptMessageHandler(watch, contentWorld: .page, name: "wisp")
        let page = WKWebView(frame: .zero, configuration: setup)
        page.navigationDelegate = watch
        page.isOpaque = false
        page.backgroundColor = UIColor(Color.ink)
        page.scrollView.isScrollEnabled = false
        page.scrollView.contentInsetAdjustmentBehavior = .never
        page.allowsLinkPreview = false
        watch.page = page
        if let file = Bundle.main.url(forResource: "spectate", withExtension: "html") { page.loadFileURL(file, allowingReadAccessTo: file) }
        return page
    }
    func updateUIView(_ page: WKWebView, context: Context) {}
}
