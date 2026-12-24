package app.wisp.phone

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp

// Asking friends over from the chat you're in, the links that invite someone who isn't a friend
// yet, and links in what people write.

/** Who's asked where: one friend to any of your places, or any friend to one of them. */
sealed interface Inviting {
    data class Friend(val code: String) : Inviting
    data class Group(val id: String) : Inviting
    data class Server(val id: ServerID) : Inviting
}

/**
 * Links in messages, and Wisp's own (`…/invite/#K7M2-9QXA-4F2P`, a server's with `WISP-` in front;
 * `wisp_core::invites` has the same ones).
 */
object Links {
    private const val PAGE = "https://wisp-site-ashen.vercel.app/invite/#"
    private val invite = Regex("""(?:https://wisp-site-ashen\.vercel\.app/invite/?#|wisp://invite/)((?:WISP-)?[0-9A-Z]{4}-[0-9A-Z]{4}-[0-9A-Z]{4})/?""", RegexOption.IGNORE_CASE)
    private val link = Regex("""(?:https?://|www\.|discord\.gg/)[^\s<>"'`]+|\bWISP(?:-[0-9A-Z]{4}){3}\b""", RegexOption.IGNORE_CASE)

    private const val TAG = "link"

    fun to(code: String) = PAGE + code

    /** The code in an invite link, or null when it isn't one. */
    fun code(text: String): String? = invite.matchEntire(text.trim())?.groupValues?.get(1)?.uppercase()

    /** A link as written, without the punctuation of the sentence around it. */
    private fun trimmed(link: String): String {
        var part = link
        while (part.isNotEmpty()) {
            val last = part.last()
            val spare = last in ".,!?;:*_~" || (last == ')' && part.count { it == ')' } > part.count { it == '(' }) || (last == ']' && part.count { it == ']' } > part.count { it == '[' })
            if (!spare) break
            part = part.dropLast(1)
        }
        return part
    }

    /** Where a link goes, or null for one that isn't what it looks like. */
    private fun address(link: String): String? {
        if (link.startsWith("wisp-", true)) return to(link.uppercase())
        val whole = if (link.startsWith("http", true)) link else "https://$link"
        // "https://youtube.com@somewhere.else" goes somewhere else: not a link here.
        val site = whole.substringAfter("://").takeWhile { it !in "/?#" }
        return whole.takeIf { '@' !in site && '\\' !in whole && '.' in site }
    }

    /** The site a link goes to, letters that only look alike shown as what they are. */
    private fun site(url: String) = url.substringAfter("://").takeWhile { it !in "/?#:" }.let { site -> runCatching { java.net.IDN.toASCII(site) }.getOrDefault(site) }.removePrefix("www.")

    /** A message with its links underlined, and each of them as (what it says, where it goes). */
    fun marked(text: String): AnnotatedString {
        if (link.find(text) == null) return AnnotatedString(text)
        return buildAnnotatedString {
            append(text)
            for (found in link.findAll(text)) {
                val part = trimmed(found.value)
                val end = found.range.first + part.length
                addStringAnnotation(TAG, address(part) ?: continue, found.range.first, end)
                addStyle(SpanStyle(textDecoration = TextDecoration.Underline), found.range.first, end)
            }
        }
    }

    /** The links of a message, as `marked` left them. */
    fun of(text: AnnotatedString) = text.getStringAnnotations(TAG, 0, text.length)

    /** Wisp's own invites open here. A stranger's link says where it goes first. */
    fun open(url: String, stranger: Boolean) {
        Feel.play(Cue.Tap)
        val code = code(url)
        when {
            code != null -> Wisp.invited = code
            stranger -> Wisp.question = Question("Open ${site(url)}?", "Someone on the server wrote this link: $url", "Open it", danger = false) { visitOutside(url) }
            else -> visitOutside(url)
        }
    }
}

// MARK: Asking friends over

/** From a chat: this friend to your places, or friends to the group or the server it belongs to. */
@Composable
fun ColumnScope.InviteSheet(to: Inviting) = when (to) {
    is Inviting.Server -> ServerInvites(to.id)
    is Inviting.Group -> GroupInvites(to.id)
    is Inviting.Friend -> {
        SheetTitle("Ask ${Wisp.friends["friends"].all.firstOrNull { it["code"].text == to.code }?.get("name")?.text ?: "them"} over", "They get it in your chat, and join from there.")
        AskOver(to.code)
    }
}

/** Your groups and your servers, to ask one friend to. */
@Composable
fun AskOver(code: String) {
    var asked by remember { mutableStateOf(setOf<String>()) }
    val name = Wisp.friends["friends"].all.firstOrNull { it["code"].text == code }?.get("name")?.text ?: "them"
    // Another computer's servers are asked to by who you are there.
    val mine = Wisp.everyServer.filter { Wisp.here(it.first) && (!Wisp.several || it.first.computer == Wisp.account["computer"].text) }
    @Composable fun row(title: String, sub: String?, key: String, face: @Composable () -> Unit, work: suspend () -> Boolean) {
        val done = key in asked
        Line(title, sub, if (done) Modifier else Modifier.row { asked = asked + key; go { if (!work()) asked = asked - key } }, lead = face) { Text(if (done) "Asked" else "Ask", style = fig(15, Bold, if (done) Ink.soft else Ink.amber)) }
    }
    @Composable fun icon(name: String) = Box(Modifier.width(44.dp), Alignment.Center) { Pic(name, Modifier.size(32.dp)) }
    Frame {
        if (Wisp.friends.roomForGroups) row("To a new group", "One chat for a few of you", "new", { icon("i-friends") }) {
            val me = Wisp.friends["profile"]["name"].text
            val made = Wisp.makeGroup((if (me.isEmpty()) "$name's group" else "$me and $name").take(32))
            // It's in the list below from now on, and they've been asked to it.
            if (made != null) asked = asked + made["id"].text
            made != null && Wisp.friend("invite_to_party", json("code" to code, "partyId" to made["id"]), "Asked $name")
        }
        Wisp.friends.groupsIn.forEach { group ->
            val title = group["name"].some ?: "Your group"
            val why = if (code in group["members"].texts) "They're in it" else group.closedBecause
            key(group["id"].text) {
                if (why != null) Line(title, why, lead = { GroupFace(group) }) {}
                else row("To $title", null, group["id"].text, { GroupFace(group) }) { Wisp.friend("invite_to_party", json("code" to code, "partyId" to group["id"]), "Asked $name") }
            }
        }
        mine.forEach { (id, server) -> row("To ${server["name"].text}", if (code in server["invited"].texts) "Asked before" else null, id.key, { icon("i-server") }) { Wisp.act(id, "invite_to_server", json("code" to code), "Asked $name") } }
    }
}

/** Friends, to bring into the group. */
@Composable
private fun ColumnScope.GroupInvites(id: String) {
    val group = Wisp.friends.group("party:$id")
    val why = group.closedBecause
    SheetTitle("Invite to ${group["name"].some ?: "your group"}", if (why == null) "They get it in your chat with them." else null)
    if (why != null) return Small(if (group["leading"].on || group["open"].on) "$why." else "$why. Ask them to bring your friend.", color = Ink.cream)
    PickFriends(Wisp.friends["friends"].all, { if (it["code"].text in group["members"].texts) "In the group" else null }) { Wisp.friend("invite_to_party", json("code" to it["code"].text, "partyId" to id)) }
    Wisp.friends["friendCode"].some?.let {
        Copy("Not a friend yet? Send your link", Links.to(it), Modifier.padding(top = 10.dp))
        Small("It adds you as a friend. Then you can ask them in.")
    }
}

/** Asking friends to a server, or giving anyone the way in. */
@Composable
fun ColumnScope.ServerInvites(id: ServerID) {
    val server = Wisp.server(id)
    val friends by produceState(listOf<JSON>(), id) { value = Wisp.friendsFor(id) }
    SheetTitle("Invite to ${server["name"].text}")
    server["code"].some?.let { Copy("Invite link, for anyone", Links.to(it)) }
    server["address"].some?.let { Copy("Address, for people without Wisp", it) }
    server["code"].some?.let { Copy("Wisp code", it) }
    if (id.computer == Here.ID) {
        server["lanAddress"].some?.let { Copy("On your Wi-Fi", it) }
        return Small(if (server["address"].some == null) "Only people on your Wi-Fi can join until it has an address. Ways in has what's needed." else "Send it to anyone with Minecraft on a computer. Put them on the list first, under Players.")
    }
    val who = Wisp.accounts.firstOrNull { it["computer"].text == id.computer }
    if (friends.isEmpty()) Small("Friends you add show here, to ask over with one press.")
    else if (Wisp.several && who != null) Small("Asked by ${Wisp.accountName(who)}, who you are on ${Wisp.computer(id.computer)?.name ?: "that computer"}.")
    PickFriends(friends, { friend -> val code = friend["code"].text; if (code in server["friendsIn"].texts) "On it now" else if (code in server["invited"].texts) "" else null }) { Wisp.act(id, "invite_to_server", json("code" to it["code"].text)) }
}

/** A list of friends with a button each, and a box to find one when there are many. `inside`: why
 *  this one needs no asking, or empty for someone asked before. */
@Composable
private fun PickFriends(friends: List<JSON>, inside: (JSON) -> String?, ask: suspend (JSON) -> Boolean) {
    var name by remember { mutableStateOf("") }
    var asked by remember { mutableStateOf(setOf<String>()) }
    val all = friends.sortedWith(compareBy({ Presence.rank(it) }, { it["name"].text.lowercase() }))
    if (all.size > 8) Field("Find a friend", name, { name = it }, Modifier.fillMaxWidth().padding(vertical = 8.dp))
    all.filter { name.isBlank() || it["name"].text.contains(name.trim(), true) || it["profile"]["name"].text.contains(name.trim(), true) }.forEach { friend ->
        val code = friend["code"].text
        val already = inside(friend)
        val done = code in asked
        val face = @Composable { Face(friend["name"].text, friend["profile"]["face"].some) }
        if (!already.isNullOrEmpty()) Line(friend["name"].text, already, lead = { face() }) {}
        else Offer(friend["name"].text, if (already == "") "Asked before" else Presence.words(friend), if (done) "Asked" else "Invite", enabled = !done, lead = { face() }) {
            asked = asked + code
            go { if (!ask(friend)) asked = asked - code }
        }
    }
}

// MARK: Opening an invite

/** An invite link someone sent: who it's from, or which server it's for. Nothing is sent or joined
 *  until you press the button. */
@Composable
fun ColumnScope.Invited(code: String) = when {
    code.startsWith("WISP-") -> InvitedToServer(code)
    Wisp.friends["enabled"].on -> AddFriend(code)
    !Wisp.friends.exists -> Waiting()
    else -> {
        SheetTitle("Someone wants to be friends", "Friends is off. Turn it on in Wisp on your computer, or add your gamertag here, then open the link again.")
        Press("Add your gamertag", modifier = Modifier.fillMaxWidth()) { Wisp.invited = null; Wisp.naming = true }
    }
}

@Composable
private fun ColumnScope.InvitedToServer(code: String) {
    var answer by remember(code) { mutableStateOf<JSON?>(null) }
    var problem by remember(code) { mutableStateOf<String?>(null) }
    LaunchedEffect(code) { try { answer = Engine.call("server_invite", json("code" to code)) } catch (said: Said) { problem = said.message } }
    val server = answer?.get("server") ?: JSON.Null
    if (answer == null && problem == null) return Waiting()
    if (!server.exists) return SheetTitle("No server here", problem ?: "No server has $code any more. Ask whoever sent it to start the server.")
    val players = server["players"].int
    val playing = if (server["online"].on) (if (players == 0) "It's on, nobody playing." else "$players of ${server["maxPlayers"].int} playing now.") else if (server["starting"].on) "It's waking up." else "It isn't running right now."
    SheetTitle("Join ${server["name"].text}", "${Doing.loader(server["software"].some ?: server["loader"].text)} ${server["gameVersion"].text}. $playing")
    val address = server["phones"].some
    if (address != null) {
        Press("Play on this phone", modifier = Modifier.fillMaxWidth(), enabled = server["online"].on) { Wisp.invited = null; FriendDoor("", server).join() }
        Frame(Modifier.padding(top = 14.dp)) { Copy("Or type it in Minecraft", address) }
        Small("If Minecraft says you aren't on the list, ask whoever sent this to add your gamertag.")
    } else {
        Small("Phones can't join this one. Open the link on a computer with Wisp, and it brings the server's mods along.", color = Ink.cream)
        Frame(Modifier.padding(top = 14.dp)) { Copy("The link, for your computer", Links.to(code)) }
    }
}
