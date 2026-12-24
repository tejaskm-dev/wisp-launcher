package app.wisp.phone

import android.annotation.SuppressLint
import android.app.Application
import android.content.Context
import android.net.Uri
import android.text.format.DateFormat
import android.text.format.DateUtils
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import java.io.File
import java.util.Calendar
import java.util.Date
import java.util.Locale
import java.util.concurrent.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

enum class Tab { Home, Servers, Friends, You }

/** A server on one of the linked computers. */
@Immutable
data class ServerID(val computer: String, val id: String) {
    val key get() = "$computer/$id"
}

@Immutable
sealed interface Route {
    data class Server(val id: ServerID) : Route
    data class Players(val id: ServerID) : Route
    data class Role(val id: ServerID, val role: String) : Route
    data class Mods(val id: ServerID) : Route
    data class AddMods(val id: ServerID) : Route
    data class World(val id: ServerID) : Route
    data class Look(val id: ServerID) : Route
    data class WaysIn(val id: ServerID) : Route
    data class Settings(val id: ServerID) : Route
    data class AllSettings(val id: ServerID) : Route
    data class Console(val id: ServerID) : Route
    data class Spectate(val id: ServerID) : Route
    data class NewServer(val computer: String) : Route
    data class Moderate(val computer: String, val server: JSON) : Route
    data class Chat(val conversation: String) : Route
    data class Friend(val code: String) : Route
    data object App : Route
    data class Legal(val id: String) : Route

    /** Screens you write on have the bottom edge to themselves. */
    val hidesDock get() = this is Chat || this is Console || this is Spectate || this is AddMods || this is NewServer
}

@Immutable
data class Computer(val id: String, val name: String, val way: String) {
    val reachable get() = way == "direct" || way == "relayed"

    /** This phone, with servers of its own. */
    val isHere get() = id == Here.ID

    /** Its name inside a sentence. */
    val said get() = if (isHere) "this phone" else name
}

class Toast(val text: String, val bad: Boolean = false, val open: Route? = null)

class Question(val title: String, val text: String, val yes: String, val no: String = "Cancel", val danger: Boolean = true, val action: () -> Unit)

/** Everything the screens show, kept current by what the engine tells. */
@SuppressLint("StaticFieldLeak")
object Wisp {
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    lateinit var context: Context
        private set

    var ready by mutableStateOf(false)
    var computers by mutableStateOf(listOf<Computer>())
        private set

    /** By computer, in the computer's own order. */
    var servers by mutableStateOf(mapOf<String, List<JSON>>())
        private set
    val helping = mutableStateMapOf<String, List<JSON>>()

    /** What happened, by the computer that told it. */
    private val newsBy = mutableStateMapOf<String, List<JSON>>()
    var friends by mutableStateOf(JSON.Null)
        private set

    /** Who you can be in Friends: one for every computer. */
    var accounts by mutableStateOf(listOf<JSON>())
        private set

    /** Who you are now. */
    val account get() = accounts.firstOrNull { it["now"].on } ?: JSON.Null

    /** Whether there's anyone else to be. */
    val several get() = accounts.size > 1

    /** Waiting for you where you aren't now. */
    val elsewhere get() = accounts.filter { !it["now"].on }.sumOf { it["waiting"].int }

    /** The account that lives on this phone, if there is one. */
    val own get() = accounts.firstOrNull { it["own"].on } ?: JSON.Null

    /** Who you are now is this phone's own account. */
    val isOwn get() = account["own"].on

    /** Another computer is linked, not only this phone with servers of its own. */
    val linked get() = computers.any { !it.isHere }

    /** The engine said who you can be. */
    private var toldWho by mutableStateOf(false)

    /** Nobody yet: no computer, no servers here and no account. (Who you can be is only known a
     *  moment after the app opens, so what it was last time stands until then.) */
    val isNew get() = computers.isEmpty() && !Here.alone && !own.exists && (toldWho || !Taste.own)

    /** The servers friends host right now. */
    val hosted get() = friends["friends"].all.flatMap { friend -> friend["hosting"].all.map { FriendDoor(friend["name"].text, it) } }

    /** Picking who to be. */
    var choosing by mutableStateOf(false)

    /** Typing the gamertag this phone's own account goes by. */
    var naming by mutableStateOf(false)

    /** A friend's server you're about to join. */
    var door by mutableStateOf<FriendDoor?>(null)
    /** Asking friends over, from a chat. */
    var inviting by mutableStateOf<Inviting?>(null)
    /** An invite link that was opened: its code. */
    var invited by mutableStateOf<String?>(null)

    /** Adding a friend. */
    var adding by mutableStateOf(false)

    /** The Friends page is on its other side, the chats. */
    var chatting by mutableStateOf(false)
    val progress = mutableStateMapOf<String, JSON>()
    val console = mutableStateMapOf<String, List<JSON>>()

    /** Who's writing, by conversation. */
    val typing = mutableStateMapOf<String, String>()
    private val typed = HashMap<String, Job>()

    /** Goes up when messages changed, by conversation. */
    val said = mutableStateMapOf<String, Int>()

    /** Goes up when something about a server's ways in was written down. */
    var connections by mutableIntStateOf(0)

    private val tabNow = mutableStateOf(Tab.Home)
    private val pathsNow = mutableStateOf(mapOf<Tab, List<Route>>())
    var tab
        get() = tabNow.value
        set(value) {
            val was = tabNow.value
            tabNow.value = value
            if (was != value && paths[was].isNullOrEmpty()) saw(was)
        }
    var paths
        get() = pathsNow.value
        set(value) {
            val first = path.isEmpty()
            pathsNow.value = value
            if (first && path.isNotEmpty()) saw(tab)
        }
    var low by mutableStateOf(false)

    /** Goes up when a tab is pressed while it's open: its list goes back to the top. */
    var toTop by mutableIntStateOf(0)
    var toast by mutableStateOf<Toast?>(null)
    var question by mutableStateOf<Question?>(null)
    var linking by mutableStateOf(false)

    /** Telling Wisp's developers about someone. */
    var reporting by mutableStateOf<Reported?>(null)

    /** The policy or the terms, open over whatever asks to agree to them. */
    var policy by mutableStateOf<String?>(null)
    var joining by mutableStateOf<ServerID?>(null)

    private val reading = HashMap<String, Job>()

    /** The app is on screen. */
    var shown = false
        private set

    /** The links are dropped, so what comes in now says nothing about the computers. */
    private var resting = false
    private val saved get() = File(context.filesDir, "servers.json")

    val path get() = paths[tab].orEmpty()
    val hidesDock get() = path.lastOrNull()?.hidesDock == true

    // MARK: Starting

    fun start(app: Application) {
        if (ready) return
        context = app
        seen.read()
        tab = Taste.firstTab
        // What was last known shows at once; what's true now follows.
        runCatching { JSON.parse(saved.readText()).fields.mapValues { it.value.all } }.onSuccess { servers = it }
        val started = Engine.start(app) { event -> scope.launch(Dispatchers.Main) { heard(event) } }
        ready = true
        if (!started) say("Wisp couldn't start. Close it and open it again.", bad = true)
    }

    fun appeared() {
        shown = true
        scope.launch { wake() }
        Updates.appeared()
    }

    /** The app left the screen. A server that's waking up is waited for, so its widget can light up. */
    fun left() {
        shown = false
        if (path.isEmpty()) saw(tab)
        Updates.left()
        tellWidgets()
        scope.launch {
            waitFor(24_000) { shown || everyServer.none { computer(it.first.computer)?.reachable == true && Doing(it.second).busy } }
            if (shown) return@launch
            tellWidgets()
            sleep()
            Looker.later(context)
        }
    }

    suspend fun wake() {
        resting = false
        quiet { take(Engine.call("wake")) }
        readAccounts()
        readFriends()
        computers.filter { it.reachable }.forEach { readServers(it.id) }
    }

    private suspend fun sleep() {
        resting = true
        quiet { Engine.call("sleep") }
    }

    private suspend fun waitFor(most: Long, done: () -> Boolean) {
        val end = System.currentTimeMillis() + most
        while (!done() && System.currentTimeMillis() < end) delay(200)
    }

    /** Looks at how everything is without being on screen, and starts a server while it's at it. */
    suspend fun quietly(start: String? = null) {
        if (!shown) wake()
        val wanted = everyServer.firstOrNull { it.first.key == start }?.first
        waitFor(9_000) { if (wanted != null) computer(wanted.computer)?.reachable == true else computers.isNotEmpty() && computers.none { it.way == "looking" } }
        for (computer in computers) if (computer.reachable && (wanted == null || wanted.computer == computer.id)) {
            quiet { readNow(computer.id) }
        }
        if (wanted != null) {
            val server = server(wanted)
            if (server["eula"].on && !Doing(server).awake) act(wanted, "start_hosted_server")
        } else quiet { friends = Engine.call("friends") }
        tellWidgets()
        if (!shown) {
            waitFor(100_000) { shown || everyServer.none { Doing(it.second).busy } }
            tellWidgets()
            if (!shown) sleep()
        }
    }

    // MARK: Widgets

    private fun noted() {
        // Not while a computer is still being looked for: it would show as off for a moment.
        if (ready && !resting) soon("glance", 700) { if (!resting && computers.none { it.way == "looking" }) tellWidgets() }
    }

    /** Writes down what the widgets show, and has them draw it if it's news. */
    private fun tellWidgets() {
        if (!ready) return
        val now = Glance(
            servers = everyServer.map { (id, server) ->
                val computer = computer(id.computer)
                Glance.Server(id.key, computer?.name ?: "Your computer", server["name"].text, server["state"].text, server["players"].texts, computer?.reachable == true, server["eula"].on)
            },
            main = main?.key,
            friends = friends["friends"].all.sortedBy { Presence.rank(it) }.take(6).map {
                Glance.Friend(it["name"].text, it["profile"]["face"].some, it["status"]["state"].exists && it["status"]["state"].text != "offline", Presence.words(it))
            },
            friendsOn = friends["enabled"].on,
            waiting = unread,
        )
        Glance.write(context, now)
    }

    /** A link into the app, from a widget or from a computer's code. */
    fun visit(link: Uri) {
        if (link.scheme != "wisp") return
        val parts = link.pathSegments
        when (link.host) {
            "link" -> if (parts.isEmpty()) linking = true else scope.launch { link(link.toString()) }
            "invite" -> {
                val code = Links.code(link.toString()) ?: return
                linking = false
                question = null
                invited = code
            }
            "friends" -> {
                linking = false
                paths = paths + (Tab.Friends to emptyList())
                chatting = parts.firstOrNull() == "chats"
                tab = Tab.Friends
            }
            "server", "join" -> {
                if (parts.size < 2) return
                val id = ServerID(parts[0], parts[1])
                if (!server(id).exists) return
                linking = false
                question = null
                paths = paths + (Tab.Servers to emptyList())
                open(Route.Server(id), Tab.Servers)
                // A page of the server, by name.
                when (parts.getOrNull(2)) {
                    "players" -> Route.Players(id)
                    "mods" -> Route.Mods(id)
                    "add-mods" -> Route.AddMods(id)
                    "world" -> Route.World(id)
                    "look" -> Route.Look(id)
                    "ways-in" -> Route.WaysIn(id)
                    "settings" -> Route.Settings(id)
                    "all-settings" -> Route.AllSettings(id)
                    "console" -> Route.Console(id)
                    "role" -> parts.getOrNull(3)?.let { Route.Role(id, it) }
                    else -> null
                }?.let { open(it) }
                if (link.host == "join") joining = id
            }
        }
    }

    // MARK: What the engine tells

    private fun heard(event: JSON) {
        val computer = event["computer"].text
        val payload = event["payload"]
        when (event["name"].text) {
            "way", "unlinked" -> {
                soon("computers") { quiet { take(Engine.call("computers")) }; readAccounts() }
                if (payload.text == "direct" || payload.text == "relayed") {
                    readServers(computer)
                    readFriends()
                }
            }
            "update" -> Updates.done = payload["done"].long
            "hosting" -> {
                val id = payload["serverId"].text
                when (payload["kind"].text) {
                    "progress" -> {
                        progress[id] = payload["update"]
                        if (computer == Here.ID) Here.follow()
                    }
                    "players" -> change(ServerID(computer, id)) { it.with("players" to payload["players"]) }
                    "lines" -> console[id]?.let { console[id] = (it + payload["lines"].all).takeLast(1500) }
                    "failed", "fixed" -> {
                        say(payload["message"].text, bad = payload["kind"].text == "failed")
                        readServers(computer)
                    }
                    else -> readServers(computer)
                }
            }
            "missed" -> {
                readServers(computer)
                readFriends()
                connections++
            }
            "accounts" -> readAccounts()
            "friends" -> readFriends()
            "chats", "social", "server-chats" -> {
                readFriends()
                said.keys.toList().forEach { said[it] = said.getValue(it) + 1 }
            }
            "chat" -> {
                val conversation = payload.some ?: payload["conversation"].text
                said[conversation] = (said[conversation] ?: 0) + 1
                typing.remove(conversation)
                readFriends()
            }
            "typing" -> {
                val conversation = payload["conversation"].text
                typing[conversation] = payload["name"].text
                typed.remove(conversation)?.cancel()
                typed[conversation] = scope.launch { delay(5000); typing.remove(conversation) }
            }
            "said" -> if (Taste.signs) say("${payload["name"].text}: ${payload["text"].text}", open = Route.Chat(payload["conversation"].text), cue = Cue.Chime)
            "connections" -> connections++
            "notification" -> {
                val item = payload["notification"].let { if (it.exists) it else payload }
                // Messages are shown as they arrive.
                if (item["title"].some != null && item["category"].text != "messages") say(item["title"].text, cue = Cue.Chime)
                readNews(computer)
            }
        }
    }

    private fun put(computer: String, list: List<JSON>) = put(servers + (computer to list))

    /** A server that came up rings its bell, and one that went to sleep gets the drum. */
    private fun put(now: Map<String, List<JSON>>) {
        val was = servers
        servers = now
        if (shown) for ((computer, list) in now) for (server in list) {
            val before = was[computer]?.firstOrNull { it["id"] == server["id"] }?.get("state")?.text ?: continue
            val state = server["state"].text
            if (before == state) continue
            when {
                state == "running" && (before == "starting" || before == "preparing") -> Feel.play(Cue.Bell)
                state == "stopped" && before == "stopping" -> Feel.play(Cue.Drum)
                state == "crashed" -> Feel.play(Cue.Wrong)
            }
        }
        if (now[Here.ID].orEmpty().isNotEmpty() || was[Here.ID].orEmpty().isNotEmpty()) Here.follow()
        noted()
    }

    /** Where a new server goes unless another place is picked: a computer that's on, or this phone. */
    val makesOn get() = computers.firstOrNull { it.reachable && !it.isHere }?.id ?: if (Here.can) Here.ID else null

    fun take(found: JSON) {
        computers = found.all.map { Computer(it["id"].text, it["name"].text, it["way"].text) }
        if (servers.keys.any { known -> computers.none { it.id == known } }) servers = servers.filterKeys { known -> computers.any { it.id == known } }
        newsBy.keys.filter { known -> computers.none { it.id == known } }.forEach { newsBy.remove(it) }
        noted()
    }

    /** One at a time, and what comes in while waiting counts as the same. */
    private fun soon(what: String, after: Long = 120, work: suspend () -> Unit) {
        if (what in reading) return
        reading[what] = scope.launch {
            delay(after)
            reading.remove(what)
            work()
        }
    }

    suspend fun readNow(computer: String) = put(computer, ask(computer, "get_hosted_servers").all)

    fun readServers(computer: String) {
        soon("servers $computer") {
            val found = quiet { ask(computer, "get_hosted_servers") } ?: return@soon
            put(computer, found.all)
            found.all.forEach { if (it["state"].text == "running" || it["state"].text == "stopped") progress.remove(it["id"].text) }
            save()
            helping[computer] = quiet { ask(computer, "get_moderated_servers").all }.orEmpty()
        }
        readNews(computer)
    }

    private fun readNews(computer: String) = if (computer == Here.ID) Unit else soon("news $computer", 400) { quiet { newsBy[computer] = ask(computer, "get_notifications")["items"].all } }

    fun readAccounts() = soon("accounts") { quiet { takeAccounts(Engine.call("accounts")) } }

    private fun takeAccounts(found: JSON) {
        val was = account["computer"].some
        accounts = found.all
        toldWho = true
        if (Taste.own != own.exists) Taste.own = own.exists
        if (was == null || was == account["computer"].text) return
        // Chats and people that are open belong to who you were.
        paths = paths.mapValues { (_, path) -> path.takeWhile { it !is Route.Chat && it !is Route.Friend } }
        typing.clear()
        readFriends()
    }

    fun accountName(account: JSON) = account["name"].some ?: computer(account["computer"].text)?.name ?: "You"

    /** Becomes the player another computer has. */
    suspend fun become(one: JSON) = attempt {
        val now = Engine.call("account", json("computer" to one["computer"]))
        takeAccounts(now["accounts"])
        friends = now["friends"]
        noted()
        say("You're ${accountName(account)} now", cue = Cue.Bell)
    }

    /** Makes this phone's own account, and becomes it. */
    suspend fun makeOwn(found: JSON): Boolean {
        val first = !own.exists
        val name = found["name"].text
        return attempt {
            val now = Engine.call("make_account", json("name" to name, "face" to found["face"]))
            takeAccounts(now["accounts"])
            friends = now["friends"]
            noted()
            if (first) { chatting = false; tab = Tab.Friends }
            say(if (first) "You're $name. Now add a friend" else "You're $name now", cue = Cue.Bell)
        }
    }

    fun dropOwn() {
        val name = own["name"].text
        question = Question("Remove $name?", "Your friends and chats as $name are deleted from this phone, and friends see you leave. It can't be undone.", "Remove it", "Keep it") {
            scope.launch {
                attempt {
                    takeAccounts(Engine.call("forget_account"))
                    readFriends()
                    say("$name is gone from this phone")
                }
            }
        }
    }

    /** The friends of the account a server's computer has: only they can be asked over from there. */
    suspend fun friendsFor(server: ServerID): List<JSON> =
        if (!several || account["computer"].text == server.computer) friends["friends"].all else quiet { Engine.call("friends", json("computer" to server.computer))["friends"].all }.orEmpty()

    fun readFriends() = soon("friends") {
        quiet { friends = Engine.call("friends") }
        noted()
    }

    /** The same, for something that needs it now. */
    suspend fun freshFriends(): JSON {
        friends = Engine.call("friends")
        return friends
    }

    private suspend fun save() {
        val text = JSON.of(servers).sent
        withContext(Dispatchers.IO) { runCatching { saved.writeText(text) } }
    }

    // MARK: Servers

    suspend fun ask(computer: String, method: String, params: JSON = json()): JSON = Engine.call("ask", json("computer" to computer, "method" to method, "params" to params))

    /** Asks about one server: its id goes along. */
    suspend fun ask(server: ServerID, method: String, params: JSON = json()): JSON = ask(server.computer, method, params.with("id" to server.id))

    fun server(id: ServerID): JSON = servers[id.computer]?.firstOrNull { it["id"].text == id.id } ?: JSON.Null
    fun computer(id: String): Computer? = computers.firstOrNull { it.id == id }

    /** Whether the friend whose server you help run seems to be there. Null when that isn't known. */
    fun hostOn(server: JSON): Boolean? {
        friends["friends"].all.firstOrNull { it["code"].text == server["host"].text }?.let { return it["status"]["state"].text != "offline" || it["hosting"].all.isNotEmpty() }
        return if (server["hostOn"].exists) server["hostOn"].on else null
    }
    fun here(id: ServerID) = computer(id.computer)?.reachable == true

    val everyServer: List<Pair<ServerID, JSON>>
        get() = computers.flatMap { computer -> servers[computer.id].orEmpty().map { ServerID(computer.id, it["id"].text) to it } }

    /** The one Home is about: one that's on, or else the last one that was. */
    val main: ServerID?
        get() = everyServer.let { all -> (all.firstOrNull { here(it.first) && Doing(it.second).awake } ?: all.maxByOrNull { it.second["lastStarted"].double })?.first }

    fun change(id: ServerID, change: (JSON) -> JSON) {
        val list = servers[id.computer] ?: return
        put(id.computer, list.map { if (it["id"].text == id.id) change(it) else it })
    }

    fun add(computer: String, server: JSON) = put(computer, servers[computer].orEmpty() + server)

    /** Does something to a server and takes over what it says the server is now. */
    suspend fun act(id: ServerID, method: String, params: JSON = json(), done: String? = null) = attempt {
        val now = ask(id, method, params)
        if (now["state"].exists && now["id"].text == id.id) change(id) { now } else readServers(id.computer)
        if (done != null) say(done)
    }

    /** Runs something, and says why when it doesn't work. */
    suspend fun attempt(work: suspend () -> Unit): Boolean = try {
        work()
        true
    } catch (stopped: CancellationException) {
        throw stopped
    } catch (problem: Exception) {
        say(problem.message ?: "That didn't work. Try again.", bad = true)
        false
    }

    /** Runs something that may as well not work. */
    suspend fun <T> quiet(work: suspend () -> T): T? = try {
        work()
    } catch (stopped: CancellationException) {
        throw stopped
    } catch (_: Exception) {
        null
    }

    suspend fun friend(method: String, params: JSON = json(), done: String? = null) = attempt {
        Engine.call("friend", json("method" to method, "params" to params))
        readFriends()
        if (done != null) say(done)
    }

    suspend fun setMember(id: ServerID, name: String, role: String?) = attempt { take(ask(id, "set_server_member", json("name" to name, "role" to role, "friend" to null)), id) }

    /** What came of changing roles. */
    fun take(roles: JSON, id: ServerID) {
        if (roles["server"]["state"].exists) change(id) { roles["server"] }
        val added = roles["added"].texts
        say(if (roles["restart"].on) "Counts once the server restarts" else if (added.isEmpty()) "Done" else "Done, with ${added.joinToString(", ")} added")
    }

    // MARK: What was seen

    /** The newest news that was on screen, and the server invites that were, or were put away. A
     *  server invite is answered on the computer, so here it only stops asking. */
    private class Seen {
        private val store by lazy { context.getSharedPreferences("seen", Context.MODE_PRIVATE) }
        var news by mutableLongStateOf(0)
            private set
        var invites by mutableStateOf(setOf<String>())
            private set
        var away by mutableStateOf(setOf<String>())
            private set

        fun read() {
            news = store.getLong("news", 0)
            invites = store.getStringSet("invites", null).orEmpty().toSet()
            away = store.getStringSet("away", null).orEmpty().toSet()
        }

        fun news(until: Long) { news = until; store.edit { putLong("news", until) } }
        fun invites(more: List<String>) { if (!invites.containsAll(more)) { invites = invites + more; store.edit { putStringSet("invites", invites) } } }
        fun away(one: String) { away = away + one; store.edit { putStringSet("away", away) } }
    }

    private val seen = Seen()

    /** What happened that wasn't on screen yet. Messages show as chats. */
    val lately get() = newsBy.values.flatten().filter { !it["read"].on && it["category"].text != "messages" && it["at"].long > seen.news }.sortedByDescending { it["at"].long }
    val serverInvites get() = friends["serverInvites"].all.filter { mark(it) !in seen.away }

    private fun mark(invite: JSON) = "${invite["from"].text} ${invite["server"]["id"].text} ${invite["at"].long}"

    fun putAway(invite: JSON) = seen.away(mark(invite))

    /** A tab's first page was on screen and isn't anymore, so what it told about is seen: here, and
     *  on the computers. */
    private fun saw(page: Tab) {
        if (page != Tab.Home && page != Tab.Friends) return
        seen.invites(serverInvites.map(::mark))
        if (page != Tab.Home) return
        val until = lately.maxOfOrNull { it["at"].long } ?: return
        seen.news(until)
        computers.filter { it.reachable }.forEach { scope.launch { quiet { ask(it.id, "companion_seen", json("until" to until)) } } }
    }

    /** Friends' and servers' messages not read yet, and who waits for an answer. */
    val unread get() = unreadChats + waiting

    /** What was said that wasn't read: friends, your groups and servers. */
    val unreadChats: Int
        get() {
            val muted = friends["friends"].all.filter { it["muted"].on }.map { "friend:${it["code"].text}" }.toSet()
            val chats = friends["conversations"].all.filter { it["conversation"].text !in muted && !it["conversation"].text.startsWith("party:") }.sumOf { it["unread"].int }
            val servers = friends["serverChats"].all.filter { !it["muted"].on }.sumOf { it["unread"].int }
            return chats + servers + friends.groupsIn.sumOf { friends.chatOf(it)["unread"].int }
        }

    /** Friends who ask you something. */
    val waiting get() = friends["incoming"].all.size + friends["invites"].all.size + serverInvites.count { mark(it) !in seen.invites }

    // MARK: Getting around

    fun say(text: String, bad: Boolean = false, open: Route? = null, cue: Cue? = null) {
        if (text.isEmpty() || !shown) return
        toast = Toast(text, bad, open)
        Feel.play(cue ?: if (bad) Cue.Wrong else Cue.Done)
    }

    fun open(route: Route, tab: Tab? = null) {
        if (tab != null) this.tab = tab
        if (path.lastOrNull() == route) return
        paths = paths + (this.tab to path + route)
        low = false
        Feel.play(Cue.Open)
        // The sign about a chat goes once you're in it.
        if (toast?.open == route) toast = null
    }

    fun back() {
        if (path.isEmpty()) return
        paths = paths + (tab to path.dropLast(1))
        low = false
        Feel.play(Cue.Close)
    }

    /** Links from a pressed link: says how it went on a sign. */
    suspend fun link(code: String) = attempt { say("${computerFrom(code).name} is linked") }

    /** Links the computer a code is from. */
    suspend fun computerFrom(code: String): Computer {
        val made = Engine.call("link", json("code" to code.trim()))
        take(Engine.call("computers"))
        readServers(made["id"].text)
        readAccounts()
        readFriends()
        return computer(made["id"].text) ?: Computer(made["id"].text, made["name"].text, "direct")
    }
}

/** What a server is doing, in words. */
class Doing(private val server: JSON) {
    val state = server["state"].text
    val on get() = state == "running"
    val busy get() = state == "preparing" || state == "starting" || state == "stopping"
    val awake get() = on || busy
    val players get() = server["players"].texts

    fun words(progress: JSON? = null) = when (state) {
        "running" -> if (players.isEmpty()) "On, nobody playing" else "On, ${players.size} playing"
        "starting" -> "Waking up"
        "stopping" -> "Saving the world"
        "crashed" -> "Stopped by itself"
        "preparing" -> phase(progress ?: server["progress"])
        else -> "Asleep"
    }

    /** "Fabric 26.3", "Paper 1.21.4". */
    val runs get() = "${loader(server["software"].some ?: server["loader"].text)} ${server["gameVersion"].text}"
    val plugins get() = server["software"].exists

    /** Plain Minecraft takes neither mods nor plugins. */
    val plain get() = !plugins && server["loader"].text == "vanilla"

    companion object {
        fun phase(update: JSON) = when (update["phase"].text) {
            "downloading" -> update["totalBytes"].double.let { if (it > 0) "Downloading, ${(update["doneBytes"].double / it * 100).toInt()}%" else "Downloading" }
            "installing" -> "Setting up ${loader(update["loader"].text)}"
            "fixing" -> update["message"].some ?: "Fixing something"
            "saving" -> "Saving a copy first"
            else -> "Getting ready"
        }

        fun loader(name: String) = when (name) {
            "neoforge" -> "NeoForge"
            "" -> "Vanilla"
            else -> name.replaceFirstChar { it.uppercase() }
        }
    }
}

object ComputerWay {
    fun words(computer: Computer?) = when (computer?.way) {
        null -> ""
        "direct" -> "${computer.name} is on"
        "relayed" -> "${computer.name} is on, reached the long way"
        "looking" -> "Looking for ${computer.name}"
        else -> "${computer.name} is off, or Wisp is closed there"
    }
}

object Presence {
    fun words(friend: JSON): String = friend["note"].some ?: hosting(friend) ?: when (friend["status"]["state"].text) {
        "playing" -> "Playing ${friend["status"]["world"].some ?: friend["status"]["label"].some ?: "Minecraft"}"
        "online" -> when (friend["availability"].text) { "away" -> "Away"; "busy" -> "Busy"; else -> "On Wisp" }
        else -> friend["lastSeen"].date?.let { "Last here ${agoSaid(it)}" } ?: "Not here"
    }

    private fun hosting(friend: JSON): String? {
        val server = friend["hosting"].all.firstOrNull() ?: return null
        if (friend["status"]["state"].text == "playing") return null
        return "Hosting ${server["name"].text}" + if (server["players"].int > 0) ", ${server["players"].int} playing" else ""
    }

    fun rank(friend: JSON) = (if (friend["favorite"].on) 0 else 4) + when (friend["status"]["state"].text) { "playing" -> 0; "online" -> 1; else -> 2 }
}

/** The time of day, the way this phone writes it. */
fun clock(date: Date): String = DateFormat.getTimeFormat(Wisp.context).format(date)

fun sameDay(one: Date, other: Date): Boolean {
    val a = Calendar.getInstance().apply { time = one }
    val b = Calendar.getInstance().apply { time = other }
    return a[Calendar.YEAR] == b[Calendar.YEAR] && a[Calendar.DAY_OF_YEAR] == b[Calendar.DAY_OF_YEAR]
}

fun written(date: Date, pattern: String): String = java.text.SimpleDateFormat(DateFormat.getBestDateTimePattern(Locale.getDefault(), pattern), Locale.getDefault()).format(date)

/** The same inside a sentence: "last here at 8:10 PM", "played on Monday". */
fun agoSaid(date: Date?): String {
    val words = ago(date)
    return if (words.isEmpty() || words == "just now" || words.endsWith("ago")) words else if (words == "Yesterday") "yesterday" else if (DateUtils.isToday(date!!.time)) "at $words" else "on $words"
}

fun ago(date: Date?): String {
    if (date == null) return ""
    val seconds = (System.currentTimeMillis() - date.time) / 1000
    return when {
        seconds < 60 -> "just now"
        seconds < 3600 -> "${seconds / 60} min ago"
        DateUtils.isToday(date.time) -> clock(date)
        DateUtils.isToday(date.time + DateUtils.DAY_IN_MILLIS) -> "Yesterday"
        else -> written(date, if (seconds < 6 * 86400) "EEEE" else "d MMM")
    }
}
