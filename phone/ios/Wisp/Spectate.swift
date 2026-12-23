import SwiftUI
import WebKit

/// The server's world, as somebody floating over it would see it. The world is drawn by the page
/// in phone/spectate (the same one the desktop uses); the buttons are the app's own.
struct Spectate: View {
    let id: ServerID
    @State private var watch: Watch
    @State private var wisp = Wisp.shared
    @Environment(\.dismiss) private var dismiss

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
                    Text(line(server)).font(.fig(14)).foregroundStyle(Color.soft).lineLimit(1)
                }
                .padding(.horizontal, 14).padding(.vertical, 9)
                .background(Color.ink.opacity(0.66), in: .rect(cornerRadius: 8))
                Spacer(minLength: 0)
                Button { dismiss() } label: { Pic("i-close").frame(width: 18).frame(width: 44, height: 44).background(Color.ink.opacity(0.66), in: .circle).contentShape(.circle) }
                    .buttonStyle(IconButton()).accessibilityLabel("Stop watching")
            }
            .padding(.horizontal, 14).padding(.top, 6)
        }
        .overlay(alignment: .bottom) {
            if !watch.loading, watch.problem == nil {
                VStack(spacing: 14) {
                    if let name = watch.name {
                        HStack(spacing: 8) {
                            choice("From behind", on: !watch.eyes) { watch.follow(name) }
                            choice("Their view", on: watch.eyes) { watch.follow(name, eyes: true) }
                        }
                    } else { Steering(watch: watch) }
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
                            if watch.places.count > 1 {
                                Rectangle().fill(Color.cream.opacity(0.25)).frame(width: 1, height: 24)
                                ForEach(watch.places, id: \.self) { place in choice(Watch.called(place), on: watch.place == place) { watch.visit(place) } }
                            }
                        }
                        .padding(.horizontal, 14)
                    }
                    .scrollIndicators(.hidden)
                }
                .padding(.bottom, 8)
            }
        }
        .background(Color.ink.ignoresSafeArea())
        .statusBarHidden()
        .persistentSystemOverlays(.hidden)
        .onAppear { UIApplication.shared.isIdleTimerDisabled = true }
        .onDisappear {
            UIApplication.shared.isIdleTimerDisabled = false
            watch.end()
        }
    }

    private func line(_ server: JSON) -> String {
        if server.state.text != "running" { return "It's off: this is the last save" }
        if let name = watch.name { return watch.eyes ? "Seeing what \(name) sees" : "Following \(name)" }
        return watch.players.isEmpty ? "Nobody is on right now" : "Flying around"
    }

    private func choice(_ title: String, on: Bool, press: @escaping () -> Void) -> some View {
        Button(title, action: press).buttonStyle(.shrine(on ? .paper : .wood, small: true)).accessibilityAddTraits(on ? .isSelected : [])
    }

    private func cover<Content: View>(@ViewBuilder _ content: () -> Content) -> some View {
        VStack(spacing: 10, content: content).multilineTextAlignment(.center).padding(30).frame(maxWidth: .infinity, maxHeight: .infinity).background(Color.ink.opacity(0.86).ignoresSafeArea())
    }
}

/// A stick to fly with, and up and down.
private struct Steering: View {
    let watch: Watch
    @State private var push = CGSize.zero
    @State private var up = 0.0

    var body: some View {
        HStack(alignment: .bottom) {
            Circle().fill(Color.ink.opacity(0.5)).frame(width: 118, height: 118)
                .overlay { Circle().strokeBorder(Color.amber.opacity(0.5), lineWidth: 2) }
                .overlay { Lantern(lit: push != .zero, width: 34).frame(width: 60, height: 60).background(Color.ink.opacity(0.75), in: .circle).offset(push) }
                .contentShape(.circle)
                .gesture(DragGesture(minimumDistance: 0).onChanged { drag in
                    let far = hypot(drag.translation.width, drag.translation.height), most = 40.0, part = far > most ? most / far : 1
                    if push == .zero { Feel.play(.tick) }
                    push = CGSize(width: drag.translation.width * part, height: drag.translation.height * part)
                    move()
                }.onEnded { _ in
                    withAnimation(.spring(duration: 0.3, bounce: 0.4)) { push = .zero }
                    watch.move(0, 0, up)
                })
                .accessibilityLabel("Fly")
            Spacer()
            VStack(spacing: 10) {
                hold("Up", turn: -90, way: 1)
                hold("Down", turn: 90, way: -1)
            }
        }
        .padding(.horizontal, 22)
    }

    private func hold(_ words: String, turn: Double, way: Double) -> some View {
        Pic("i-chevron").frame(width: 20).rotationEffect(.degrees(turn)).frame(width: 54, height: 54)
            .background(Color.ink.opacity(up == way ? 0.9 : 0.6), in: .circle).contentShape(.circle)
            .gesture(DragGesture(minimumDistance: 0).onChanged { _ in
                guard up != way else { return }
                Feel.play(.tick)
                up = way
                move()
            }.onEnded { _ in
                up = 0
                move()
            })
            .accessibilityLabel(words)
    }

    private func move() { watch.move(push.width / 40, -push.height / 40, up) }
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

    init(id: ServerID) { self.id = id }

    static func called(_ place: String) -> String {
        ["minecraft:overworld": "Overworld", "minecraft:the_nether": "The Nether", "minecraft:the_end": "The End"][place] ?? (place.split(separator: ":").last.map { $0.replacingOccurrences(of: "_", with: " ").capitalized } ?? place)
    }

    func begin() {
        (loading, problem) = (true, nil)
        // Further out where the phone is sure to keep up.
        run("start(id, reach)", ["id": id.id, "reach": ProcessInfo.processInfo.physicalMemory > 7_000_000_000 ? 10 : 7])
    }
    func fly() { run("fly()") }
    func follow(_ name: String, eyes: Bool = false) { run("follow(name, eyes)", ["name": name, "eyes": eyes]) }
    func visit(_ place: String) { run("visit(place)", ["place": place]) }
    func move(_ side: Double, _ ahead: Double, _ up: Double) { run("move(side, ahead, up)", ["side": side, "ahead": ahead, "up": up]) }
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
