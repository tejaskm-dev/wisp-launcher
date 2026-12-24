import SwiftUI

// Groups: chats for a few friends. As many as you like, and each stays until you leave it.

extension JSON {
    /// The groups you're in. A computer with an older Wisp knows of one, and says its chat apart.
    var groupsIn: [JSON] {
        if self["groups"].exists { return self["groups"].all }
        guard self["party"].exists else { return [] }
        var one = self["party"]
        one["chat"] = self["partyChat"]
        return [one]
    }

    /// The group a conversation belongs to.
    func group(_ conversation: String) -> JSON { groupsIn.first { "party:\($0.id.text)" == conversation } ?? .null }

    /// Another can be made: an older Wisp would lose the one it has.
    var roomForGroups: Bool { self["groups"].exists || !self["party"].exists }

    /// Who leads a group, by name.
    var leaderName: String { self["membersShown"].all.first { $0.leader.on }?.name.text ?? "whoever started it" }

    /// Why you can't ask anyone into a group, if so.
    var closedBecause: String? {
        if !self["leading"].on, !self["open"].on { return "Only \(leaderName) can ask people in" }
        let limit = self["limit"].int
        if limit > 0, self["members"].all.count >= limit { return "Full, with \(limit) people in it" }
        return nil
    }
}

/// A group's picture, or the faces of the people in it.
struct GroupFace: View {
    /// The pictures a group can have, by the names every Wisp knows them by.
    static let pictures = [("wave", "Waving ghost"), ("pair", "Two ghosts"), ("lantern", "Ghost with a lantern"), ("map", "Ghost with a map"), ("tea", "Ghost with tea"), ("crate", "Ghost with a crate"), ("book", "Ghost with a book"), ("sleep", "Sleeping ghost")]

    let picture: String?
    let members: [Talk.Member]
    init(picture: String?, members: [Talk.Member]) { self.picture = picture; self.members = members }
    init(_ group: JSON) { self.init(picture: group.picture.some, members: Talk.Member.others(in: group)) }

    var body: some View {
        if let picture, Self.pictures.contains(where: { $0.0 == picture }) { Pic("g-\(picture)").frame(width: 44, height: 48) } else { Faces(members: members) }
    }
}

extension Talk.Member {
    static func others(in group: JSON) -> [Self] { group.membersShown.all.filter { !$0.me.on }.map { Self(name: $0.name.text, face: $0.face.some) } }
}

extension Wisp {
    /// Makes a group and says which it is.
    func makeGroup(_ name: String, picture: String? = nil) async -> JSON? {
        var made: JSON?
        _ = await attempt {
            try await Engine.call("friend", ["method": "create_party", "params": ["name": .string(name)]])
            @MainActor func newest() async throws -> JSON? {
                friends = try await Engine.call("friends")
                return friends.groupsIn.filter(\.leading.on).max { $0.created.double < $1.created.double }
            }
            made = try await newest()
            guard let picture, let one = made, friends["groups"].exists else { return }
            try await Engine.call("friend", ["method": "edit_party", "params": ["partyId": one.id, "name": one.name, "picture": .string(picture), "open": .flag(true)]])
            made = try await newest()
        }
        return made
    }
}

/// A new group, or the name and picture of one you lead.
struct GroupSheet: View {
    /// Which one is changed; a new one when there's none.
    var group: JSON = .null
    @State private var wisp = Wisp.shared
    @State private var name = ""
    @State private var picture: String?
    @State private var open = true
    @State private var busy = false
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let new = !group.exists
        SheetTitle(title: new ? "New group" : "Edit the group", sub: new ? "One chat for a few of you. You pick who's in it next." : nil)
        if new, !wisp.friends.roomForGroups {
            Small("Update Wisp on your computer first. The one it has now can only keep one group.", color: .cream)
        } else {
            Field(placeholder: "Name of the group", text: $name)
            Heading("Picture")
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 10), count: 3), spacing: 10) {
                choice(nil, "Everyone's faces") { Faces(members: faces) }
                ForEach(GroupFace.pictures, id: \.0) { one in choice(one.0, one.1) { Pic("g-\(one.0)").frame(width: 66, height: 66) } }
            }
            if !new { Switch(title: "Everyone can invite friends", sub: "Off: only you can.", on: open) { open = $0 }.padding(.top, 10) }
            Button(new ? "Make the group" : "Save") { save() }.buttonStyle(.shrine(.paper, wide: true)).disabled(busy || name.trimmingCharacters(in: .whitespaces).isEmpty).padding(.top, 16)
                .onAppear {
                    guard group.exists else { return }
                    name = group.name.text
                    picture = group.picture.some
                    open = group["open"].on
                }
        }
    }

    /// Who's in it, or friends who could be.
    private var faces: [Talk.Member] {
        let inside = Talk.Member.others(in: group)
        return inside.isEmpty ? wisp.friends.friends.all.prefix(3).map { Talk.Member(name: $0.name.text, face: $0.profile.face.some) } : inside
    }

    private func choice(_ id: String?, _ words: String, @ViewBuilder _ face: () -> some View) -> some View {
        let on = picture == id
        return Button { Feel.play(.tick); picture = id } label: {
            face().frame(maxWidth: .infinity, minHeight: 84)
                .background(on ? Color.amber.opacity(0.2) : Color.cream.opacity(0.05), in: .rect(cornerRadius: 8))
                .overlay { RoundedRectangle(cornerRadius: 8).strokeBorder(on ? Color.amber : .clear, lineWidth: 2) }
        }
        .buttonStyle(.plain)
        .accessibilityLabel(words)
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    private func save() {
        busy = true
        let called = String(name.trimmingCharacters(in: .whitespaces).prefix(32))
        Task {
            defer { busy = false }
            if group.exists {
                if await wisp.friend("edit_party", ["partyId": group.id, "name": .string(called), "picture": picture.map { .string($0) } ?? .null, "open": .flag(open)], done: "Saved") { dismiss() }
            } else if let made = await wisp.makeGroup(called, picture: picture) {
                dismiss()
                wisp.open(.chat("party:\(made.id.text)"))
                // This sheet has to be gone before the next one comes.
                try? await Task.sleep(for: .milliseconds(650))
                wisp.inviting = .group(made.id.text)
            }
        }
    }
}
