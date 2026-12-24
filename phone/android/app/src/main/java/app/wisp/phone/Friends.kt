package app.wisp.phone

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.onLongClick
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import java.util.Date
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

/** Any conversation: with a friend, a group, or a server's chat. */
class Talk(
    val id: String, val kind: Kind, val name: String, val face: String?, val sub: String, val unread: Int, val at: Date?, val lit: Boolean,
    /** Who's in a group, without you. */
    val members: List<Member> = emptyList(),
    /** A group's own picture, by name. */
    val picture: String? = null,
) {
    enum class Kind { Friend, Group, Server }
    class Member(val name: String, val face: String?)

    companion object {
        fun list(friends: JSON): List<Talk> {
            val last = friends["conversations"].all.associateBy { it["conversation"].text }
            val me = friends["code"].text
            fun words(message: JSON, who: String?): String? {
                if (!message.exists) return null
                if (message["kind"]["type"].text == "notice") return message["text"].text
                val mine = message["from"].text == me || message["from"].text == "me"
                if (message["action"].on) return "${if (mine) "You" else who ?: "Someone"} ${message["text"].text}"
                return ((if (mine) "You: " else who?.let { "$it: " }.orEmpty()) + message["text"].text).ifEmpty { null }
            }
            val all = ArrayList<Talk>()
            for (chat in friends["serverChats"].all) {
                val message = chat["last"]
                val from = message["from"].text
                val on = chat["state"].text == "running"
                val inside = maxOf(chat["players"].all.size, chat["online"].int)
                // How it is, over what was said last.
                val state = if (!on) "Asleep" else if (inside == 0) "Nobody in the game" else "$inside in the game"
                all += Talk(chat["conversation"].text, Kind.Server, chat["name"].text, null, listOfNotNull(state, words(message, if (from.startsWith("mc:")) from.drop(3).removePrefix(".") else null)).joinToString("\n"), if (chat["muted"].on) 0 else chat["unread"].int, message["at"].date, on)
            }
            for (group in friends.groupsIn) {
                val chat = friends.chatOf(group)
                val message = chat["last"]
                val from = if (message["kind"]["type"].text == "notice") null else group["membersShown"].all.firstOrNull { it["code"] == message["from"] }?.get("name")?.text
                val people = group["members"].all.size
                all += Talk("party:${group["id"].text}", Kind.Group, group["name"].some ?: "Your group", null, words(message, from) ?: if (people == 1) "Just you so far" else "$people people", chat["unread"].int, message["at"].date ?: group["created"].date, true, group.others, group["picture"].some)
            }
            for (friend in friends["friends"].all) {
                val id = "friend:${friend["code"].text}"
                val message = last[id]?.get("last") ?: continue
                if (message.exists) all += Talk(id, Kind.Friend, friend["name"].text, friend["profile"]["face"].some, words(message, null).orEmpty(), if (friend["muted"].on) 0 else last[id]!!["unread"].int, message["at"].date, friend["status"]["state"].text != "offline")
            }
            return all.sortedByDescending { it.at?.time ?: 0 }
        }
    }
}

@Composable
fun TalkRow(talk: Talk) {
    val route = Route.Chat(talk.id)
    Line(talk.name, talk.sub, Modifier.opens(route).row { Wisp.open(route) }, lead = {
        when (talk.kind) {
            Talk.Kind.Server -> Box(Modifier.width(44.dp), Alignment.Center) { Lantern(talk.lit) }
            Talk.Kind.Group -> GroupFace(talk.picture, talk.members)
            Talk.Kind.Friend -> Face(talk.name, talk.face)
        }
    }) {
        Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(ago(talk.at), style = fig(13, color = Ink.soft))
            Seal(talk.unread)
        }
    }
}

/** The faces of a few people, close together: that's a group. */
@Composable
fun Faces(members: List<Talk.Member>) = Box(Modifier.size(44.dp, 48.dp), Alignment.Center) {
    val few = members.take(3)
    val spots = when (few.size) {
        1 -> listOf(0 to 0)
        2 -> listOf(-9 to -7, 9 to 7)
        else -> listOf(0 to -10, -11 to 9, 11 to 9)
    }
    if (few.isEmpty()) Pic("g-pair", 44.dp)
    few.forEachIndexed { at, one -> Face(one.name, one.face, if (few.size == 1) 38.dp else 27.dp, Modifier.offset(spots[at].first.dp, spots[at].second.dp)) }
}

private val JSON.isOn get() = this["status"]["state"].text.let { it.isNotEmpty() && it != "offline" }

@Composable
fun Friends() {
    var naming by remember { mutableStateOf(false) }
    var writing by remember { mutableStateOf(false) }
    val friends = Wisp.friends
    val calm = LocalCalm.current
    TabPage(Tab.Friends, if (Wisp.chatting) "Chats" else "Friends", 62.dp) {
        Top("Friends", true) {
            if (friends["enabled"].on && !Wisp.chatting) Press("Add friend", Kind.Wood, small = true) { Wisp.adding = true }
            WhoButton(Modifier.padding(start = 6.dp))
        }
        Column(Modifier.padding(horizontal = 18.dp)) {
            if (!Wisp.linked && !Wisp.own.exists) {
                Empty("g-pair", "Who are you?", "Go by your gamertag, or link your computer to have the friends you have there.")
                Press("Use my gamertag", modifier = Modifier.padding(top = 12.dp).fillMaxWidth()) { Wisp.naming = true }
                Press("Link my computer", Kind.Wood, Modifier.padding(top = 10.dp).fillMaxWidth()) { Wisp.linking = true }
                return@Column
            }
            if (!friends.exists) return@Column Waiting()
            if (!friends["enabled"].on) return@Column Empty("g-pair", "Friends is off", "Turn it on in Wisp on ${if (Wisp.several) Wisp.computer(Wisp.account["computer"].text)?.name ?: "your computer" else "your computer"}, under Friends. It shows here by itself.")
            Sides()
            AnimatedContent(Wisp.chatting, transitionSpec = {
                val way = if (targetState) 1 else -1
                if (calm) fadeIn() togetherWith fadeOut() else (slideInHorizontally(spring(dampingRatio = 0.86f, stiffness = 420f)) { way * it / 9 } + fadeIn(tween(180, 50))) togetherWith (slideOutHorizontally(tween(160)) { -way * it / 9 } + fadeOut(tween(110))) using SizeTransform(clip = false)
            }, label = "side") { chats ->
                Column(Modifier.fillMaxWidth()) { if (chats) Chats({ writing = true }) { naming = true } else People { Wisp.adding = true } }
            }
        }
    }
    ClothSheet(Wisp.adding, { Wisp.adding = false }) { AddFriend() }
    ClothSheet(writing, { writing = false }) { WriteTo { writing = false } }
    ClothSheet(naming, { naming = false }) { GroupSheet { naming = false } }
}

/** The page's two sides: who your friends are, and what's being said. */
@Composable
private fun Sides() = Row(Modifier.fillMaxWidth().padding(top = 14.dp), Arrangement.spacedBy(8.dp)) {
    @Composable fun plate(name: String, chats: Boolean, count: Int) {
        val on = Wisp.chatting == chats
        Box(Modifier.weight(1f)) {
            Press(name, if (on) Kind.Paper else Kind.Wood, Modifier.fillMaxWidth().semantics { selected = on }, small = true) { if (!on) { Feel.play(Cue.Tick); Wisp.chatting = chats } }
            // What's on this side is on screen already.
            Seal(if (on) 0 else count, Modifier.align(Alignment.TopEnd).offset(3.dp, (-8).dp))
        }
    }
    plate("Friends", false, Wisp.waiting)
    plate("Chats", true, Wisp.unreadChats)
}

// MARK: Friends, by what they're doing

private fun ordered(friends: List<JSON>) = friends.sortedWith(compareBy({ Presence.rank(it) }, { it["name"].text.lowercase() }))

@Composable
private fun ColumnScope.People(add: () -> Unit) {
    var everyone by remember { mutableStateOf(false) }
    val friends = Wisp.friends
    val all = ordered(friends["friends"].all)
    val (dear, rest) = all.partition { it["favorite"].on }
    @Composable fun section(name: String, who: List<JSON>) {
        if (who.isEmpty()) return
        Heading(name)
        Frame { who.forEach { key(it["code"].text) { FriendRow(it) } } }
    }
    Waiters()
    if (all.isEmpty()) {
        Empty("g-wave", "Nobody yet", "Add a friend with their code, their Minecraft name or their gamertag.")
        Press("Add a friend", modifier = Modifier.padding(top = 12.dp).fillMaxWidth(), press = add)
    }
    section("Favourites", dear)
    section("Playing", rest.filter { it["status"]["state"].text == "playing" })
    section("On Wisp", rest.filter { it["status"]["state"].text == "online" })
    // Who was here last comes first.
    val away = rest.filter { !it.isOn }.sortedByDescending { it["lastSeen"].date?.time ?: 0 }
    if (away.isNotEmpty()) {
        Heading("Not here")
        Frame {
            (if (everyone) gradually(away) else away.take(if (away.size <= 8) 8 else 6)).forEach { key(it["code"].text) { FriendRow(it) } }
            if (!everyone && away.size > 8) More(away.size) { everyone = true }
        }
    }
    if (friends["outgoing"].all.isNotEmpty()) {
        Heading("Waiting for an answer")
        Frame { friends["outgoing"].all.forEach { one -> Line(one["profile"]["name"].some ?: "A player", "Asked ${agoSaid(one["at"].date)}", lead = { Face(one["profile"]["name"].text, one["profile"]["face"].some, 36.dp) }) } }
    }
}

/** A friend: the row is them, the plate at its end goes straight to your chat. */
@Composable
private fun FriendRow(friend: JSON) {
    val route = Route.Friend(friend["code"].text)
    val name = friend["name"].text
    val unread = if (friend["muted"].on) 0 else friend["unread"].int
    Row(verticalAlignment = Alignment.CenterVertically) {
        Line(name, Presence.words(friend), Modifier.weight(1f).opens(route).row { Wisp.open(route) }, lead = { Face(name, friend["profile"]["face"].some, modifier = Modifier.alpha(if (friend.isOn) 1f else 0.55f)) })
        Box(Modifier.padding(end = 9.dp)) {
            Press("Chat", if (unread > 0) Kind.Paper else Kind.Wood, Modifier.semantics { contentDescription = "Chat with $name" }, small = true) { Wisp.open(Route.Chat("friend:${route.code}")) }
            Seal(unread, Modifier.align(Alignment.TopEnd).offset(7.dp, (-8).dp))
        }
    }
}

@Composable
private fun More(count: Int, open: () -> Unit) = Box(Modifier.fillMaxWidth().row(press = open).heightIn(min = 50.dp), Alignment.Center) { Text("Show all $count", style = fig(15.5, Bold, Ink.amber)) }

// MARK: Chats, by who reads them

@Composable
private fun ColumnScope.Chats(write: () -> Unit, start: () -> Unit) {
    var all by remember { mutableStateOf(false) }
    val talks = Talk.list(Wisp.friends).groupBy { it.kind }
    val friends = talks[Talk.Kind.Friend].orEmpty()
    val groups = talks[Talk.Kind.Group].orEmpty()
    val servers = talks[Talk.Kind.Server].orEmpty()
    // A heading that says how much is new under it.
    @Composable fun head(text: String, under: List<Talk>) = Row(horizontalArrangement = Arrangement.spacedBy(9.dp), verticalAlignment = Alignment.CenterVertically) {
        Heading(text)
        Seal(under.sumOf { it.unread }, Modifier.padding(top = 17.dp))
    }
    Row(Modifier.fillMaxWidth().padding(top = 20.dp), Arrangement.spacedBy(8.dp)) {
        Press("Write to a friend", Kind.Wood, Modifier.weight(1f), small = true, press = write)
        Press("New group", Kind.Wood, Modifier.weight(1f), small = true, icon = "i-plus", press = start)
    }
    head("With friends", friends)
    Frame {
        if (friends.isEmpty()) Line("Write to someone", "Only the two of you read it", Modifier.row(press = write), lead = { Pic("g-wave", 44.dp) }) { Chevron() }
        friends.take(if (all) friends.size else if (friends.size <= 6) 6 else 5).forEach { key(it.id) { TalkRow(it) } }
        if (!all && friends.size > 6) More(friends.size) { all = true }
    }
    head("Groups", groups)
    Frame {
        if (groups.isEmpty()) Line("Make a group", "One chat for a few friends", Modifier.row(press = start), lead = { Pic("g-pair", 44.dp) }) { Chevron() }
        groups.forEach { key(it.id) { TalkRow(it) } }
    }
    if (servers.isNotEmpty()) {
        head("Server chats", servers)
        Frame { servers.forEach { key(it.id) { TalkRow(it) } } }
        Small("Everyone on the server reads these, in the game too.")
    }
}

/** Picking who to write to. */
@Composable
private fun ColumnScope.WriteTo(done: () -> Unit) {
    var name by remember { mutableStateOf("") }
    val all = ordered(Wisp.friends["friends"].all)
    val found = all.filter { it["name"].text.contains(name.trim(), true) || it["profile"]["name"].text.contains(name.trim(), true) }
    SheetTitle("Write to")
    if (all.isEmpty()) Empty("g-wave", "Nobody yet", "Add a friend first, on the Friends side.")
    if (all.size > 8) Field("Find a friend", name, { name = it }, Modifier.padding(bottom = 10.dp))
    if (found.isNotEmpty()) Frame {
        found.forEach { friend ->
            val code = friend["code"].text
            key(code) { Line(friend["name"].text, Presence.words(friend), Modifier.row { done(); Wisp.open(Route.Chat("friend:$code")) }, lead = { Face(friend["name"].text, friend["profile"]["face"].some, modifier = Modifier.alpha(if (friend.isOn) 1f else 0.55f)) }) { Chevron() } }
        }
    }
}

/** `link`: theirs, from an invite link, looked up at once. */
@Composable
fun ColumnScope.AddFriend(link: String? = null) {
    var text by remember { mutableStateOf("") }
    var found by remember { mutableStateOf(listOf<JSON>()) }
    var looking by remember { mutableStateOf(false) }
    // Why nobody was found, said here: a sign would be behind this window.
    var problem by remember { mutableStateOf<String?>(null) }
    var asked by remember { mutableStateOf(setOf<String>()) }
    fun look() {
        var said = text.trim()
        if (said.isEmpty()) return
        // A pasted invite link is as good as its code.
        Links.code(said)?.let {
            if (it.startsWith("WISP-")) { Wisp.adding = false; Wisp.invited = it; return }
            said = it
        }
        val looked = said
        looking = true
        problem = null
        found = emptyList()
        go {
            // Codes have dashes or are long; names are at most 20 letters.
            val code = "-" in looked || looked.length > 20
            try {
                val answer = Engine.call("friend", json("method" to if (code) "look_up_friend" else "find_friends_by_name", "params" to json((if (code) "code" else "name") to looked)))
                found = if (code) listOf(answer) else answer.all
                if (found.isEmpty()) problem = "Nobody by that name on Wisp. Ask for their friend code."
            } catch (said: Said) { problem = said.message }
            looking = false
        }
    }
    LaunchedEffect(link) { if (link != null) { text = link; look() } }
    if (link != null) SheetTitle("Someone wants to be friends", if (problem == null) "This link is from the player below. Once they accept, you can chat and join each other's servers." else null)
    else SheetTitle("Add a friend")
    if (link == null) Wisp.friends["friendCode"].some?.let {
        Copy("Your friend code", it)
        Copy("Your link, to send to a friend", Links.to(it), Modifier.padding(bottom = 8.dp))
    }
    if (link == null) Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        Field("Code, name or gamertag", text, { text = it }, Modifier.weight(1f), done = ::look)
        Press("Find", small = true, enabled = text.isNotBlank() && !looking) { look() }
    }
    if (looking) Waiting()
    problem?.let {
        Small(it, color = Ink.emberSoft)
        if (link != null) Press("Try again", modifier = Modifier.padding(top = 12.dp).fillMaxWidth()) { look() }
    }
    found.forEach { one ->
        val id = one["key"].text
        val state = one["already"].text
        Offer(one["name"].some ?: one["minecraft"].some ?: "A player", one["friendCode"].text, if (state == "friend") "Friends" else if (state == "me") "That's you" else if (id in asked || state == "asked") "Asked" else "Add", enabled = id !in asked && state !in listOf("friend", "me", "asked", "blocked"), lead = { Face(one["name"].text, one["face"].some) }) {
            go { if (Wisp.friend("add_friend", json("code" to (one["friendCode"].some ?: id), "note" to null), "Asked")) asked = asked + id }
        }
    }
}

@Composable
fun FriendPage(code: String) {
    var naming by remember { mutableStateOf(false) }
    var nickname by remember { mutableStateOf("") }
    val friend = Wisp.friends["friends"].all.firstOrNull { it["code"].text == code } ?: JSON.Null
    val name = friend["name"].text
    val chat = Route.Chat("friend:$code")
    fun ask(word: String, method: String, text: String) {
        Wisp.question = Question("$word $name?", text, word, "Keep them") { go { if (Wisp.friend(method, json("code" to code))) Wisp.back() } }
    }
    Page(name, if (friend["nickname"].some == null) null else friend["profile"]["name"].text) {
        Row(Modifier.padding(top = 14.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
            Face(name, friend["profile"]["face"].some, 78.dp)
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(Presence.words(friend), style = fig(17))
                Row(horizontalArrangement = Arrangement.spacedBy(7.dp), verticalAlignment = Alignment.CenterVertically) {
                    Lantern(friend.isOn, 16.dp)
                    Text(if (friend.isOn) "Here now" else "Not here", style = fig(14.5, color = Ink.soft))
                }
            }
        }
        Press("Message", modifier = Modifier.padding(top = 18.dp).fillMaxWidth().opens(chat)) { Wisp.open(chat) }
        if (friend["hosting"].all.isNotEmpty()) {
            Heading("Hosting")
            Frame { friend["hosting"].all.forEach { FriendServerRow(FriendDoor(name, it), says = false) } }
        }
        Heading("Ask over")
        AskOver(code)
        Heading("Between you")
        Frame {
            Switch("Favourite", "Always at the top.", friend["favorite"].on) { on -> go { Wisp.friend("set_friend_favorite", json("code" to code, "favorite" to on)) } }
            Switch("Quiet", "Messages come without a sign.", friend["muted"].on) { on -> go { Wisp.friend("set_friend_muted", json("code" to code, "muted" to on)) } }
            Line("Nickname", friend["nickname"].some ?: "Only you see it", Modifier.row { nickname = friend["nickname"].text; naming = true }) { Chevron() }
        }
        Row(Modifier.padding(top = 26.dp), Arrangement.spacedBy(10.dp)) {
            Press("Remove", Kind.Danger, Modifier.weight(1f)) { ask("Remove", "remove_friend", "You won't see each other any more. You can add them again.") }
            Press("Block", Kind.Danger, Modifier.weight(1f)) { ask("Block", "block_friend", "They can't ask or write to you again. Unblock them ${if (Wisp.isOwn) "on the You page" else "in Wisp on your computer"}.") }
        }
        Press("Report $name", Kind.Wood, Modifier.padding(top = 10.dp).fillMaxWidth()) { Wisp.reporting = Reported(name, code, friend["friendCode"].text) }
    }
    ClothSheet(naming, { naming = false }) {
        SheetTitle("Nickname")
        Field(friend["profile"]["name"].text.ifEmpty { "Nickname" }, nickname, { nickname = it })
        Press("Save", modifier = Modifier.padding(top = 14.dp).fillMaxWidth()) { naming = false; go { Wisp.friend("set_friend_nickname", json("code" to code, "nickname" to nickname.trim().ifEmpty { null })) } }
    }
}

// MARK: Chat

private class Person(val id: String, val name: String, val face: String?, val on: Boolean)
private class Who(val name: String, val face: String? = null, val game: Boolean = false)

private fun who(from: String): Who {
    if (from.startsWith("mc:")) return Who(from.drop(3).removePrefix("."), null, true)
    Wisp.friends.groupsIn.firstNotNullOfOrNull { group -> group["membersShown"].all.firstOrNull { it["code"].text == from } }?.let { return Who(it["name"].text, it["face"].some) }
    Wisp.friends["friends"].all.firstOrNull { it["code"].text == from }?.let { return Who(it["name"].text, it["profile"]["face"].some) }
    return Who("Someone")
}

private fun mine(message: JSON) = message["from"].text.let { it == "me" || it == Wisp.friends["code"].text }

private fun newDay(before: JSON, message: JSON): Boolean {
    val now = message["at"].date ?: return false
    return before["at"].date?.let { !sameDay(it, now) } ?: true
}

/** The shrine's top, a rope of lanterns that show who's on, paper for what you say. */
@Composable
fun Chat(conversation: String) {
    val isServer = conversation.startsWith("server:")
    val isGroup = conversation.startsWith("party:")
    val friends = Wisp.friends
    val server = if (isServer) friends["serverChats"].all.firstOrNull { it["conversation"].text == conversation } ?: JSON.Null else JSON.Null
    val friend = if (isServer || isGroup) JSON.Null else friends["friends"].all.firstOrNull { "friend:${it["code"].text}" == conversation } ?: JSON.Null
    val group = if (isGroup) friends.group(conversation) else JSON.Null
    val title = if (isServer) server["name"].text else if (isGroup) group["name"].some ?: "Your group" else friend["name"].text
    val people = when {
        isServer -> server["players"].texts.map { Person(it, it.removePrefix("."), null, true) }
        isGroup -> group["membersShown"].all.filter { !it["me"].on }.map { Person(it["code"].text, it["name"].text, it["face"].some, it.isOn) }
        else -> emptyList()
    }
    val running = server["state"].text == "running"
    val here = when {
        isServer -> maxOf(people.size, server["online"].int).let { inside -> if (!running) "The server is asleep" else if (inside == 0) "Nobody in the game" else "$inside in the game right now" }
        isGroup -> if (!group.exists) "You aren't in it anymore" else if (people.isEmpty()) "Just you so far" else "${people.size + 1} people"
        else -> Presence.words(friend)
    }
    var messages by remember { mutableStateOf<List<JSON>?>(null) }
    var text by remember { mutableStateOf("") }
    var replying by remember { mutableStateOf<JSON?>(null) }
    var about by remember { mutableStateOf<String?>(null) }
    var editing by remember { mutableStateOf(false) }
    val scroll = rememberLazyListState()

    suspend fun read() {
        try {
            val was = messages?.lastOrNull()?.get("id")?.text
            val now = Engine.call("chat", json("conversation" to conversation)).all
            val last = now.lastOrNull()
            if (messages != null && last != null && last["id"].text != was && !mine(last)) Feel.play(Cue.Chime, 0.7f)
            messages = now
        } catch (said: Said) {
            if (messages == null) messages = emptyList()
            Wisp.say(said.message.orEmpty(), bad = true)
        }
    }
    LaunchedEffect(Wisp.said[conversation] ?: 0) { read() }
    LaunchedEffect(text) { if (text.isNotEmpty()) Wisp.quiet { Engine.call("typing", json("conversation" to conversation)) } }
    DisposableEffect(conversation) {
        if (conversation !in Wisp.said) Wisp.said[conversation] = 0
        go { Wisp.quiet { Engine.call("looking", json("conversation" to conversation)) } }
        onDispose {
            go { Wisp.quiet { Engine.call("looking", json("conversation" to null)) } }
            Wisp.readFriends()
        }
    }
    // The newest stays in view, unless you're reading further up.
    val newest = messages?.lastOrNull()
    LaunchedEffect(newest?.get("id")?.text) { if (newest != null && (mine(newest) || scroll.firstVisibleItemIndex < 3)) scroll.animateScrollToItem(0) }

    fun say() {
        val said = text.trim()
        if (said.isEmpty()) return
        val to = replying?.get("id")?.text
        text = ""
        replying = null
        Feel.play(Cue.Send)
        go { if (!Wisp.attempt { messages = Engine.call("say", json("conversation" to conversation, "text" to said, "replyTo" to to)).all }) text = said }
    }

    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val list = messages.orEmpty()
    val writing = Wisp.typing[conversation]
    Column(Modifier.fillMaxSize().inked().navigationBarsPadding().imePadding()) {
        Box(Modifier.weight(1f)) {
            LazyColumn(Modifier.fillMaxSize(), scroll, PaddingValues(start = 14.dp, end = 14.dp, top = top + if (people.isEmpty()) 74.dp else 142.dp, bottom = 40.dp), reverseLayout = true) {
                if (writing != null) item("writing") { Writing(writing, friend["profile"]["face"].some, Modifier.animateItem()) }
                items(list.size, { list[list.size - 1 - it]["id"].text }) { back ->
                    val at = list.size - 1 - back
                    val message = list[at]
                    val before = list.getOrNull(at - 1) ?: JSON.Null
                    Column(Modifier.animateItem(tween(200), if (LocalCalm.current) snap() else spring(0.8f, 480f))) {
                        if (newDay(before, message)) Note(message["at"].date?.let { if (sameDay(it, Date())) "Today" else written(it, "EEEE d MMMM") }.orEmpty())
                        Bubble(message, before, isServer || isGroup, isServer, message["replyTo"].some?.let { to -> list.firstOrNull { it["id"].text == to } }) { close ->
                            if (message["delivery"].text == "failed" || message["problem"].some != null) Item("Try again") { close(); go { if (Wisp.friend("retry_chat", json("conversation" to conversation, "id" to message["id"]))) read() } }
                            if (!isServer) Item("Reply") { close(); replying = message }
                            Item("Copy") { close(); copy(message["text"].text) }
                            if (!mine(message)) Item("Report") {
                                close()
                                val from = message["from"].text
                                val inFriends = !from.startsWith("mc:")
                                Wisp.reporting = Reported(who(from).name, if (inFriends) from else "", friends["friends"].all.firstOrNull { it["code"].text == from }?.get("friendCode")?.text.orEmpty(), if (isServer) title else "", message["text"].text, message["at"])
                            }
                            Item("Delete for you", danger = true) { close(); go { if (Wisp.friend("delete_chat_message", json("conversation" to conversation, "id" to message["id"]))) messages = messages?.filter { it["id"] != message["id"] } } }
                        }
                    }
                }
            }
            if (messages == null) Waiting(Modifier.align(Alignment.Center)) else if (list.isEmpty()) Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally) {
                Pic("g-map", 120.dp)
                Text(if (!isServer || server["canSend"].on) "Say something first" else "Nothing to read here yet", style = fig(16, color = Ink.soft))
            }
            // Who can be asked over from here: this friend, or friends into the group or a server of yours.
            val asks = when {
                isGroup -> if (group.exists) Inviting.Group(group["id"].text) else null
                isServer -> if (server["kind"].text == "own") Wisp.everyServer.firstOrNull { it.first.id == server["serverId"].text }?.let { Inviting.Server(it.first) } else null
                else -> if (friend.exists) Inviting.Friend(friend["code"].text) else null
            }
            ChatTop(title, here, !isServer || running, people, asks, { about = it }) { close -> ChatMenu(conversation, title, server, friend, group, { editing = true }, close) }
            // The ghost looks over the edge, and ducks while you write.
            if (!isServer || server["canSend"].on) {
                val duck by animateDpAsState(if (text.isEmpty()) 0.dp else 30.dp, if (LocalCalm.current) snap() else bouncy(300f, 0.75f), label = "duck")
                Box(Modifier.align(Alignment.BottomEnd).padding(end = 76.dp).size(62.dp, 40.dp).clipToBounds(), Alignment.TopCenter) { Pic("g-map", 62.dp, Modifier.wrapContentHeight(Alignment.Top, unbounded = true).offset { IntOffset(0, duck.roundToPx()) }) }
            }
        }
        Column(Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, bottom = 8.dp)) {
            replying?.let { to ->
                Row(Modifier.padding(start = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text("Replying to ${if (mine(to)) "yourself" else who(to["from"].text).name}: ${to["text"].text}", Modifier.weight(1f), style = fig(13.5, color = Ink.soft), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    IconPress("i-close", "Don't reply", 14.dp) { replying = null }
                }
            }
            if (!isServer || server["canSend"].on) WriteBar(if (isServer) "Message everyone on it" else "Message", text, { text = it }, multiline = true, send = ::say)
            else if (running && server["proof"].exists) {
                val host = friends["friends"].all.firstOrNull { it["code"].text == server["host"].text } ?: JSON.Null
                val door = host["hosting"].all.firstOrNull { it["id"].text == server["serverId"].text }?.let { FriendDoor(host["name"].text, it) }?.takeIf { it.address != null }
                SayNumber(server["proof"].text, server["hostName"].some ?: "the host", door?.let { it::join })
            } else Text(server["why"].some ?: "You can read here, but not write.", Modifier.fillMaxWidth().padding(vertical = 14.dp), style = fig(14.5, color = Ink.soft), textAlign = TextAlign.Center)
        }
    }
    ClothSheet(editing, { editing = false }) { GroupSheet(group) { editing = false } }
    ClothSheet(about, { about = null }) { key ->
        val one = server["serverId"].some?.let { id -> Wisp.everyServer.firstOrNull { it.first.id == id } }
        if (isServer && one != null) PlayerSheet(one.first, key) { about = null } else {
            val person = people.firstOrNull { it.id == key }
            Row(Modifier.padding(bottom = 10.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) { Face(person?.name ?: key, person?.face, 58.dp); Text(person?.name ?: key, style = pix(25)) }
            if (friends["friends"].all.any { it["code"].text == key }) Press("Open their page", modifier = Modifier.fillMaxWidth()) { about = null; Wisp.open(Route.Friend(key)) }
            else Small(if (isServer) "In the game right now." else "In this group.")
            if (group["leading"].on && friends["groups"].exists) Press("Take them out of the group", Kind.Wood, Modifier.padding(top = 10.dp).fillMaxWidth()) {
                about = null
                Wisp.question = Question("Take ${person?.name ?: "them"} out?", "They stop getting its messages. They can be asked in again later.", "Take out") { go { Wisp.friend("put_out_of_party", json("partyId" to group["id"], "code" to key)) } }
            }
        }
    }
}

@Composable
private fun ColumnScope.ChatMenu(conversation: String, title: String, server: JSON, friend: JSON, group: JSON, edit: () -> Unit, close: () -> Unit) {
    fun through(method: String, params: JSON) { close(); go { Wisp.friend(method, params) } }
    when {
        server.exists -> {
            val muted = server["muted"].on
            val shared = server["shared"].on
            Item(if (muted) "Show signs again" else "Quiet") { through("set_server_chat_muted", json("conversation" to conversation, "muted" to !muted)) }
            val id = server["serverId"].some
            if (id != null && server["kind"].text == "own") {
                Item(if (shared) "Only people in the game see it" else "Friends on Wisp see it too") { through("set_server_chat_shared", json("serverId" to id, "shared" to !shared)) }
                Wisp.everyServer.firstOrNull { it.first.id == id }?.let { one -> Item("Open the server") { close(); Wisp.open(Route.Server(one.first)) } }
            }
        }
        friend.exists -> Item("About $title") { close(); Wisp.open(Route.Friend(friend["code"].text)) }
        else -> {
            if (group["leading"].on && Wisp.friends["groups"].exists) Item("Name and picture") { close(); edit() }
            Item("Leave the group", danger = true) {
                close()
                val after = when {
                    group["members"].all.size <= 1 -> "Nobody else is in it, so that's the end of it."
                    !group["leading"].on -> "To come back, someone in it has to ask you in."
                    else -> group["nextLeader"].some?.let { "$it leads it from then on." } ?: "It ends for everyone: nobody else in it has the newest Wisp, so nobody can take over."
                }
                Wisp.question = Question("Leave $title?", after, "Leave", "Stay") { go { if (Wisp.friend("leave_party", json("partyId" to group["id"]))) Wisp.back() } }
            }
        }
    }
}

private val fades = Brush.verticalGradient(0.68f to Color.Black, 1f to Color.Transparent)

@Composable
private fun ChatTop(title: String, here: String, lit: Boolean, people: List<Person>, asks: Inviting?, press: (String) -> Unit, menu: @Composable ColumnScope.(() -> Unit) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box(Modifier.fillMaxWidth()) {
        Scene(lit, Modifier.matchParentSize().graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
            drawContent()
            drawRect(Ink.ink, alpha = 0.5f)
            drawRect(fades, blendMode = BlendMode.DstIn)
        }, up = 88.dp, zoom = 1.2f)
        Column(Modifier.statusBarsPadding().padding(bottom = if (people.isEmpty()) 34.dp else 24.dp)) {
            Row(Modifier.padding(horizontal = 8.dp, vertical = 2.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                BackButton()
                Column(Modifier.weight(1f)) {
                    Text(title, style = pix(21), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(here, style = fig(13.5, color = Color(0xFFDBC6A6)), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                if (asks != null) Press("Invite", Kind.Wood, small = true) { Wisp.inviting = asks }
                Box {
                    IconPress("i-more", "More", 20.dp) { open = true }
                    Menu(open, { open = false }) { menu { open = false } }
                }
            }
            if (people.isNotEmpty()) BoxWithConstraints(Modifier.fillMaxWidth().height(76.dp)) {
                Spacer(Modifier.fillMaxWidth().height(9.dp).rope())
                val wide = maxOf(68.dp, maxWidth / people.size)
                Row(Modifier.horizontalScroll(rememberScrollState()).padding(top = 2.dp)) { people.forEachIndexed { at, person -> key(person.id) { Hanging(person, 160L + at * 70, wide) { press(person.id) } } } }
            }
        }
    }
}

/** The striped rope, as long as it's needed. */
fun Modifier.rope(): Modifier {
    val image = Art.image("rope")
    return drawBehind {
        val step = (image.width / 1.5f).dp.toPx().roundToInt()
        val tall = (image.height / 1.5f).dp.toPx().roundToInt()
        var x = 0
        while (x < size.width) {
            drawImage(image, dstOffset = IntOffset(x, 0), dstSize = IntSize(step, tall))
            x += step
        }
    }
}

fun Modifier.glow(strength: () -> Float, reach: Dp) = drawBehind {
    val now = strength()
    if (now > 0) drawCircle(Brush.radialGradient(listOf(Ink.amber.copy(alpha = now), Color.Transparent), radius = reach.toPx()), reach.toPx())
}

/** Someone's lantern on the rope. It swings when it's touched. */
@Composable
private fun Hanging(person: Person, after: Long, width: Dp, press: () -> Unit) {
    val calm = LocalCalm.current
    val swing = remember { Animatable(0f) }
    var pushes by remember { mutableIntStateOf(0) }
    LaunchedEffect(pushes) {
        if (calm) return@LaunchedEffect
        if (pushes == 0) delay(after)
        swing.animateTo(0f, spring(0.13f, 42f), initialVelocity = 95f)
    }
    val lit = animateFloatAsState(if (person.on) 0.32f else 0f, tween(800), label = "lit")
    Column(
        Modifier.width(width).clickable(null, null) { Feel.play(Cue.Tap); pushes++; press() }.semantics { contentDescription = "${person.name}, ${if (person.on) "here" else "not here"}" }.graphicsLayer { transformOrigin = TransformOrigin(0.5f, 0f); rotationZ = swing.value },
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Lantern(person.on, 31.dp, Modifier.glow({ lit.value }, 44.dp))
        Text(person.name, Modifier.padding(horizontal = 2.dp), style = fig(12.5, Semi, if (person.on) Ink.cream else Ink.soft).copy(shadow = Shadow(Color.Black, Offset(0f, 2f), 6f)), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun Note(text: String) = Text(text, Modifier.fillMaxWidth().padding(top = 14.dp, bottom = 2.dp), style = fig(13.5, color = Ink.soft), textAlign = TextAlign.Center)

@Composable
private fun Bubble(message: JSON, before: JSON, several: Boolean, strangers: Boolean, answers: JSON?, choices: @Composable ColumnScope.(() -> Unit) -> Unit) {
    val mine = mine(message)
    val who = who(message["from"].text)
    val again = before["from"] == message["from"] && !newDay(before, message) && message["at"].double - before["at"].double < 300_000
    val kind = message["kind"]
    val text = message["text"].text
    when (kind["type"].text) {
        "notice" -> return Note(text)
        "server-invite", "party-invite" -> {
            val toGroup = kind["type"].text == "party-invite"
            val where = if (toGroup) kind["partyName"].some ?: "a group" else kind["server"]["name"].text
            Note("${if (mine) "You asked them" else "${who.name} asked you"} to $where")
            // Answered right here while it still stands.
            if (toGroup && !mine && Wisp.friends["invites"].all.any { it["party"]["id"] == kind["partyId"] }) Row(Modifier.fillMaxWidth().padding(top = 4.dp, bottom = 8.dp), Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally)) {
                Press("Join", small = true) { go { Wisp.friend("join_party", json("partyId" to kind["partyId"]), "You're in $where") } }
                Press("Not now", Kind.Wood, small = true) { go { Wisp.friend("decline_party", json("partyId" to kind["partyId"])) } }
            }
            return
        }
    }
    if (message["action"].on) return Note("${if (mine) "You" else who.name} $text")
    if (mine) Column(Modifier.fillMaxWidth().padding(start = 56.dp, top = if (again) 3.dp else 10.dp), Arrangement.spacedBy(2.dp), Alignment.End) {
        Quote(answers)
        Paper(text, true, false, choices)
        val failed = message["delivery"].text == "failed" || message["problem"].some != null
        if (failed || message["delivery"].text == "sending") Text(if (failed) message["problem"].some ?: "Didn't go. Hold it to try again" else "Sending", style = fig(12.5, color = if (failed) Ink.emberSoft else Ink.soft))
    } else Row(Modifier.fillMaxWidth().padding(end = 46.dp, top = if (again) 3.dp else 12.dp), Arrangement.spacedBy(9.dp), Alignment.Bottom) {
        Face(who.name, who.face, 36.dp)
        Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
            if (!again && several) Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(who.name, style = fig(13, color = Ink.soft))
                if (who.game) { Pic("i-globe", Modifier.size(15.dp)); Text("in the game", style = fig(13, color = Ink.soft)) }
            }
            Quote(answers)
            Paper(text, false, strangers, choices)
        }
    }
}

/** What was said, on paper when it's yours. Press a link to open it, hold the message for what can
 *  be done with it. */
@Composable
private fun Paper(text: String, mine: Boolean, stranger: Boolean, choices: @Composable ColumnScope.(() -> Unit) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val said = remember(text) { Links.marked(text) }
    val links = remember(said) { Links.of(said) }
    var laid by remember { mutableStateOf<TextLayoutResult?>(null) }
    fun hold() { Feel.play(Cue.Press); open = true }
    Box {
        Text(
            said,
            Modifier.then(if (mine) Modifier.parchment(9.dp) else Modifier.slice("slot", 12, 12, 8.dp)).semantics {
                onLongClick("What to do with it") { hold(); true }
                customActions = links.map { link -> CustomAccessibilityAction("Open ${said.substring(link.start, link.end)}") { Links.open(link.item, stranger); true } }
            }.padding(horizontal = 16.dp, vertical = 10.dp).pointerInput(said, stranger) {
                detectTapGestures(onLongPress = { hold() }) { at ->
                    val lay = laid ?: return@detectTapGestures
                    val spot = lay.getOffsetForPosition(at)
                    links.firstOrNull { spot in it.start..it.end && lay.getPathForRange(it.start, it.end).getBounds().inflate(12f).contains(at) }?.let { Links.open(it.item, stranger) }
                }
            },
            style = fig(16, if (mine) androidx.compose.ui.text.font.FontWeight.Medium else androidx.compose.ui.text.font.FontWeight.Normal, if (mine) Ink.paperInk else Ink.cream),
            onTextLayout = { laid = it },
        )
        Menu(open, { open = false }) { choices { open = false } }
    }
}

@Composable
private fun Quote(said: JSON?) {
    if (said == null) return
    Text("${if (mine(said)) "You" else who(said["from"].text).name}: ${said["text"].text}", Modifier.drawBehind { drawRect(Ink.ember, size = Size(2.dp.toPx(), size.height)) }.padding(start = 8.dp), style = fig(13, color = Ink.soft), maxLines = 1, overflow = TextOverflow.Ellipsis)
}

@Composable
private fun Writing(name: String, face: String?, modifier: Modifier) {
    var at by remember { mutableIntStateOf(0) }
    LaunchedEffect(Unit) { while (true) { delay(220); at = (at + 1) % 4 } }
    Row(modifier.padding(top = 10.dp).semantics { contentDescription = "$name is writing" }, Arrangement.spacedBy(9.dp), Alignment.Bottom) {
        Face(name, face, 36.dp)
        Row(Modifier.slice("slot", 12, 12, 8.dp).padding(horizontal = 16.dp).height(41.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
            repeat(3) { n -> val up by animateDpAsState(if (at == n) (-5).dp else 0.dp, tween(140), label = "dot"); Spacer(Modifier.offset { IntOffset(0, up.roundToPx()) }.size(6.dp).background(Ink.soft)) }
        }
    }
}

// MARK: You

@Composable
fun You() {
    val friends = Wisp.friends
    TabPage(Tab.You, "You", 62.dp) {
        Top("You", Wisp.computers.any { it.reachable }) { Gear() }
        Column(Modifier.padding(horizontal = 18.dp)) {
            if (friends["enabled"].on) {
                Row(Modifier.padding(top = 10.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
                    Face(friends["profile"]["name"].text, friends["profile"]["face"].some, 66.dp)
                    Column(Modifier.weight(1f)) {
                        Text(friends["profile"]["name"].text, style = pix(24))
                        if (Wisp.isOwn) Text("On this phone", style = fig(14.5, color = Ink.soft)) else if (Wisp.several) Wisp.computer(Wisp.account["computer"].text)?.let { Text("On ${it.name}", style = fig(14.5, color = Ink.soft)) }
                    }
                    if (Wisp.several) Box {
                        Press("Switch", Kind.Wood, small = true) { Wisp.choosing = true }
                        Seal(Wisp.elsewhere, Modifier.align(Alignment.TopEnd).offset(6.dp, (-8).dp))
                    }
                }
                Heading("How friends see you")
                Frame {
                    Pick("You're", listOf("online" to "Here", "away" to "Away", "busy" to "Busy", "invisible" to "Hidden"), friends["availability"].text) { go { Wisp.friend("set_availability", json("availability" to it)) } }
                    Fill("A line about you", friends["statusText"].text) { go { Wisp.friend("set_status_text", json("text" to it.ifEmpty { null })) } }
                    friends["friendCode"].some?.let { Copy("Your friend code", it) }
                    friends["friendCode"].some?.let { Copy("Your link, to send to a friend", Links.to(it)) }
                }
            }
            if (Wisp.isOwn) Mine(friends)
            Heading(if (Wisp.own.exists) "Your computers" else "Computers and accounts")
            Frame {
                Wisp.computers.filter { !it.isHere }.forEach { computer ->
                    key(computer.id) {
                        var open by remember { mutableStateOf(false) }
                        val way = when (computer.way) { "direct" -> "Linked straight to this phone"; "relayed" -> "On, reached the long way: a little slower"; "looking" -> "Looking for it"; else -> "Off, or Wisp is closed there" }
                        Box {
                            Line(computer.name, way, Modifier.row { open = true }, lead = { Pic("i-server", Modifier.size(38.dp)) }) { Lantern(computer.reachable, 18.dp) }
                            Menu(open, { open = false }) {
                                Item("Unlink ${computer.name}", danger = true) {
                                    open = false
                                    Wisp.question = Question("Unlink ${computer.name}?", "This phone can't control it any more${if (Wisp.several) ", and who you are there leaves it, friends and chats too. They stay on the computer." else "."} Link it again with a new code.", "Unlink it", "Keep it") { go { Wisp.attempt { Wisp.take(Engine.call("unlink", json("id" to computer.id))) } } }
                                }
                            }
                        }
                    }
                }
                Line(if (Wisp.linked) "Link another computer" else "Link a computer", if (Wisp.linked) null else "Run its servers from here", Modifier.row { Wisp.linking = true }, lead = { Pic("i-plus", Modifier.padding(horizontal = 5.dp).size(28.dp)) }) { Chevron() }
                if (!Wisp.own.exists) Line("Add your Bedrock account", "With your gamertag, on this phone", Modifier.row { Wisp.naming = true }, lead = { Pic("i-plus", Modifier.padding(horizontal = 5.dp).size(28.dp)) }) { Chevron() }
            }
            if (Wisp.linked) Small("Your computer has to be on, with Wisp open, for its servers. Friends and groups work without it.")
        }
    }
}

/** What only this phone's own account sets here: a computer's has it in Wisp there. */
@Composable
private fun Mine(friends: JSON) {
    Heading("Your gamertag")
    Frame {
        Line("Change it", friends["profile"]["name"].text, Modifier.row { Wisp.naming = true }) { Chevron() }
        Switch("Friends find you by it", "Off, they need your friend code.", friends["findableByName"].on) { go { Wisp.friend("set_findable_by_name", json("on" to it)) } }
        Switch("Say when you've read", "Off, you don't see it of others either.", friends["readReceipts"].on) { go { Wisp.friend("set_read_receipts", json("on" to it)) } }
        Line("Remove this account", "Its friends and chats go with it", Modifier.row { Wisp.dropOwn() }) { Chevron() }
    }
    Small("A gamertag isn't proof of who someone is. With somebody new, compare friend codes.")
    val blocked = friends["blocked"].all
    if (blocked.isEmpty()) return
    Heading("Blocked")
    Frame { blocked.forEach { one -> key(one["code"].text) { Offer(one["name"].some ?: "A player", "Blocked ${agoSaid(one["at"].date)}", "Unblock") { go { Wisp.friend("unblock_friend", json("code" to one["code"]), "Unblocked") } } } } }
}
