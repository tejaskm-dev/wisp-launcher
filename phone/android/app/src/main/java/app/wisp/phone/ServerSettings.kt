package app.wisp.phone

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.text.NumberFormat
import kotlinx.coroutines.delay

private fun pairs(found: JSON) = found.all.associate { it.all.firstOrNull()?.text.orEmpty() to it.all.lastOrNull()?.text.orEmpty() }

@Composable
fun ServerSettings(id: ServerID) {
    var properties by remember { mutableStateOf(mapOf<String, String>()) }
    var most by remember { mutableFloatStateOf(0f) }
    var fence by remember { mutableStateOf(JSON.Null) }
    var memory by remember { mutableStateOf<Float?>(null) }
    val server = Wisp.server(id)
    val doing = Doing(server)
    val gets = server["effectiveMemoryMb"].double.toFloat()
    LaunchedEffect(id) {
        Wisp.attempt { properties = pairs(Wisp.ask(id, "get_server_properties")) }
        most = ((Wisp.quiet { Wisp.ask(id.computer, "get_system_memory") }?.double ?: 0.0) * 0.75 / 512).toInt() * 512f
        fence = Wisp.quiet { Wisp.ask(id, "get_fence", json("whose" to "server")) } ?: JSON.Null
    }
    LaunchedEffect(gets) { memory = null }
    fun change(what: String, value: Any) = go { Wisp.act(id, "update_hosted_server", json("changes" to json(what to value))) }
    fun write(key: String, value: String) = go { if (Wisp.attempt { properties = pairs(Wisp.ask(id, "set_server_properties", json("values" to listOf(listOf(key, value))))) }) Wisp.readServers(id.computer) }
    @Composable fun choice(key: String, title: String, vararg options: String) { properties[key]?.let { now -> Pick(title, options.map { it to it.replaceFirstChar(Char::uppercase) }, now) { write(key, it) } } }
    @Composable fun number(key: String, title: String, sub: String? = null) { properties[key]?.let { now -> Fill(title, now, sub, number = true) { write(key, it) } } }
    @Composable fun flag(key: String, title: String, sub: String? = null) { properties[key]?.let { now -> Switch(title, sub, now == "true") { write(key, "$it") } } }
    Page("Settings", server["name"].text) {
        if (doing.on) Small("The server is on, so most of these count once it restarts.")
        Heading("The game")
        Frame {
            Fill("Name", server["name"].text) { if (it.isNotEmpty()) change("name", it) }
            choice("difficulty", "Difficulty", "peaceful", "easy", "normal", "hard")
            choice("gamemode", "Game mode for new players", "survival", "creative", "adventure", "spectator")
            number("max-players", "Most players at once")
            flag("pvp", "Players can hurt each other")
            flag("hardcore", "Hardcore")
            flag("allow-flight", "Allow flying", "Some mods need it.")
            number("view-distance", "View distance", if (id.computer == Here.ID) "In chunks. Less is easier on this phone." else "In chunks. Less is easier on the computer.")
            number("simulation-distance", "Simulation distance", "In chunks.")
            number("spawn-protection", "Spawn protection", "In blocks around the start.")
            number("server-port", "Port")
            Door("i-folder", "Every other setting", "All of server.properties", Route.AllSettings(id))
        }
        Heading("Running it")
        Frame {
            Column {
                val gb = NumberFormat.getInstance().apply { maximumFractionDigits = 1 }.format((memory ?: gets) / 1024)
                val auto = server["automaticMemory"].on
                Switch("Pick memory by itself", "It gets $gb GB now", auto) { if (it) change("automaticMemory", true) else change("memoryMb", gets) }
                if (!auto && most > 1024) Slider(
                    minOf(memory ?: gets, most), { memory = Math.round(it / 512) * 512f }, Modifier.padding(start = 9.dp, end = 9.dp, bottom = 10.dp), valueRange = 1024f..most, onValueChangeFinished = { memory?.let { Feel.play(Cue.Tick); change("memoryMb", it) } },
                    colors = SliderDefaults.colors(Ink.amber, Ink.amber, inactiveTrackColor = Ink.line),
                )
            }
            if (id.computer != Here.ID) Switch("Start with Wisp", "Comes on when Wisp opens on the computer.", server["startWithWisp"].on) { change("startWithWisp", it) }
            Pick("Restart by itself", listOf("0" to "Never", "6" to "Every 6 h", "12" to "Every 12 h", "24" to "Every day"), "${server["restartEveryHours"].int}", "Players are warned first.") { change("restartEveryHours", it.toInt()) }
            if (fence["works"].on) Switch("Mods can't read your files", "Keeps the server inside its own folder.", fence["on"].on) { on -> go { Wisp.attempt { fence = Wisp.ask(id, "set_fence", json("whose" to "server", "on" to on)) } } }
            if (id.computer != Here.ID) Pick("Java", listOf("0" to "By itself", "8" to "8", "17" to "17", "21" to "21", "25" to "25"), "${server["javaMajor"].int}") { change("javaMajor", it.toInt()) }
            Switch("Smoother memory use", "Aikar's flags, for servers with many players.", server["aikarFlags"].on) { change("aikarFlags", it) }
            Fill("Extra Java options", server["jvmArgs"].text, "Only if you know what they do.") { change("jvmArgs", it) }
        }
        Press("Delete this server", Kind.Danger, Modifier.padding(top = 28.dp).fillMaxWidth(), enabled = !doing.awake && Wisp.here(id)) {
            val name = server["name"].text
            Wisp.question = Question("Delete $name?", if (id.computer == Here.ID) "Its world, settings and backups are deleted from this phone for good." else "Its world and settings go to the Trash on ${Wisp.computer(id.computer)?.name ?: "the computer"}.", "Delete it", "Keep it") {
                go {
                    if (Wisp.attempt { Wisp.ask(id, "delete_hosted_server") }) {
                        Wisp.say(if (id.computer == Here.ID) "$name is gone" else "$name is in the Trash")
                        Wisp.paths = Wisp.paths + (Wisp.tab to emptyList())
                        Wisp.readServers(id.computer)
                        if (id.computer == Here.ID) Wisp.quiet { Wisp.take(Engine.call("computers")) }
                    }
                }
            }
        }
        if (doing.awake) Small("Stop it first to delete it.")
    }
}

@Composable
fun AllSettings(id: ServerID) {
    var all by remember { mutableStateOf(listOf<JSON>()) }
    var query by remember { mutableStateOf("") }
    LaunchedEffect(id) { Wisp.attempt { all = Wisp.ask(id, "get_server_properties").all } }
    fun write(key: String, value: String) = go { Wisp.attempt { all = Wisp.ask(id, "set_server_properties", json("values" to listOf(listOf(key, value)))).all } }
    Page("Every setting", Wisp.server(id)["name"].text) {
        Field("Find one", query, { query = it }, Modifier.padding(vertical = 10.dp))
        if (all.isEmpty()) return@Page Waiting()
        val found = all.filter { query.isBlank() || query.trim().lowercase() in it.all.first().text }
        if (found.isEmpty()) return@Page Empty("g-map", "No setting by that name")
        Frame {
            gradually(found, 10).forEach { pair ->
                val name = pair.all.firstOrNull()?.text.orEmpty()
                val now = pair.all.lastOrNull()?.text.orEmpty()
                key(name) {
                    if (now == "true" || now == "false") Switch(name, on = now == "true") { write(name, "$it") }
                    else Fill(name, now, number = now.toLongOrNull() != null) { write(name, it) }
                }
            }
        }
    }
}

private val minecraftName = Regex("[A-Za-z0-9_]{3,16}")

private class Kindly(val id: String, val name: String, val about: String, val icon: String)

private val kinds = listOf(
    Kindly("vanilla", "Vanilla", "Plain Minecraft. Anyone can join.", "i-globe"), Kindly("paper", "Paper", "Plugins, and quick. Phones can join too.", "i-server"), Kindly("fabric", "Fabric", "Mods. Friends get them through Wisp.", "i-mods"),
    Kindly("neoforge", "NeoForge", "Mods, for the big packs.", "i-crate"), Kindly("purpur", "Purpur", "Paper, with more to set.", "i-server"), Kindly("folia", "Folia", "Plugins, for many players at once.", "i-server"), Kindly("spigot", "Spigot", "Plugins, the classic.", "i-server"), Kindly("forge", "Forge", "Mods, for older packs.", "i-crate"), Kindly("quilt", "Quilt", "Mods, close to Fabric.", "i-mods"),
)

/** What this phone runs: the kinds tried on one. */
val hereKinds = setOf("vanilla", "paper", "purpur", "fabric")

/** Why there's nothing to see yet of a server you help run. Whether its host is there is known before they answer. */
@Composable
private fun Away(server: JSON, through: Computer?, problem: String?) {
    val host = server["hostName"].text
    var slow by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { delay(2500); slow = true }
    when {
        through?.way == "off" -> Empty("g-sleep", "${through.name} is off", "Wisp there asks $host for you. Turn it on and open Wisp.")
        Wisp.hostOn(server) == false -> {
            val friend = Wisp.friends["friends"].all.firstOrNull { it["code"].text == server["host"].text }
            val seen = friend?.get("lastSeen")?.date
            Empty("g-sleep", "$host isn't on right now", "This server is on their computer, so it can be reached once Wisp is open there." + (seen?.let { " They were last here ${agoSaid(it)}." } ?: ""))
            if (friend != null) Press("Write to $host", Kind.Wood, Modifier.padding(top = 14.dp).fillMaxWidth()) { Wisp.open(Route.Chat("friend:${server["host"].text}")) }
            Small("It shows up here by itself when they're back.", Modifier.padding(top = 4.dp))
        }
        problem != null -> { Empty("g-sleep", "Can't open it yet", problem); Small("Still trying.") }
        else -> { Waiting(); if (slow) Text("Asking $host's computer", Modifier.fillMaxWidth(), style = fig(15, color = Ink.soft).copy(textAlign = TextAlign.Center)) }
    }
}

/** A new server on one of the computers, or on this phone. */
@Composable
fun NewServer(first: String) {
    var computer by remember { mutableStateOf(first) }
    var name by remember { mutableStateOf("") }
    var runs by remember { mutableStateOf("vanilla") }
    var version by remember { mutableStateOf("") }
    var versions by remember { mutableStateOf(listOf<String>()) }
    var setups by remember { mutableStateOf(listOf<JSON>()) }
    var setup by remember { mutableStateOf<JSON?>(null) }
    var world by remember { mutableStateOf<JSON?>(null) }
    var everywhere by remember { mutableStateOf(true) }
    // Not every Wisp can get an address by itself.
    var playit by remember { mutableStateOf(false) }
    var agreed by remember { mutableStateOf(false) }
    var pickingWorld by remember { mutableStateOf(false) }
    var making by remember { mutableStateOf(false) }
    val here = computer == Here.ID
    val me = Wisp.friends["profile"]["name"].text
    var owner by remember { mutableStateOf(if (minecraftName.matches(me)) me else "") }
    val askToNotify = rememberNotifyAsk()
    val software = runs in listOf("paper", "purpur", "folia", "spigot")
    LaunchedEffect(computer, runs) {
        Wisp.attempt {
            val found = if (software) Wisp.ask(computer, "get_server_software_versions", json("software" to runs)).texts else Wisp.ask(computer, "get_versions")["versions"].all.filter { it["kind"].text == "release" }.map { it["id"].text }
            versions = found.take(60)
            if (version !in versions) version = versions.firstOrNull().orEmpty()
        }
    }
    LaunchedEffect(computer) { playit = Wisp.quiet { Wisp.ask(computer, "get_playit") }?.get("builtIn")?.on == true }
    LaunchedEffect(computer) { setups = Wisp.quiet { Wisp.ask(computer, "get_home")["instances"].all }.orEmpty() }
    fun make() {
        making = true
        if (here) askToNotify()
        val mine = setup
        val software = if (mine == null && software) runs else null
        go {
            Wisp.attempt {
                val made = Wisp.ask(computer, "create_hosted_server", json("request" to json(
                    "name" to name.trim(), "gameVersion" to (mine?.get("gameVersion")?.text ?: version), "loader" to (mine?.get("loader")?.text ?: if (software != null) "vanilla" else runs), "loaderVersion" to mine?.get("loaderVersion"), "instanceId" to mine?.get("id"),
                    "world" to world?.let { json("instanceId" to it["instanceId"], "folder" to it["folder"]) }, "properties" to emptyList<String>(), "eula" to agreed, "software" to software, "public" to everywhere, "listIcon" to null, "owner" to owner.trim().ifEmpty { null },
                )))
                if (here) Wisp.take(Engine.call("computers"))
                Wisp.add(computer, made)
                Wisp.readServers(computer)
                Wisp.say("${made["name"].text} is made")
                Wisp.paths = Wisp.paths + (Wisp.tab to listOf(Route.Server(ServerID(computer, made["id"].text))))
            }
            making = false
        }
    }
    @Composable fun choice(title: String, about: String, on: Boolean, icon: @Composable () -> Unit, press: () -> Unit) = Line(title, about, Modifier.row(press = press), lead = icon) { Lantern(on, 20.dp, Modifier.alpha(if (on) 1f else 0.35f)) }
    Page("New server") {
        Heading("Name")
        Field("What friends will call it", name, { name = it }, names = false)
        val on = Wisp.computers.filter { it.reachable && !it.isHere }.map { it.id to it.name } + if (Here.can) listOf(Here.ID to "This phone") else emptyList()
        if (on.size > 1 || here) {
            Heading("Where")
            Frame {
                if (on.size > 1) Pick("Runs on", on, computer) { computer = it; world = null; setup = null; if (it == Here.ID && runs !in hereKinds) runs = "vanilla" }
                if (here) Line("This phone is the server", "It has to stay on, and it gets warm and uses battery, so keep it plugged in. Good for a few friends. The first start downloads about 200 MB.", lines = 6, lead = { Pic("i-server", Modifier.size(34.dp)) })
            }
        }
        if (here) {
            Heading("You in the game")
            Field("Your Minecraft name", owner, { owner = it })
            Small("So you're on its list and may do everything on it.")
        }
        Heading("What it runs")
        Frame { kinds.filter { !here || it.id in hereKinds }.forEach { kind -> choice(kind.name, if (here && kind.id == "paper") "Plugins, and quick." else kind.about, setup == null && runs == kind.id, { Pic(kind.icon, Modifier.size(34.dp)) }) { runs = kind.id; setup = null } } }
        if (setups.isNotEmpty()) {
            Heading("Or one of your setups, with its mods")
            Frame { gradually(setups).forEach { one -> key(one["id"].text) { choice(one["name"].text, "${Doing.loader(one["loader"].text)} ${one["gameVersion"].text}", setup?.get("id") == one["id"], { Sent(one["icon"].some, "i-crate", 36.dp) }) { setup = one } } } }
        }
        Heading("The rest")
        Frame {
            if (setup == null) Pick("Minecraft", versions.map { it to it }, version) { version = it }
            if (!here) Line(world?.get("name")?.text ?: "A new world", if (world == null) "Or use one of yours" else "A copy of it goes on the server", Modifier.row { pickingWorld = true }) { Chevron() }
            if (playit) Switch("Friends can join from anywhere", "Wisp gets it a free address through playit.gg.", everywhere) { everywhere = it }
            Switch("I agree to Minecraft's EULA", "Mojang's rules for running a server.", agreed) { agreed = it }
        }
        WebLink("Read the EULA on minecraft.net", "https://www.minecraft.net/eula", Modifier.padding(top = 6.dp))
        Press(if (making) "Making it" else "Make the server", modifier = Modifier.padding(top = 20.dp).fillMaxWidth(), enabled = !making && agreed && name.isNotBlank() && (!here || owner.isBlank() || minecraftName.matches(owner.trim())) && (setup != null || version.isNotEmpty())) { make() }
    }
    ClothSheet(pickingWorld, { pickingWorld = false }) {
        if (world != null) Press("Use a new world", Kind.Wood, Modifier.padding(bottom = 14.dp).fillMaxWidth()) { world = null; pickingWorld = false }
        PickWorld(computer, "Which world?", "A copy goes on the server. Yours stays as it is.") { world = it; pickingWorld = false }
    }
}

/** A friend's server you were given a role on. */
@Composable
fun Moderate(computer: String, server: JSON) {
    var view by remember { mutableStateOf(JSON.Null) }
    var problem by remember { mutableStateOf<String?>(null) }
    var command by remember { mutableStateOf("") }
    suspend fun ask(vararg action: Pair<String, Any?>) = Wisp.ask(computer, "moderate_server", json("host" to server["host"], "serverId" to server["serverId"], "action" to json(*action)))
    fun act(vararg action: Pair<String, Any?>) = go { Wisp.attempt { view = ask(*action) } }
    val through = Wisp.computer(computer)
    // Asked again at once when they come back, or the computer that asks does.
    LaunchedEffect(server, Wisp.hostOn(server), through?.reachable) {
        while (true) {
            try { view = ask("kind" to "look"); problem = null } catch (said: Said) { if (!view.exists) problem = said.message }
            delay(8000)
        }
    }
    val powers = (view["powers"].texts.ifEmpty { server["powers"].texts }).toSet()
    fun can(power: String) = power in powers || ("operator" in powers && !power.startsWith("wisp-"))
    val on = view["state"].text == "running"
    Page(server["serverName"].text, "${server["hostName"].text}'s, you're ${server["role"].text}") {
        if (!view.exists) return@Page Away(server, through, problem)
        Row(Modifier.padding(top = 14.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            Lantern(on, 20.dp)
            Text(if (on) "On, ${view["players"].all.size} of ${view["maxPlayers"].int} playing" else Doing(view).words(), style = fig(16))
        }
        if (can("wisp-power")) Row(Modifier.padding(top = 14.dp), Arrangement.spacedBy(10.dp)) {
            if (on) {
                Press("Restart", Kind.Wood, Modifier.weight(1f)) { act("kind" to "restart") }
                Press("Stop", Kind.Danger, Modifier.weight(1f)) { act("kind" to "stop") }
            } else Press("Start", modifier = Modifier.weight(1f)) { act("kind" to "start") }
        }
        Heading("Playing now")
        Frame {
            if (view["players"].all.isEmpty()) Line("Nobody")
            view["players"].texts.forEach { one ->
                Line(one, lead = { Face(one, size = 36.dp) }) {
                    if (can("kick")) Press("Kick", Kind.Wood, small = true) { act("kind" to "kick", "name" to one) }
                    if (can("ban")) Press("Ban", Kind.Danger, small = true) { act("kind" to "ban", "name" to one) }
                }
            }
        }
        if (can("whitelist")) {
            Heading("Who gets in")
            AddLine("Minecraft name") { act("kind" to "whitelist", "name" to it, "add" to true) }
            if (view["whitelist"].all.isNotEmpty()) Frame { view["whitelist"].texts.forEach { one -> Offer(one, null, "Take off") { act("kind" to "whitelist", "name" to one, "add" to false) } } }
        }
        if (can("ban") && view["banned"].all.isNotEmpty()) {
            Heading("Banned")
            Frame { view["banned"].texts.forEach { one -> Offer(one, null, "Let back in") { act("kind" to "pardon", "name" to one) } } }
        }
        if (can("wisp-console")) {
            Heading("Console")
            Text(view["console"].texts.takeLast(40).joinToString("\n"), Modifier.padding(bottom = 10.dp), style = TextStyle(Ink.soft, 12.sp, fontFamily = FontFamily.Monospace, lineHeight = 17.sp))
            WriteBar("Type a command", command, { command = it }) { if (command.isNotBlank()) { act("kind" to "command", "command" to command.trim()); command = "" } }
        }
    }
}
