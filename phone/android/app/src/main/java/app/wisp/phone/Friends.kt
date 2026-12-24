package app.wisp.phone

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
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
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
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
class Talk(val id: String, val kind: Kind, val name: String, val face: String?, val sub: String, val unread: Int, val at: Date?, val lit: Boolean) {
    enum class Kind { Friend, Group, Server }

    companion object {
        fun list(friends: JSON): List<Talk> {
            val last = friends["conversations"].all.associateBy { it["conversation"].text }
            val me = friends["code"].text
            fun words(message: JSON, who: String?): String? {
                if (!message.exists) return null
                val mine = message["from"].text == me || message["from"].text == "me"
                if (message["action"].on) return "${if (mine) "You" else who ?: "Someone"} ${message["text"].text}"
                return ((if (mine) "You: " else who?.let { "$it: " }.orEmpty()) + message["text"].text).ifEmpty { null }
            }
            val all = ArrayList<Talk>()
            for (chat in friends["serverChats"].all) {
                val message = chat["last"]
                val from = message["from"].text
                val on = chat["state"].text == "running"
                all += Talk(chat["conversation"].text, Kind.Server, chat["name"].text, null, words(message, if (from.startsWith("mc:")) from.drop(3) else null) ?: if (on) "${chat["players"].all.size} playing" else "Asleep", if (chat["muted"].on) 0 else chat["unread"].int, message["at"].date, on)
            }
            val party = friends["party"]
            if (party.exists) {
                val message = friends["partyChat"]["last"]
                val from = party["membersShown"].all.firstOrNull { it["code"] == message["from"] }?.get("name")?.text
                all += Talk("party:${party["id"].text}", Kind.Group, party["name"].some ?: "Your group", null, words(message, from) ?: "${party["members"].all.size} people", friends["partyChat"]["unread"].int, message["at"].date ?: party["created"].date, true)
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
            Talk.Kind.Group -> Pic("g-pair", 48.dp)
            Talk.Kind.Friend -> Face(talk.name, talk.face)
        }
    }) {
        Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(ago(talk.at), style = fig(13, color = Ink.soft))
            Seal(talk.unread)
        }
    }
}

private val JSON.isOn get() = this["status"]["state"].text.let { it.isNotEmpty() && it != "offline" }

@Composable
fun Friends() {
    var adding by remember { mutableStateOf(false) }
    var naming by remember { mutableStateOf(false) }
    var group by remember { mutableStateOf("") }
    val friends = Wisp.friends
    TabPage(Tab.Friends, "Friends", 62.dp) {
        Top("Friends", true) {
            if (friends["enabled"].on) Press("Add friend", Kind.Wood, small = true) { adding = true }
            WhoButton(Modifier.padding(start = 6.dp))
        }
        Column(Modifier.padding(horizontal = 18.dp)) {
            if (Wisp.computers.none { !it.isHere }) return@Column Empty("g-pair", "Friends come with your computer", "Link it under You, and your friends and chats are here too.")
            if (!friends.exists) return@Column Waiting()
            if (!friends["enabled"].on) return@Column Empty("g-pair", "Friends is off", "Turn it on in Wisp on ${if (Wisp.several) Wisp.computer(Wisp.account["computer"].text)?.name ?: "your computer" else "your computer"}, under Friends. It shows here by itself.")
            Waiters()
            val talks = Talk.list(friends)
            if (talks.isNotEmpty()) {
                Heading("Chats")
                Frame { talks.forEach { key(it.id) { TalkRow(it) } } }
            }
            Heading("People")
            val people = friends["friends"].all
            if (people.isEmpty()) Empty("g-wave", "Nobody yet", "Add a friend with their code or their Minecraft name.") else Frame {
                gradually(people.sortedWith(compareBy({ Presence.rank(it) }, { it["name"].text.lowercase() }))).forEach { friend ->
                    val route = Route.Friend(friend["code"].text)
                    key(route.code) {
                        Line(friend["name"].text, Presence.words(friend), Modifier.opens(route).row { Wisp.open(route) }, lead = { Face(friend["name"].text, friend["profile"]["face"].some, modifier = Modifier.alpha(if (friend.isOn) 1f else 0.6f)) }) { Lantern(friend.isOn, 16.dp) }
                    }
                }
            }
            if (!friends["party"].exists) Press("Start a group", Kind.Wood, Modifier.padding(top = 18.dp).fillMaxWidth()) { naming = true }
            if (friends["outgoing"].all.isNotEmpty()) {
                Heading("Waiting for an answer")
                Frame { friends["outgoing"].all.forEach { one -> Line(one["profile"]["name"].some ?: "A player", "Asked ${agoSaid(one["at"].date)}", lead = { Face(one["profile"]["name"].text, one["profile"]["face"].some, 36.dp) }) } }
            }
        }
    }
    ClothSheet(adding, { adding = false }) { AddFriend() }
    ClothSheet(naming, { naming = false }) {
        SheetTitle("Start a group", "A chat for a few of you. Then ask friends in from their page.")
        Field("Name of the group", group, { group = it }, names = false)
        Press("Start it", modifier = Modifier.padding(top = 14.dp).fillMaxWidth(), enabled = group.isNotBlank()) { naming = false; go { Wisp.friend("create_party", json("name" to group.trim())) } }
    }
}

@Composable
private fun ColumnScope.AddFriend() {
    var text by remember { mutableStateOf("") }
    var found by remember { mutableStateOf(listOf<JSON>()) }
    var looking by remember { mutableStateOf(false) }
    var asked by remember { mutableStateOf(setOf<String>()) }
    fun look() {
        val said = text.trim()
        if (said.isEmpty()) return
        looking = true
        found = emptyList()
        go {
            // Codes have dashes or are long; names are at most 16 letters.
            val code = "-" in said || said.length > 16
            Wisp.attempt {
                val answer = Engine.call("friend", json("method" to if (code) "look_up_friend" else "find_friends_by_name", "params" to json((if (code) "code" else "name") to said)))
                found = if (code) listOf(answer) else answer.all
                if (found.isEmpty()) throw Said("Nobody by that name on Wisp. Ask for their friend code")
            }
            looking = false
        }
    }
    SheetTitle("Add a friend")
    Wisp.friends["friendCode"].some?.let { Copy("Your friend code", it, Modifier.padding(bottom = 8.dp)) }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        Field("Code or Minecraft name", text, { text = it }, Modifier.weight(1f), done = ::look)
        Press("Find", small = true, enabled = text.isNotBlank() && !looking) { look() }
    }
    if (looking) Waiting()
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
    val party = Wisp.friends["party"]
    val name = friend["name"].text
    val chat = Route.Chat("friend:$code")
    fun ask(word: String, method: String, text: String) {
        Wisp.question = Question("$word $name?", text, word, "Keep them") { go { if (Wisp.friend(method, json("code" to code))) Wisp.back() } }
    }
    @Composable fun over(title: String, icon: String, work: suspend () -> Unit) = Line(title, null, Modifier.row { go(work) }, lead = { Pic(icon, Modifier.size(32.dp)) }) { Text("Ask", style = fig(15, Bold, Ink.amber)) }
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
            Frame { friend["hosting"].all.forEach { server -> Line(server["name"].text, "${server["players"].int} of ${server["maxPlayers"].int} playing. Join it from Wisp on your computer.", lead = { Lantern(server["online"].on, modifier = Modifier.padding(horizontal = 3.dp)) }) } }
        }
        Heading("Ask over")
        // Another computer's servers are asked to by who you are there.
        val mine = Wisp.everyServer.filter { Wisp.here(it.first) && (!Wisp.several || it.first.computer == Wisp.account["computer"].text) }
        Frame {
            if (party.exists && code !in party["members"].texts) over("To ${party["name"].some ?: "your group"}", "i-friends") { Wisp.friend("invite_to_party", json("code" to code), "Asked $name") }
            mine.forEach { (id, server) -> over("To ${server["name"].text}", "i-server") { Wisp.act(id, "invite_to_server", json("code" to code), "Asked $name") } }
            if (mine.isEmpty() && !party.exists) Line("Nothing to ask them to yet", "Start a group or a server first.")
        }
        Heading("Between you")
        Frame {
            Switch("Favourite", "Always at the top.", friend["favorite"].on) { on -> go { Wisp.friend("set_friend_favorite", json("code" to code, "favorite" to on)) } }
            Switch("Quiet", "Messages come without a sign.", friend["muted"].on) { on -> go { Wisp.friend("set_friend_muted", json("code" to code, "muted" to on)) } }
            Line("Nickname", friend["nickname"].some ?: "Only you see it", Modifier.row { nickname = friend["nickname"].text; naming = true }) { Chevron() }
        }
        Row(Modifier.padding(top = 26.dp), Arrangement.spacedBy(10.dp)) {
            Press("Remove", Kind.Danger, Modifier.weight(1f)) { ask("Remove", "remove_friend", "You won't see each other any more. You can add them again.") }
            Press("Block", Kind.Danger, Modifier.weight(1f)) { ask("Block", "block_friend", "They can't ask or write to you again. Unblock them in Wisp on your computer.") }
        }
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
    Wisp.friends["party"]["membersShown"].all.firstOrNull { it["code"].text == from }?.let { return Who(it["name"].text, it["face"].some) }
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
    val title = if (isServer) server["name"].text else if (isGroup) friends["party"]["name"].some ?: "Your group" else friend["name"].text
    val people = when {
        isServer -> server["players"].texts.map { Person(it, it.removePrefix("."), null, true) }
        isGroup -> friends["party"]["membersShown"].all.filter { !it["me"].on }.map { Person(it["code"].text, it["name"].text, it["face"].some, it.isOn) }
        else -> emptyList()
    }
    val running = server["state"].text == "running"
    val here = when {
        isServer -> if (!running) "The server is asleep" else if (people.isEmpty()) "Nobody in the game" else "${people.size} in the game right now"
        isGroup -> "${people.size + 1} people"
        else -> Presence.words(friend)
    }
    var messages by remember { mutableStateOf<List<JSON>?>(null) }
    var text by remember { mutableStateOf("") }
    var replying by remember { mutableStateOf<JSON?>(null) }
    var about by remember { mutableStateOf<String?>(null) }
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
                        Bubble(message, before, isServer || isGroup, message["replyTo"].some?.let { to -> list.firstOrNull { it["id"].text == to } }) { close ->
                            if (message["delivery"].text == "failed" || message["problem"].some != null) Item("Try again") { close(); go { if (Wisp.friend("retry_chat", json("conversation" to conversation, "id" to message["id"]))) read() } }
                            if (!isServer) Item("Reply") { close(); replying = message }
                            Item("Copy") { close(); copy(message["text"].text) }
                            Item("Delete for you", danger = true) { close(); go { if (Wisp.friend("delete_chat_message", json("conversation" to conversation, "id" to message["id"]))) messages = messages?.filter { it["id"] != message["id"] } } }
                        }
                    }
                }
            }
            if (messages == null) Waiting(Modifier.align(Alignment.Center)) else if (list.isEmpty()) Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally) {
                Pic("g-map", 120.dp)
                Text("Say something first", style = fig(16, color = Ink.soft))
            }
            ChatTop(title, here, !isServer || running, people, { about = it }) { close -> ChatMenu(conversation, title, server, friend, close) }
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
            else Text(server["why"].some ?: "You can read here, but not write.", Modifier.fillMaxWidth().padding(vertical = 14.dp), style = fig(14.5, color = Ink.soft), textAlign = TextAlign.Center)
        }
    }
    ClothSheet(about, { about = null }) { key ->
        val one = server["serverId"].some?.let { id -> Wisp.everyServer.firstOrNull { it.first.id == id } }
        if (isServer && one != null) PlayerSheet(one.first, key) { about = null } else {
            val person = people.firstOrNull { it.id == key }
            Row(Modifier.padding(bottom = 10.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) { Face(person?.name ?: key, person?.face, 58.dp); Text(person?.name ?: key, style = pix(25)) }
            if (friends["friends"].all.any { it["code"].text == key }) Press("Open their page", modifier = Modifier.fillMaxWidth()) { about = null; Wisp.open(Route.Friend(key)) }
            else Small(if (isServer) "In the game right now." else "In this group.")
        }
    }
}

@Composable
private fun ColumnScope.ChatMenu(conversation: String, title: String, server: JSON, friend: JSON, close: () -> Unit) {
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
        else -> Item("Leave the group", danger = true) {
            close()
            Wisp.question = Question("Leave $title?", "Someone has to ask you in again.", "Leave", "Stay") { go { if (Wisp.friend("leave_party")) Wisp.back() } }
        }
    }
}

private val fades = Brush.verticalGradient(0.68f to Color.Black, 1f to Color.Transparent)

@Composable
private fun ChatTop(title: String, here: String, lit: Boolean, people: List<Person>, press: (String) -> Unit, menu: @Composable ColumnScope.(() -> Unit) -> Unit) {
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
private fun Bubble(message: JSON, before: JSON, several: Boolean, answers: JSON?, choices: @Composable ColumnScope.(() -> Unit) -> Unit) {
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
        Paper(text, true, choices)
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
            Paper(text, false, choices)
        }
    }
}

/** What was said, on paper when it's yours. Hold it for what can be done with it. */
@Composable
private fun Paper(text: String, mine: Boolean, choices: @Composable ColumnScope.(() -> Unit) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        Text(
            text, Modifier.combinedClickable(remember { MutableInteractionSource() }, null, onLongClick = { Feel.play(Cue.Press); open = true }) {}.then(if (mine) Modifier.parchment(9.dp) else Modifier.slice("slot", 12, 12, 8.dp)).padding(horizontal = 16.dp, vertical = 10.dp),
            style = fig(16, if (mine) androidx.compose.ui.text.font.FontWeight.Medium else androidx.compose.ui.text.font.FontWeight.Normal, if (mine) Ink.paperInk else Ink.cream),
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
                        if (Wisp.several) Wisp.computer(Wisp.account["computer"].text)?.let { Text("On ${it.name}", style = fig(14.5, color = Ink.soft)) }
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
                }
            }
            Heading("Your computers")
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
                Line(if (Wisp.computers.none { !it.isHere }) "Link a computer" else "Link another computer", null, Modifier.row { Wisp.linking = true }, lead = { Pic("i-plus", Modifier.padding(horizontal = 5.dp).size(28.dp)) }) { Chevron() }
            }
            Small("Your computer has to be on, with Wisp open, for its servers. Friends and groups work without it.")
        }
    }
}
