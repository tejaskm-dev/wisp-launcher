import SwiftUI

// The privacy policy and the terms, and telling Wisp's developers about someone. The words are the
// engine's (legal/legal.json), the same ones the desktop app and the website show.

/// Reads the words once.
@MainActor @Observable
final class Legal {
    static let shared = Legal()
    private(set) var text = JSON.null
    func read() async { if !text.exists { text = (try? await Engine.call("legal")) ?? .null } }
    func document(_ id: String) -> JSON { text.documents.all.first { $0.id.text == id } ?? .null }
}

/// Wisp's address opens an email, and the two documents open where they're named.
@MainActor private func linked(_ line: String, documents: Bool = false) -> AttributedString {
    var said = AttributedString(line)
    var links = [(Legal.shared.text.contact.text, "mailto:\(Legal.shared.text.contact.text)")]
    if documents { links += [("terms of service", "wisp://legal/terms"), ("privacy policy", "wisp://legal/privacy")] }
    for (words, link) in links where !words.isEmpty {
        guard let found = said.range(of: words) else { continue }
        said[found].link = URL(string: link)
        said[found].underlineStyle = .single
    }
    return said
}

/// A page of its own, from the app's settings.
struct LegalPage: View {
    let id: String
    @State private var legal = Legal.shared
    var body: some View {
        Page(title: legal.document(id).title.some ?? (id == "terms" ? "Terms of service" : "Privacy policy")) { LegalWords(id: id) }
    }
}

/// The same over whatever's open, where there's something to agree to.
private struct LegalSheet: View {
    let id: String
    @State private var legal = Legal.shared
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                HStack(alignment: .top) {
                    Text(legal.document(id).title.text).font(.pix(27, relativeTo: .title)).foregroundStyle(Color.cream).frame(maxWidth: .infinity, alignment: .leading).accessibilityAddTraits(.isHeader)
                    Button { dismiss() } label: { Pic("i-close").frame(width: 20).frame(width: 44, height: 44).contentShape(.rect) }.buttonStyle(IconButton()).padding(.top, -6).accessibilityLabel("Close")
                }
                LegalWords(id: id)
            }
            .padding(EdgeInsets(top: 34, leading: 20, bottom: 40, trailing: 20))
        }
        .foregroundStyle(Color.cream)
        .presentationDetents([.large])
        .presentationCornerRadius(0)
        .presentationBackground { Color.ink.ignoresSafeArea() }
        .onAppear { Feel.play(.sheet) }
    }
}

/// Five notes that say it all, then every part, unrolling where it's pressed.
private struct LegalWords: View {
    let id: String
    @State private var legal = Legal.shared
    @State private var open: Set<String> = []
    @Environment(\.calm) private var calm

    var body: some View {
        let shown = legal.document(id)
        VStack(alignment: .leading, spacing: 0) {
            Text(shown.tagline.text).font(.fig(17)).foregroundStyle(Color.cream).padding(.top, 6)
            ScrollView(.horizontal) {
                HStack(alignment: .top, spacing: 12) { ForEach(shown.short.all, id: \.["title"]) { note($0) } }
                    .fixedSize(horizontal: false, vertical: true)
                    .scrollTargetLayout()
                    .padding(.vertical, 12)
            }
            .contentMargins(.horizontal, 18, for: .scrollContent)
            .scrollTargetBehavior(.viewAligned)
            .scrollIndicators(.hidden)
            .scrollClipDisabled()
            .padding(.horizontal, -18)
            .padding(.top, 8)
            Heading("Every part in full")
            Frame { ForEach(shown.sections.all, id: \.["id"]) { part($0) } }
            Small("Last changed \(legal.text.updated.text)")
        }
        .task { await legal.read() }
    }

    private func note(_ note: JSON) -> some View {
        VStack(spacing: 0) {
            Pic("g-\(note.ghost.text)").frame(height: 82)
            Text(note.title.text).font(.pix(19, relativeTo: .headline)).foregroundStyle(Color.paperInk).padding(.top, 10)
            Text(note["text"].text).font(.fig(14.5)).foregroundStyle(Color.paperInk.opacity(0.82)).padding(.top, 5)
            Spacer(minLength: 0)
        }
        .multilineTextAlignment(.center)
        .padding(EdgeInsets(top: 20, leading: 18, bottom: 20, trailing: 18))
        .frame(width: 206)
        .frame(maxHeight: .infinity)
        .background { Parchment() }
        .accessibilityElement(children: .combine)
    }

    private func part(_ section: JSON) -> some View {
        let id = section.id.text, shown = open.contains(id)
        return VStack(alignment: .leading, spacing: 0) {
            Button {
                Feel.play(shown ? .close : .open, volume: 0.6)
                withAnimation(calm ? nil : .spring(duration: 0.38, bounce: 0.12)) { if shown { open.remove(id) } else { open.insert(id) } }
            } label: {
                Line(section.title.text) { Chevron().rotationEffect(.degrees(shown ? 90 : 0)) }
            }
            .buttonStyle(RowButton())
            .accessibilityValue(shown ? "Open" : "Closed")
            if shown { VStack(alignment: .leading, spacing: 11) { ForEach(Array(section.blocks.all.enumerated()), id: \.offset) { block($0.element) } }.padding(.bottom, 16).transition(.opacity) }
        }
        .clipped()
    }

    @ViewBuilder private func block(_ block: JSON) -> some View {
        if let text = block["text"].some {
            Text(linked(text)).font(.fig(16)).foregroundStyle(Color.soft).tint(.amber).frame(maxWidth: .infinity, alignment: .leading)
        } else if block.list.exists {
            ForEach(block.list.texts, id: \.self) { line in
                HStack(alignment: .firstTextBaseline, spacing: 11) {
                    Rectangle().fill(Color.emberSoft).frame(width: 6, height: 6).offset(y: -4)
                    Text(linked(line)).font(.fig(16)).foregroundStyle(Color.soft).tint(.amber).frame(maxWidth: .infinity, alignment: .leading)
                }
            }
        } else {
            ForEach(block.who.all, id: \.["name"]) { one in
                VStack(alignment: .leading, spacing: 2) {
                    Text(one.name.text).font(.fig(16, .semibold)).foregroundStyle(Color.cream)
                    Text(one.why.text).font(.fig(15)).foregroundStyle(Color.soft)
                    Text(one.when.text).font(.fig(14)).foregroundStyle(Color.amber)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityElement(children: .combine)
            }
        }
    }
}

/// What you agree to, said right where you do it. `to`: "start" or "friends".
struct AgreeLine: View {
    let to: String
    @State private var legal = Legal.shared
    @State private var reading: Reading?
    private struct Reading: Identifiable { let id: String }
    var body: some View {
        Text(linked(legal.text.agree[to].text, documents: true)).font(.fig(13.5)).foregroundStyle(Color.soft).tint(.cream)
            .frame(maxWidth: .infinity, alignment: .leading)
            .environment(\.openURL, OpenURLAction { url in
                reading = Reading(id: url.lastPathComponent)
                return .handled
            })
            .sheet(item: $reading) { LegalSheet(id: $0.id) }
            .task { await legal.read() }
    }
}

// MARK: Reporting

/// Who a report is about, and what they wrote when it's about one message.
struct Reported: Identifiable, Equatable {
    let id = UUID()
    let name: String
    /// Their friend key, when they're someone in Friends (a player on a server has none).
    var key = ""
    var friendCode = ""
    var server = ""
    var message = ""
    var at = 0.0
}

/// What it's about, what happened, then the email Wisp writes of it.
struct ReportSheet: View {
    let who: Reported
    @State private var wisp = Wisp.shared
    @State private var legal = Legal.shared
    @State private var reason = ""
    @State private var words = ""
    @State private var block = true
    @State private var busy = false
    @State private var written: JSON?
    @State private var copied = false
    @State private var blocked = false
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        Group { if let written { done(written) } else { ask } }.task { await legal.read() }
    }

    @ViewBuilder private var ask: some View {
        let about = legal.text.report
        SheetTitle(title: "Report \(who.name)", sub: about.note.text)
        if !who.message.isEmpty {
            Text("They wrote: \u{201C}\(who.message)\u{201D}").font(.fig(15.5)).foregroundStyle(Color.cream).lineLimit(4).frame(maxWidth: .infinity, alignment: .leading).padding(.bottom, 16)
        }
        Text("What's it about?").font(.fig(16.5, .semibold)).foregroundStyle(Color.cream).padding(.bottom, 9)
        LazyVGrid(columns: [GridItem(.flexible(), spacing: 9), GridItem(.flexible())], spacing: 9) {
            ForEach(about.reasons.all, id: \.["id"]) { one in
                let on = one.id.text == reason
                Button {
                    Feel.play(.tap)
                    reason = one.id.text
                } label: {
                    Text(one.label.text).font(.fig(15, .semibold)).foregroundStyle(on ? Color.paperInk : .cream).multilineTextAlignment(.center).lineLimit(2).minimumScaleFactor(0.85)
                        .padding(.horizontal, 10).frame(maxWidth: .infinity, minHeight: 52)
                        .background { if on { Parchment(edge: 9) } else { Wood(edge: 9) } }
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
        if reason == "child" || reason == "threats" { Small(about.danger.text, color: .amber) }
        Field(placeholder: "What happened? (optional)", text: $words, multiline: true).padding(.top, 16)
        if !who.key.isEmpty { Switch(title: "Block \(who.name) too", sub: "They're taken off your friends and can't ask or write to you again.", on: block) { block = $0 }.padding(.top, 6) }
        Button("Write the email", action: write).buttonStyle(.shrine(.paper, wide: true)).disabled(reason.isEmpty || busy).padding(.top, 14)
    }

    @ViewBuilder private func done(_ written: JSON) -> some View {
        SheetTitle(title: "Press Send in your email app", sub: written.whole.on ? "Wisp put your report in a new email. It only reaches us once you send it." : "Wisp opened a new email and copied your report. Paste it in, then send it.")
        if blocked { Small("\(who.name) is blocked. They can't ask or write to you again.", color: .cream) }
        Small("No email app here? Copy the report and send it to \(legal.text.contact.text) from anywhere.")
        Button("Done") { dismiss() }.buttonStyle(.shrine(.paper, wide: true)).padding(.top, 16)
        Button(copied ? "Copied" : "Copy the report") { copy(written) }.buttonStyle(.shrine(.wood, wide: true)).padding(.top, 10)
    }

    private func copy(_ written: JSON) {
        UIPasteboard.general.string = written["text"].text
        copied = true
    }

    private func write() {
        busy = true
        let info = Bundle.main.infoDictionary
        let version = "\(info?["CFBundleShortVersionString"] as? String ?? "") (\(info?["CFBundleVersion"] as? String ?? "")) on iPhone"
        Task {
            await wisp.attempt {
                let email = try await Engine.call("report", ["reason": .string(reason), "name": .string(who.name), "key": .string(who.key), "friendCode": .string(who.friendCode), "server": .string(who.server), "message": .string(who.message), "at": .number(who.at), "words": .string(words), "version": .string(version)])
                // Blocking comes first: it helps even if the email never goes.
                if block, !who.key.isEmpty, await wisp.friend("block_friend", ["code": .string(who.key)]) {
                    blocked = true
                    if [.friend(who.key), .chat("friend:\(who.key)")].contains(wisp.path.last) { wisp.back() }
                }
                if !email.whole.on { copy(email) }
                withAnimation { written = email }
                if let url = URL(string: email.url.text) { await UIApplication.shared.open(url) }
            }
            busy = false
        }
    }
}
