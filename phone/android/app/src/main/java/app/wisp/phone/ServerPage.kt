package app.wisp.phone

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Does something that goes on whatever screen is open. */
fun go(work: suspend () -> Unit) {
    Wisp.scope.launch { work() }
}

/** One server: how it is, who's on it, and the way to everything about it. */
@Composable
fun ServerPage(id: ServerID) {
    var inviting by remember { mutableStateOf(false) }
    var player by remember { mutableStateOf<String?>(null) }
    val server = Wisp.server(id)
    val doing = Doing(server)
    val here = Wisp.here(id)
    val scroll = rememberScrollState()
    DuckDock(scroll)
    LaunchedEffect(server.exists) { if (!server.exists) Wisp.back() }
    Box(Modifier.fillMaxSize().inked()) {
        Pull({ Wisp.readServers(id.computer); delay(600) }) {
            Column(Modifier.fillMaxSize().verticalScroll(scroll).padding(bottom = 150.dp)) {
                Box(Modifier.fillMaxWidth().height(340.dp), Alignment.BottomStart) {
                    Scene(doing.on && here, Modifier.fillMaxSize(), up = 150.dp, zoom = 1.36f)
                    Spacer(Modifier.fillMaxSize().shade(0f to Ink.ink.copy(alpha = 0.35f), 0.35f to Color.Transparent, 0.76f to Ink.ink.copy(alpha = 0.75f), 1f to Ink.ink))
                    Column(Modifier.padding(horizontal = 18.dp), Arrangement.spacedBy(9.dp)) {
                        Text(server["name"].text, Modifier.semantics { heading() }, style = pix(35).copy(shadow = Shadow(Color.Black.copy(alpha = 0.5f), Offset(0f, 8f))), maxLines = 2, overflow = TextOverflow.Ellipsis)
                        Row(horizontalArrangement = Arrangement.spacedBy(9.dp), verticalAlignment = Alignment.CenterVertically) {
                            Lantern(doing.on && here, 20.dp)
                            Text(how(id, server, doing, here), style = fig(16), maxLines = 2)
                        }
                    }
                }
                Column(Modifier.padding(horizontal = 18.dp)) {
                    Row(Modifier.padding(top = 18.dp), Arrangement.spacedBy(10.dp)) {
                        MainButton(id, Modifier.weight(1f))
                        Press("Invite", Kind.Wood) { inviting = true }
                    }
                    if (server["worldExists"].on && here && id.computer != Here.ID) Press("Spectate", Kind.Wood, Modifier.padding(top = 10.dp).fillMaxWidth()) { Wisp.open(Route.Spectate(id)) }
                    server["failure"].some?.let { if (!doing.awake) Small(it, color = Ink.emberSoft) }
                    if (id.computer == Here.ID) ToDoHere(server)
                    if (doing.on && here) Playing(id, server, doing) { player = it }
                    Heading("Everything on it")
                    Doors(id, server, doing)
                    if (doing.awake && here) Row(Modifier.padding(top = 26.dp), Arrangement.spacedBy(10.dp)) {
                        Press("Restart", Kind.Wood, Modifier.weight(1f), enabled = doing.on) { askPower(id, server, doing, true) }
                        Press("Stop", Kind.Danger, Modifier.weight(1f), enabled = doing.state != "stopping") { askPower(id, server, doing, false) }
                    }
                }
            }
        }
        KeptName(server["name"].text, scroll, 190.dp)
        Box(Modifier.statusBarsPadding().padding(start = 8.dp, top = 3.dp)) { BackButton() }
    }
    ClothSheet(inviting, { inviting = false }) { Invite(id) }
    ClothSheet(player, { player = null }) { PlayerSheet(id, it) { player = null } }
}

private fun how(id: ServerID, server: JSON, doing: Doing, here: Boolean): String {
    val computer = Wisp.computer(id.computer)
    if (!here) return ComputerWay.words(computer)
    val since = server["readyAt"].date
    return (if (doing.on && since != null) "On since ${clock(since)}" else doing.words(Wisp.progress[id.id])) + ", on ${computer?.said.orEmpty()}"
}

@Composable
private fun ColumnScope.Playing(id: ServerID, server: JSON, doing: Doing, pick: (String) -> Unit) {
    Heading("Playing now")
    Frame {
        if (doing.players.isEmpty()) Line("Nobody yet", "Invite a friend, or join it yourself.")
        doing.players.forEach { name ->
            key(name) {
                val phone = name.startsWith(".")
                val role = server["roles"]["members"].all.firstOrNull { it["name"].text.equals(name, true) }?.let { member -> server["roles"]["roles"].all.firstOrNull { it["id"] == member["role"] }?.get("name")?.text }
                Line(name.removePrefix("."), if (phone) "Playing on a phone or console" else role, Modifier.row { pick(name) }, lead = { Face(name) }) { Pic("i-more", Modifier.size(22.dp)) }
            }
        }
    }
    Heading("Quick commands")
    Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
        listOf(Triple("Make it day", "time set day", "It's morning now"), Triple("Make it night", "time set night", "It's night now"), Triple("Stop the rain", "weather clear", "The rain has stopped"), Triple("Save now", "save-all", "World saved")).forEach { (title, command, done) ->
            Press(title, Kind.Wood, small = true) { go { if (Wisp.attempt { Wisp.ask(id, "send_server_command", json("command" to command)) }) Wisp.say(done) } }
        }
    }
}

@Composable
private fun Doors(id: ServerID, server: JSON, doing: Doing) = Frame {
    val count = server["modCount"].int
    Door("i-friends", if (id.computer == Here.ID) "Players" else "Players and roles", if (server["whitelist"].on) "Only people on the list get in" else "Anyone with the address gets in", Route.Players(id))
    Door("i-mods", if (doing.plain) "Mods and plugins" else if (doing.plugins) "Plugins" else "Mods", if (doing.plain) "It's plain Minecraft: change what it runs" else if (count == 0) "None yet" else "$count on it", Route.Mods(id))
    Door("i-globe", "World and backups", if (server["backups"].on) "Backed up when it stops" else "Backups are off", Route.World(id))
    Door("i-camera", "How it looks", "Its message and icon in the game's list", Route.Look(id))
    Door("i-link", "Ways in", server["addressProblem"].some ?: server["address"].some ?: "Only on your Wi-Fi", Route.WaysIn(id), server["addressProblem"].some != null)
    Door("i-book", "Console", "What it says, and commands", Route.Console(id))
    Door("i-gear", "Settings", "Difficulty, memory, restarts and more", Route.Settings(id))
}

private fun askPower(id: ServerID, server: JSON, doing: Doing, restart: Boolean) {
    val there = doing.players.size
    val who = if (there == 0) "" else "${if (there == 1) "1 person is" else "$there people are"} playing and will be sent out. "
    Wisp.question = Question("${if (restart) "Restart" else "Stop"} ${server["name"].text}?", "${who}The world is saved first.", if (restart) "Restart it" else "Stop it", "Keep it on", !restart) {
        go { Wisp.act(id, if (restart) "restart_hosted_server" else "stop_hosted_server") }
    }
}

/** Asking friends over, or giving anyone the address. */
@Composable
private fun ColumnScope.Invite(id: ServerID) {
    var asked by remember { mutableStateOf(setOf<String>()) }
    val server = Wisp.server(id)
    val friends by produceState(listOf<JSON>(), id) { value = Wisp.friendsFor(id) }
    SheetTitle("Invite to ${server["name"].text}")
    server["address"].some?.let { Copy("Address, for anyone", it) }
    server["code"].some?.let { Copy("Wisp code, for people with Wisp", it) }
    if (id.computer == Here.ID) {
        server["lanAddress"].some?.let { Copy("On your Wi-Fi", it) }
        return Small(if (server["address"].some == null) "Only people on your Wi-Fi can join until it has an address. Ways in has what's needed." else "Send it to anyone with Minecraft on a computer. Put them on the list first, under Players.")
    }
    val who = Wisp.accounts.firstOrNull { it["computer"].text == id.computer }
    if (friends.isEmpty()) Small("Friends you add show here, to ask over with one press.")
    else if (Wisp.several && who != null) Small("Asked by ${Wisp.accountName(who)}, who you are on ${Wisp.computer(id.computer)?.name ?: "that computer"}.")
    friends.forEach { friend ->
        val code = friend["code"].text
        Offer(friend["name"].text, null, if (code in asked) "Asked" else "Invite", enabled = code !in asked, lead = { Face(friend["name"].text, friend["profile"]["face"].some) }) {
            asked = asked + code
            go { if (!Wisp.act(id, "invite_to_server", json("code" to code))) asked = asked - code }
        }
    }
}

fun copy(text: String) = Wisp.context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Wisp", text))

/** Something to copy or send on. */
@Composable
fun Copy(label: String, value: String, modifier: Modifier = Modifier) {
    var copied by remember { mutableStateOf(false) }
    LaunchedEffect(copied) { if (copied) { delay(1600); copied = false } }
    Row(modifier.fillMaxWidth().padding(start = 9.dp, end = 2.dp, top = 9.dp, bottom = 9.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(label, style = fig(13.5, color = Ink.soft))
            // An address stays on one line, smaller if it has to be: broken in two it's easily typed wrong.
            SelectionContainer { BasicText(value, style = fig(16, Semi), maxLines = 1, overflow = TextOverflow.Ellipsis, autoSize = TextAutoSize.StepBased(11.sp, 16.sp, 0.5.sp)) }
        }
        Press(if (copied) "Copied" else "Copy", small = true) { copy(value); copied = true; Feel.play(Cue.Done) }
        IconPress("i-link", "Share", 20.dp) {
            Wisp.context.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, value), null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }
}

/** What can be done about someone on the server. */
@Composable
fun ColumnScope.PlayerSheet(id: ServerID, name: String, close: () -> Unit) {
    val roles = Wisp.server(id)["roles"]
    val member = roles["members"].all.firstOrNull { it["name"].text.equals(name, true) }
    Row(Modifier.padding(bottom = 12.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
        Face(name, size = 58.dp)
        Text(name, style = pix(25))
    }
    if (id.computer == Here.ID) Operator(id, name, close) else Frame {
        roles["roles"].all.forEach { role ->
            val has = member?.get("role") == role["id"]
            Line(if (has) "Take away ${role["name"].text}" else "Make ${role["name"].text}", Powers.words(role["powers"].texts), Modifier.row { close(); go { Wisp.setMember(id, name, if (has) null else role["id"].text) } })
        }
    }
    Row(Modifier.padding(top = 16.dp), Arrangement.spacedBy(10.dp)) {
        Press("Kick", Kind.Danger, Modifier.weight(1f)) { close(); go { if (Wisp.attempt { Wisp.ask(id, "send_server_command", json("command" to "kick $name")) }) Wisp.say("$name was sent out") } }
        Press("Ban", Kind.Danger, Modifier.weight(1f)) { close(); go { if (Wisp.attempt { Wisp.ask(id, "set_server_player", json("list" to "banned", "name" to name, "add" to true)) }) Wisp.say("$name is banned") } }
    }
}

/** On this phone there are no roles, only the game's own operators. */
@Composable
private fun Operator(id: ServerID, name: String, close: () -> Unit) {
    var has by remember { mutableStateOf<Boolean?>(null) }
    LaunchedEffect(name) { has = Wisp.quiet { Wisp.ask(id, "get_server_players")["ops"].all.any { it["name"].text.equals(name, true) } } }
    Frame {
        Line(if (has == true) "Take away operator" else "Make operator", "Operators may do everything in the game.", Modifier.row(has != null) {
            close()
            go { if (Wisp.attempt { Wisp.ask(id, "set_server_player", json("list" to "ops", "name" to name, "add" to (has != true))) }) Wisp.say(if (has == true) "$name is a player again" else "$name is an operator") }
        })
    }
}

object Powers {
    val all = listOf(
        "operator" to "Everything in the game", "kick" to "Kick players", "ban" to "Ban and unban", "whitelist" to "Manage who gets in", "game-mode" to "Change game mode", "teleport" to "Teleport",
        "give" to "Give and clear items", "time-weather" to "Time and weather", "wisp-console" to "Use the console from Wisp", "wisp-power" to "Start, stop and restart it from Wisp",
    )

    fun words(powers: List<String>) = all.filter { it.first in powers }.joinToString(", ") { it.second }.ifEmpty { "No powers yet" }
}

@Composable
fun Players(id: ServerID) {
    var lists by remember { mutableStateOf(JSON.Null) }
    var player by remember { mutableStateOf<String?>(null) }
    var adding by remember { mutableStateOf(false) }
    var roleName by remember { mutableStateOf("") }
    val server = Wisp.server(id)
    val doing = Doing(server)
    val roles = server["roles"]
    LaunchedEffect(doing.players) { Wisp.attempt { lists = Wisp.ask(id, "get_server_players") } }
    fun set(list: String, name: String, add: Boolean) = go {
        Wisp.attempt {
            lists = Wisp.ask(id, "set_server_player", json("list" to list, "name" to name, "add" to add))
            val known = name.replace(' ', '_')
            if (add && lists["waiting"].all.any { it["list"].text == list && it["name"].text.equals(known, true) }) Wisp.say("Ask ${playerLabel(name)} to join now. They're turned away once, then let in.")
        }
    }
    Page(if (id.computer == Here.ID) "Players" else "Players and roles", server["name"].text) {
        if (doing.on && doing.players.isNotEmpty()) {
            Heading("Playing now")
            Frame { doing.players.forEach { one -> Line(playerLabel(one), null, Modifier.row { player = one }, lead = { Face(one) }) { Pic("i-more", Modifier.size(22.dp)) } } }
        }
        Heading("Who gets in")
        Frame {
            Switch("Only people on the list", if (id.computer == Here.ID) "Add a friend's Minecraft name here before they join." else "Friends who join through Wisp are added by themselves.", server["whitelist"].on) { on ->
                go { if (Wisp.attempt { Wisp.ask(id, "set_server_properties", json("values" to listOf(listOf("white-list", "$on")))) }) Wisp.readServers(id.computer) }
            }
        }
        val knocks = server["phonePlay"]["knocks"].texts
        if (knocks.isNotEmpty() && server["whitelist"].on) {
            Heading("At the door")
            Frame { knocks.forEach { one -> Offer(playerLabel(one), "Tried to join on a phone", "Let in", lead = { Face(one, size = 34.dp) }) { set("whitelist", one, true) } } }
        }
        AddPlayer(server["phonePlay"].exists) { set("whitelist", it, true) }
        if (!lists.exists) return@Page Waiting()
        if (lists["whitelist"].all.isNotEmpty()) Frame { gradually(lists["whitelist"].all, 12).forEach { one -> one["name"].text.let { name -> Offer(playerLabel(name), playsOn(name), "Take off", lead = { Face(name, size = 34.dp) }) { set("whitelist", name, false) } } } }
        if (id.computer == Here.ID) {
            Heading("Operators")
            Small("They may do everything in the game: commands, game modes, sending people out.", Modifier.padding(bottom = 10.dp))
            AddLine("Minecraft name") { set("ops", it, true) }
            if (lists["ops"].all.isNotEmpty()) Frame { lists["ops"].all.forEach { one -> one["name"].text.let { name -> Offer(name, null, "Take away", lead = { Face(name, size = 34.dp) }) { set("ops", name, false) } } } }
        } else Heading("Roles")
        if (id.computer != Here.ID) Frame {
            roles["roles"].all.forEach { role ->
                val who = roles["members"].all.filter { it["role"] == role["id"] }.joinToString(", ") { playerLabel(it["name"].text) }.ifEmpty { "Nobody" }
                Door("i-lantern", role["name"].text, "$who. ${Powers.words(role["powers"].texts)}", Route.Role(id, role["id"].text))
            }
            Line("New role", null, Modifier.row { adding = true }, lead = { Pic("i-plus", Modifier.padding(horizontal = 4.dp).size(26.dp)) })
        }
        if (lists["banned"].all.isNotEmpty()) {
            Heading("Banned")
            Frame { lists["banned"].all.forEach { one -> one["name"].text.let { name -> Offer(playerLabel(name), playsOn(name), "Let back in", lead = { Face(name, size = 34.dp) }) { set("banned", name, false) } } } }
        }
    }
    ClothSheet(player, { player = null }) { PlayerSheet(id, it) { player = null } }
    ClothSheet(adding, { adding = false }) {
        SheetTitle("New role", "Give it a name, then pick what it may do.")
        Field("Name, like Builder", roleName, { roleName = it }, names = false)
        Press("Make it", modifier = Modifier.padding(top = 14.dp).fillMaxWidth(), enabled = roleName.isNotBlank()) {
            val name = roleName.trim()
            adding = false
            roleName = ""
            saveRoles(id, roles["roles"].all + json("id" to name.lowercase().filter { it.isLetterOrDigit() } + (100..999).random(), "name" to name, "powers" to emptyList<String>()))
        }
    }
}

/** A player's name as people know it: a phone player's gamertag, without what the server needs. */
fun playerLabel(name: String) = if (name.startsWith(".")) name.drop(1).replace('_', ' ') else name

private fun playsOn(name: String) = if (name.startsWith(".")) "Plays on a phone" else null

/** Where someone's name goes, and whether they play on a phone: those are found by their gamertag. */
@Composable
private fun AddPlayer(phones: Boolean, add: (String) -> Unit) {
    var onPhone by remember { mutableStateOf(false) }
    val tag = phones && onPhone
    if (phones) Frame(Modifier.padding(top = 10.dp)) { Switch("They play on a phone or tablet", null, onPhone) { onPhone = it } }
    AddLine(if (tag) "Their gamertag" else "Minecraft name") { add(if (tag && !it.startsWith(".")) ".$it" else it) }
}

private fun saveRoles(id: ServerID, roles: List<JSON>) = go { Wisp.attempt { Wisp.take(Wisp.ask(id, "set_server_roles", json("roles" to roles)), id) } }

@Composable
fun RolePage(id: ServerID, role: String) {
    val server = Wisp.server(id)
    val roles = server["roles"]["roles"].all
    val mine = roles.firstOrNull { it["id"].text == role } ?: JSON.Null
    val members = server["roles"]["members"].all.filter { it["role"].text == role }
    Page(mine["name"].text, "Role on ${server["name"].text}") {
        Heading("Who has it")
        Frame {
            if (members.isEmpty()) Line("Nobody yet")
            members.forEach { one -> one["name"].text.let { name -> Offer(playerLabel(name), playsOn(name), "Take away", lead = { Face(name, size = 34.dp) }) { go { Wisp.setMember(id, name, null) } } } }
        }
        AddPlayer(server["phonePlay"].exists) { go { Wisp.setMember(id, it, role) } }
        Heading("What it may do")
        Frame {
            Powers.all.forEach { (power, name) ->
                Switch(name, on = power in mine["powers"].texts) { on ->
                    val powers = mine["powers"].texts - power + if (on) listOf(power) else emptyList()
                    saveRoles(id, roles.map { if (it["id"].text == role) it.with("powers" to powers) else it })
                }
            }
        }
        if (server["roles"]["levelsOnly"].on) Small("Plain Minecraft only knows levels of power, so a role here gets the closest level.")
        Press("Delete this role", Kind.Danger, Modifier.padding(top = 26.dp).fillMaxWidth()) {
            Wisp.question = Question("Delete ${mine["name"].text}?", "People who have it lose its powers.", "Delete it", "Keep it") {
                saveRoles(id, roles.filter { it["id"].text != role })
                Wisp.back()
            }
        }
    }
}

private val mono = TextStyle(fontSize = 12.5.sp, fontFamily = FontFamily.Monospace, lineHeight = 17.sp)

@Composable
fun Console(id: ServerID) {
    var command by remember { mutableStateOf("") }
    var read by remember { mutableStateOf(false) }
    val on = Doing(Wisp.server(id)).on
    val lines = Wisp.console[id.id].orEmpty()
    LaunchedEffect(id) {
        if (id.id !in Wisp.console) Wisp.console[id.id] = emptyList()
        Wisp.attempt { Wisp.console[id.id] = Wisp.ask(id, "get_server_console").all }
        read = true
    }
    DisposableEffect(id) { onDispose { Wisp.console.remove(id.id) } }
    Column(Modifier.fillMaxSize().inked().statusBarsPadding().navigationBarsPadding().imePadding()) {
        TopLine("Console", Wisp.server(id)["name"].text)
        Box(Modifier.weight(1f)) {
            if (lines.isEmpty() && !read) Waiting(Modifier.align(Alignment.Center))
            else if (lines.isEmpty()) Empty("g-sleep", "Quiet so far", "What the server says shows up here once it runs.", Modifier.align(Alignment.Center).padding(horizontal = 24.dp))
            // From the bottom up, so the newest line stays in view.
            else SelectionContainer {
                LazyColumn(Modifier.fillMaxSize().padding(horizontal = 16.dp), reverseLayout = true) {
                    items(lines.size) { back ->
                        val line = lines[lines.size - 1 - back]
                        val color = when (line["level"].text) { "warn", "wisp" -> Ink.amber; "error" -> Ink.emberSoft; "input" -> Ink.cream; else -> Color(0xFFD9C3A3) }
                        Text(line["text"].text, Modifier.fillMaxWidth().padding(vertical = 1.dp), style = mono, color = color)
                    }
                }
            }
        }
        WriteBar(if (on) "Type a command" else "Start it to type commands", command, { command = it }, Modifier.padding(horizontal = 12.dp, vertical = 8.dp), enabled = on) {
            val said = command.trim().removePrefix("/")
            if (said.isNotEmpty()) {
                command = ""
                Feel.play(Cue.Send)
                go { Wisp.attempt { Wisp.ask(id, "send_server_command", json("command" to said)) } }
            }
        }
    }
}
