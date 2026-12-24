package app.wisp.phone

import android.content.Intent
import android.net.Uri
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch

@Composable
fun Home() {
    val main = Wisp.main
    val others = Wisp.everyServer.filter { it.first != main }
    TabPage(Tab.Home, main?.let { Wisp.server(it)["name"].text } ?: "Wisp", 385.dp) {
        Box {
            if (main != null) Hero(main) else NoServers()
            Row(Modifier.align(Alignment.TopEnd).statusBarsPadding().padding(end = 12.dp, top = 6.dp), Arrangement.spacedBy(4.dp)) { WhoButton(); Gear() }
        }
        Column(Modifier.padding(horizontal = 18.dp)) {
            UpdateCard()
            Waiters()
            Lately()
            if (others.isNotEmpty()) {
                Heading(if (others.size == 1) "Your other server" else "Your other servers")
                Frame { others.take(4).forEach { (id, server) -> ServerRow(id, server) } }
            }
        }
    }
}

@Composable
private fun Lately() {
    val chats = Talk.list(Wisp.friends).filter { it.unread > 0 }
    val news = Wisp.lately.take(4)
    if (chats.isEmpty() && news.isEmpty()) return
    Heading("Since you left")
    Frame {
        chats.take(3).forEach { TalkRow(it) }
        news.forEach { Line(it["title"].text, it["body"].some ?: ago(it["at"].date)) }
    }
}

/** The way into the app's own settings. */
@Composable
fun Gear(modifier: Modifier = Modifier) = IconPress("i-gear", "App settings", 27.dp, modifier.opens(Route.App, round = true)) { Wisp.open(Route.App) }

private val titleShadow = Shadow(Color.Black.copy(alpha = 0.5f), Offset(0f, 8f))

/** The server Home is about: how it is, and the one thing to do with it. */
@Composable
private fun Hero(id: ServerID) {
    val server = Wisp.server(id)
    val doing = Doing(server)
    val here = Wisp.here(id)
    val height = minOf(540.dp, LocalConfiguration.current.screenHeightDp.dp * 0.62f)
    Column {
        Box(Modifier.fillMaxWidth().height(height), Alignment.BottomStart) {
            Scene(doing.on && here, Modifier.fillMaxSize())
            if (Taste.petals && !LocalCalm.current) Petals(Modifier.fillMaxSize(), if (doing.on) 1f else 0.5f)
            Spacer(Modifier.fillMaxSize().shade(0.6f to Color.Transparent, 0.8f to Ink.ink.copy(alpha = 0.72f), 0.98f to Ink.ink))
            Column(Modifier.padding(horizontal = 18.dp)) {
                // It stands on the name.
                Mascot(doing.awake && here, 84.dp, Modifier.offset(y = 3.dp))
                Text(server["name"].text, Modifier.clickable(null, null) { Wisp.open(Route.Server(id)) }.semantics { heading() }, style = pix(35).copy(shadow = titleShadow), maxLines = 2, overflow = TextOverflow.Ellipsis)
                Row(Modifier.padding(top = 8.dp), Arrangement.spacedBy(9.dp), Alignment.CenterVertically) {
                    Lantern(doing.on && here, 20.dp)
                    Text(if (here) doing.words(Wisp.progress[id.id]) + (if (Wisp.computers.size > 1) ", on ${Wisp.computer(id.computer)?.said.orEmpty()}" else "") else ComputerWay.words(Wisp.computer(id.computer)), style = fig(16))
                    if (doing.on && here) Crowd(doing.players)
                }
            }
        }
        Row(Modifier.padding(start = 18.dp, end = 18.dp, top = 18.dp), Arrangement.spacedBy(10.dp)) {
            MainButton(id, Modifier.weight(1f))
            Press("Manage", Kind.Wood, Modifier.opens(Route.Server(id))) { Wisp.open(Route.Server(id)) }
        }
    }
}

@Composable
private fun Crowd(names: List<String>) = Row(horizontalArrangement = Arrangement.spacedBy((-7).dp)) { names.take(5).forEach { key(it) { Face(it, size = 30.dp) } } }

/** Start, or join, or how far along it is. */
@Composable
fun MainButton(id: ServerID, modifier: Modifier = Modifier, small: Boolean = false) {
    val scope = rememberCoroutineScope()
    var agreeing by remember { mutableStateOf(false) }
    var asked by remember { mutableStateOf(false) }
    val server = Wisp.server(id)
    val doing = Doing(server)
    val askToNotify = rememberNotifyAsk()
    val start = {
        asked = true
        if (id.computer == Here.ID) askToNotify()
        Wisp.scope.launch { Wisp.act(id, "start_hosted_server"); asked = false }
        Unit
    }
    LaunchedEffect(doing.state) { asked = false }
    Press(
        when {
            doing.on -> "Join"
            doing.busy -> if (doing.state == "stopping") "Stopping" else "Starting"
            else -> if (asked) "Waking up" else "Start"
        },
        Kind.Paper, modifier, small, Wisp.here(id) && !doing.busy && !asked, if (!small && !doing.busy && !asked) "i-play" else null,
    ) { if (doing.on) Wisp.joining = id else if (server["eula"].on) start() else agreeing = true }
    ClothSheet(agreeing, { agreeing = false }) {
        SheetTitle("Minecraft's rules", "To run a server you agree to Minecraft's End User Licence Agreement. Read it first: it's Mojang's, and it's about what servers may and may not do.")
        WebLink("Read it on minecraft.net", "https://www.minecraft.net/eula", Modifier.padding(bottom = 18.dp))
        Press("I agree, start it", modifier = Modifier.fillMaxWidth()) {
            agreeing = false
            scope.launch { if (Wisp.act(id, "agree_server_eula")) start() }
        }
    }
}

/** Opens something outside the app. */
fun visitOutside(link: String): Boolean = runCatching { Wisp.context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(link)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }.isSuccess

@Composable
fun WebLink(text: String, link: String, modifier: Modifier = Modifier) = Text(text, modifier.clickable { visitOutside(link) }.padding(vertical = 8.dp), style = fig(16, Semi, Ink.amber))

@Composable
fun JoinSheet(id: ServerID) {
    val server = Wisp.server(id)
    val phone = server["phonePlay"]
    val computer = Wisp.computer(id.computer)?.name ?: "the computer"
    var asking by remember { mutableStateOf(false) }
    SheetTitle("Join ${server["name"].text}")
    if (id.computer == Here.ID) {
        Text("It runs on this phone. Join from Minecraft on a computer, with one of these addresses:", Modifier.padding(bottom = 10.dp), style = fig(15.5, color = Ink.soft))
        Frame {
            server["address"].some?.let { Copy("From anywhere", it) }
            server["lanAddress"].some?.let { Copy("On your Wi-Fi", it) }
        }
        return
    }
    val there: @Composable (Kind) -> Unit = { kind ->
        Press("Play on $computer", kind, Modifier.fillMaxWidth(), enabled = !asking) {
            asking = true
            Wisp.scope.launch {
                if (Wisp.attempt { Wisp.ask(id, "play_hosted_server") }) {
                    Wisp.joining = null
                    Wisp.say("Minecraft is opening on $computer")
                }
                asking = false
            }
        }
    }
    val host = phone["host"].some ?: phone["lanHost"].some
    if (host != null && phone["state"].text == "ready") Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Press("Play on this phone", modifier = Modifier.fillMaxWidth()) {
            val port = phone[if (phone["host"].some == null) "lanPort" else "port"].int
            val name = server["name"].text.filter { it.isLetterOrDigit() || it in " -_'" }.take(32)
            Wisp.joining = null
            if (!visitOutside("minecraft://?addExternalServer=${Uri.encode(name)}%7C$host:$port")) Wisp.say("Minecraft isn't on this phone", bad = true)
        }
        there(Kind.Wood)
    } else {
        there(Kind.Paper)
        Small(
            server["phonesCannot"].some?.let { "Phones can't join this one. $it" }
                ?: if (!phone.exists) "To play on this phone too, turn on phones under Ways in."
                else phone["problem"].some ?: if (phone["state"].text == "restart") "Restart the server once and phones can join too." else "Phones can join in a moment.",
        )
    }
}

/** `says`: which computer it's on, where that isn't clear already. */
@Composable
fun ServerRow(id: ServerID, server: JSON, says: Boolean = true) {
    val doing = Doing(server)
    val here = Wisp.here(id)
    val sub = if (here) doing.words(Wisp.progress[id.id]) + (if (says && Wisp.computers.size > 1) ", on ${Wisp.computer(id.computer)?.said.orEmpty()}" else "") else doing.runs
    Line(server["name"].text, sub, Modifier.opens(Route.Server(id)).row { Wisp.open(Route.Server(id)) }, doing.state == "crashed", lead = { Lantern(doing.on && here, modifier = Modifier.padding(horizontal = 3.dp)) }) {
        if (here && !doing.on) MainButton(id, small = true) else Chevron()
    }
}

/** People waiting for an answer from you. */
@Composable
fun Waiters() {
    val friends = Wisp.friends
    fun known(code: String) = friends["friends"].all.firstOrNull { it["code"].text == code } ?: JSON.Null
    fun name(code: String) = known(code)["name"].some ?: "A friend"
    Column {
        friends["incoming"].all.forEach { ask ->
            key(ask["code"].text) {
                WaitCard(ask["profile"]["name"].text, ask["profile"]["face"].some, "${ask["profile"]["name"].text} wants to be friends", ask["note"].some ?: ago(ask["at"].date), "Accept", "Decline", Reported(ask["profile"]["name"].text, ask["code"].text, message = ask["note"].text, at = ask["at"])) { yes ->
                    Wisp.friend(if (yes) "accept_friend" else "decline_friend", json("code" to ask["code"]))
                }
            }
        }
        Wisp.serverInvites.forEach { invite ->
            val from = invite["from"].text
            // How it is now, where that's known: the invite only says how it was.
            val door = FriendDoor(name(from), known(from)["hosting"].all.firstOrNull { it["id"] == invite["server"]["id"] } ?: invite["server"])
            val open = door.address != null
            key("server ${invite["at"]}") {
                WaitCard(name(from), known(from)["profile"]["face"].some, "${name(from)} invites you to ${invite["server"]["name"].text}", if (open) "You can join from this phone." else if (Wisp.isOwn) "Phones can't join it yet." else "Join it from Wisp on your computer.", if (open) "Join" else null, "Got it") { yes ->
                    if (yes) Wisp.door = door else Wisp.putAway(invite)
                }
            }
        }
        friends["invites"].all.forEach { invite ->
            val from = invite["from"].text
            val people = invite["party"]["members"].all.size
            key("party ${invite["at"]}") {
                WaitCard(name(from), known(from)["profile"]["face"].some, "${name(from)} invites you to ${invite["party"]["name"].some ?: "a group"}", if (people == 1) "It's the two of you so far" else "$people people are in it", "Join", "Not now") { yes ->
                    Wisp.friend(if (yes) "join_party" else "decline_party", json("partyId" to invite["party"]["id"]))
                }
            }
        }
    }
}

@Composable
private fun WaitCard(name: String, face: String?, title: String, sub: String, yes: String? = null, no: String? = null, report: Reported? = null, answer: suspend (Boolean) -> Unit = {}) {
    var busy by remember { mutableStateOf(false) }
    val reply = { good: Boolean -> busy = true; Wisp.scope.launch { answer(good); busy = false }; Unit }
    Column(Modifier.fillMaxWidth().padding(top = 16.dp).cloth().padding(18.dp, 17.dp, 18.dp, 16.dp), Arrangement.spacedBy(12.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(13.dp), verticalAlignment = Alignment.CenterVertically) {
            Face(name, face)
            Column(Modifier.weight(1f)) {
                Text(title, style = fig(16.5, Semi))
                if (sub.isNotEmpty()) Text(sub, style = fig(14.5, color = Ink.soft))
            }
        }
        if (yes != null || no != null) Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            if (yes != null) Press(yes, modifier = Modifier.weight(1f), small = true, enabled = !busy) { reply(true) }
            if (no != null) Press(no, Kind.Wood, Modifier.weight(1f), small = true, enabled = !busy) { reply(false) }
        }
        // Asked by someone you may not know.
        if (report != null) Text("Report or block", Modifier.align(Alignment.CenterHorizontally).clickable { Feel.play(Cue.Tap); Wisp.reporting = report }.padding(12.dp, 6.dp), style = fig(14.5, Semi, Ink.soft))
    }
}

@Composable
private fun NoServers() {
    Column {
        Top("Wisp", false)
        Column(Modifier.padding(horizontal = 18.dp)) {
            val here = Wisp.makesOn
            // Without a computer it's about where you can play: the servers friends have on.
            if (!Wisp.linked && Wisp.own.exists) {
                val hosting = Wisp.hosted.sortedByDescending { it.server["players"].int }
                val nobody = Wisp.friends["friends"].all.isEmpty()
                if (hosting.isNotEmpty()) {
                    Heading("Play now")
                    Frame { hosting.forEach { key(it.id) { FriendServerRow(it) } } }
                } else Empty(if (nobody) "g-wave" else "g-sleep", if (nobody) "Hi, ${Wisp.accountName(Wisp.account)}" else "No friend's server is on", if (nobody) "Add a friend to chat with them and to join the servers they host." else "When a friend hosts one, you join it from here.")
                if (nobody) Press("Add a friend", modifier = Modifier.padding(top = 12.dp).fillMaxWidth()) { Wisp.chatting = false; Wisp.tab = Tab.Friends; Wisp.adding = true }
                return@Column
            }
            if (here == null) Empty("g-crate", ComputerWay.words(Wisp.computers.firstOrNull()), "Turn it on and open Wisp, and your servers show here.") else {
                Empty("g-crate", "No server yet", "Make one on ${if (here == Here.ID) "this phone" else Wisp.computer(here)?.name.orEmpty()} and play with friends.")
                Press("Make a server", modifier = Modifier.padding(top = 12.dp).fillMaxWidth().opens(Route.NewServer(here))) { Wisp.open(Route.NewServer(here)) }
            }
        }
    }
}

@Composable
fun Servers() {
    val several = Wisp.computers.size > 1
    val one = if (several) Wisp.computer(Taste.place) else null
    val shown = one?.let(::listOf) ?: Wisp.computers
    // The one on the page, when a server can be made there.
    val makesOn = one?.takeIf { it.reachable }?.id ?: Wisp.makesOn
    TabPage(Tab.Servers, "Servers", 62.dp) {
        Top("Servers", Wisp.everyServer.any { Doing(it.second).on }) {
            makesOn?.let { first -> Press("New", Kind.Wood, Modifier.opens(Route.NewServer(first)), small = true) { Wisp.open(Route.NewServer(first)) } }
        }
        if (several) Places(one?.id.orEmpty()) { Taste.place = it }
        Column(Modifier.padding(horizontal = 18.dp)) {
            for (computer in shown) key(computer.id) {
                val servers = Wisp.servers[computer.id].orEmpty()
                if (several) ComputerHead(computer, servers) else {
                    Heading("Yours")
                    if (!computer.reachable) Small(ComputerWay.words(computer), Modifier.padding(bottom = 10.dp))
                }
                if (servers.isNotEmpty()) Frame(Modifier.alpha(if (several && computer.way == "off") 0.7f else 1f)) { servers.forEach { key(it["id"].text) { ServerRow(ServerID(computer.id, it["id"].text), it, says = false) } } }
                else if (computer.reachable && (!several || one != null)) Empty("g-crate", "No server here yet", "Press New to make one.")
            }
            val helping = shown.flatMap { computer -> Wisp.helping[computer.id].orEmpty().map { computer.id to it } }
            if (helping.isNotEmpty()) {
                Heading("You help run")
                Frame { helping.forEach { (computer, server) -> Door("i-lantern", server["serverName"].text, "${server["hostName"].text}'s, ${if (Wisp.hostOn(server) == false) "who isn't on right now" else "you're ${server["role"].text}"}", Route.Moderate(computer, server)) } }
            }
            val hosting = Wisp.hosted
            if (hosting.isNotEmpty() && one == null) {
                Heading("From friends")
                Frame { hosting.forEach { key(it.id) { FriendServerRow(it) } } }
            }
            if (Wisp.computers.isEmpty()) {
                Heading("Yours")
                if (makesOn != null) Empty("g-crate", "No server here yet", "Press New to make one on this phone.") else {
                    Empty("g-crate", "Servers need a computer", "Link one with Wisp on it, and you start and manage its servers from here.")
                    Press("Link a computer", Kind.Wood, Modifier.padding(top = 12.dp).fillMaxWidth()) { Wisp.linking = true }
                }
            }
        }
    }
}
