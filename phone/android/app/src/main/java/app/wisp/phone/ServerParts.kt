package app.wisp.phone

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.icu.text.CompactDecimalFormat
import android.net.Uri
import android.provider.OpenableColumns
import android.text.format.Formatter
import android.util.Base64
import android.util.LruCache
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.ByteArrayOutputStream
import java.net.URL
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext

// MARK: Mods and plugins

@Composable
fun Mods(id: ServerID) {
    var content by remember { mutableStateOf(JSON.Null) }
    var updates by remember { mutableStateOf(listOf<JSON>()) }
    var busy by remember { mutableStateOf(false) }
    var changing by remember { mutableStateOf(false) }
    val server = Wisp.server(id)
    val doing = Doing(server)
    val word = if (content["kind"].text == "plugins") "plugins" else "mods"
    val context = LocalContext.current
    suspend fun readUpdates() { updates = Wisp.quiet { Wisp.ask(id, "get_server_content_updates").all }.orEmpty() }
    suspend fun read() { if (Wisp.attempt { content = Wisp.ask(id, "get_server_content") } && content["kind"].some != null) readUpdates() }
    fun update(files: List<String>?) {
        busy = true
        go {
            if (Wisp.attempt { content = Wisp.ask(id, "update_server_content", json("files" to files)) }) readUpdates()
            busy = false
        }
    }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { file -> if (file != null) go { if (sendFile(context, id, file)) read() } }
    LaunchedEffect(server["modCount"].int, doing.runs) { read() }
    Page(if (doing.plugins) "Plugins" else "Mods", "${server["name"].text}, ${doing.runs}") {
        if (!content.exists) return@Page Waiting()
        if (content["kind"].some == null) {
            Empty("g-crate", "Plain Minecraft takes no mods", "Change what it runs. The world and players stay.")
            Press("Change what it runs", modifier = Modifier.padding(top = 10.dp).fillMaxWidth()) { changing = true }
            return@Page
        }
        Row(Modifier.padding(top = 10.dp), Arrangement.spacedBy(10.dp)) {
            Press("Add $word", modifier = Modifier.weight(1f).opens(Route.AddMods(id))) { Wisp.open(Route.AddMods(id)) }
            Press("From a file", Kind.Wood) { runCatching { pick.launch(arrayOf("application/java-archive", "application/octet-stream", "application/zip", "application/x-java-archive")) } }
        }
        content["instanceName"].some?.let { Small("It shares its mods with $it, so players who join through Wisp get the same ones.") }
        if (updates.isNotEmpty()) {
            Heading(if (updates.size == 1) "1 update" else "${updates.size} updates")
            Press(if (busy) "Updating" else "Update all", Kind.Wood, Modifier.fillMaxWidth(), enabled = !busy) { update(null) }
        }
        Heading("On this server")
        if (content["items"].all.isEmpty()) Empty("g-book", "No $word yet", "Add some from Modrinth, or a file of your own.") else Frame {
            gradually(content["items"].all).forEach { item ->
                key(item["file"].text) {
                    ModRow(item, updates.firstOrNull { it["file"] == item["file"] }, { update(listOf(item["file"].text)) }, {
                        Wisp.question = Question("Remove ${item["name"].text}?", if (doing.on) "It's gone once the server restarts." else "You can add it again later.", "Remove it", "Keep it") {
                            go { Wisp.attempt { content = Wisp.ask(id, "remove_server_content", json("file" to item["file"])) } }
                        }
                    }) { on -> go { Wisp.attempt { content = Wisp.ask(id, "set_server_content_enabled", json("file" to item["file"], "enabled" to on)) } } }
                }
            }
        }
        if (server["setAside"].all.isNotEmpty()) {
            Heading("Set aside")
            Small("These stopped the server from starting, so Wisp took them off.", Modifier.padding(bottom = 8.dp))
            Frame { server["setAside"].all.forEach { item -> Offer(item["name"].text, null, "Put back") { go { Wisp.act(id, "put_back_server_mod", json("file" to item["file"])); read() } } } }
        }
        Heading("What it runs")
        Frame { Line(doing.runs, "Change to another kind of server", Modifier.row { changing = true }) { Chevron() } }
        if (doing.on) Small("Changes count once the server restarts.")
    }
    ClothSheet(changing, { changing = false }) { Platforms(id) { changing = false } }
}

@Composable
private fun ModRow(item: JSON, update: JSON?, updated: () -> Unit, removed: () -> Unit, turned: (Boolean) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val version = item["version"].text
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f)) {
            Line(item["name"].text, if (update == null) version else "$version, ${update["version"].text} is out", Modifier.row { open = true })
            Menu(open, { open = false }) {
                if (update != null) Item("Update to ${update["version"].text}") { open = false; updated() }
                Item("Remove", danger = true) { open = false; removed() }
            }
        }
        Switch("", on = item["enabled"].on, words = item["name"].text, set = turned)
    }
}

private suspend fun sendFile(context: Context, id: ServerID, file: Uri): Boolean {
    val (name, data) = withContext(Dispatchers.IO) {
        val name = context.contentResolver.query(file, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null } ?: "mod.jar"
        name to runCatching { context.contentResolver.openInputStream(file)?.use { it.readBytes() } }.getOrNull()
    }
    if (data == null) {
        Wisp.say("Couldn't read that file", bad = true)
        return false
    }
    if (!name.endsWith(".jar", true)) {
        Wisp.say("$name isn't a mod or plugin: those end in .jar", bad = true)
        return false
    }
    Wisp.say("Sending $name")
    val text = withContext(Dispatchers.Default) { Base64.encodeToString(data, Base64.NO_WRAP) }
    return Wisp.attempt { Wisp.ask(id, "companion_add_file", json("name" to name, "data" to text)) }.also { if (it) Wisp.say("$name is on the server") }
}

private val platforms = listOf(
    Triple("vanilla", "Vanilla", "Plain Minecraft"), Triple("paper", "Paper", "Plugins, and quick"), Triple("purpur", "Purpur", "Paper with more to set"), Triple("folia", "Folia", "Plugins, for many players"), Triple("spigot", "Spigot", "Plugins, the classic"),
    Triple("fabric", "Fabric", "Mods, light and quick"), Triple("quilt", "Quilt", "Mods, close to Fabric"), Triple("neoforge", "NeoForge", "Mods, big packs"), Triple("forge", "Forge", "Mods, older packs"),
)

@Composable
private fun ColumnScope.Platforms(id: ServerID, close: () -> Unit) {
    var busy by remember { mutableStateOf(false) }
    val server = Wisp.server(id)
    val now = server["software"].some ?: server["loader"].text
    SheetTitle("What should it run?", "The world, players and settings stay. A backup is a good idea first.")
    if (busy) Waiting() else Frame {
        platforms.filter { id.computer != Here.ID || it.first in hereKinds }.forEach { (key, name, about) ->
            Line(name, about, Modifier.row(key != now) {
                busy = true
                go { if (Wisp.act(id, "set_server_platform", json("platform" to key), "It runs $name now")) close(); busy = false }
            }) { if (key == now) Lantern(true, 20.dp) }
        }
    }
}

/** Pictures from Modrinth, a few at a time. The phone keeps them for next time. */
private object Remote {
    private val known = LruCache<String, ImageBitmap>(150)
    private val some = Semaphore(6)
    fun now(link: String): ImageBitmap? = known[link]
    suspend fun get(link: String): ImageBitmap? = known[link] ?: some.withPermit {
        withContext(Dispatchers.IO) {
            runCatching {
                val bytes = URL(link).openConnection().apply { connectTimeout = 8000; readTimeout = 8000 }.getInputStream().use { it.readBytes() }
                val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }.also { BitmapFactory.decodeByteArray(bytes, 0, bytes.size, it) }
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = maxOf(1, minOf(size.outWidth, size.outHeight) / 170) })?.asImageBitmap()
            }.getOrNull()?.also { known.put(link, it) }
        }
    }
}

@Composable
private fun HitIcon(hit: JSON, size: Dp) {
    val link = hit["iconUrl"].text
    val image by produceState(Remote.now(link), link) { if (value == null && link.startsWith("https://")) value = Remote.get(link) }
    Box(Modifier.size(size).clip(RoundedCornerShape(4.dp)).background(Ink.lacquer), Alignment.Center) {
        image?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) } ?: Pic("i-crate", Modifier.padding(8.dp).fillMaxSize())
    }
}

private val sorts = listOf("relevance" to "Best match", "downloads" to "Most downloaded", "follows" to "Most followed", "newest" to "Newest", "updated" to "Updated lately")

/** Modrinth, only what works on this server. */
@Composable
fun AddMods(id: ServerID) {
    var query by remember { mutableStateOf("") }
    var sort by remember { mutableStateOf("relevance") }
    var sorting by remember { mutableStateOf(false) }
    var hits by remember { mutableStateOf(listOf<JSON>()) }
    var total by remember { mutableIntStateOf(0) }
    var reading by remember { mutableStateOf(true) }
    var adding by remember { mutableStateOf(setOf<String>()) }
    var added by remember { mutableStateOf(setOf<String>()) }
    var about by remember { mutableStateOf<JSON?>(null) }

    suspend fun search(more: Boolean) {
        reading = true
        if (!more) hits = emptyList()
        val asked = query to sort
        Wisp.attempt {
            val found = Wisp.ask(id, "search_server_content", json("query" to query.trim(), "offset" to if (more) hits.size else 0, "sort" to sort, "categories" to emptyList<String>()))
            if (asked == query to sort) {
                val known = hits.map { it["id"].text }.toSet()
                hits = hits + found["hits"].all.filter { it["id"].text !in known }
                total = if (found["hits"].all.isEmpty()) hits.size else found["total"].int
            }
        }
        reading = false
    }
    fun add(hit: JSON) {
        val key = hit["id"].text
        val name = hit["title"].text
        adding = adding + key
        go {
            if (Wisp.attempt { Wisp.ask(id, "install_server_content", json("projectId" to key)) }) {
                added = added + key
                Wisp.say(if (Doing(Wisp.server(id)).on) "$name is added. It counts once the server restarts" else "$name is added")
                Wisp.readServers(id.computer)
            }
            adding = adding - key
        }
    }
    // What's on it already says so.
    LaunchedEffect(id) { Wisp.quiet { added = added + Wisp.ask(id, "get_server_content")["items"].all.mapNotNull { it["projectId"].some } } }
    LaunchedEffect(query, sort) {
        if (query.isNotEmpty()) delay(350)
        search(more = false)
    }
    Column(Modifier.fillMaxSize().inked().statusBarsPadding().imePadding()) {
        TopLine(if (Doing(Wisp.server(id)).plugins) "Add plugins" else "Add mods", "For ${Wisp.server(id)["name"].text}") {
            Box {
                Press("Sort", Kind.Wood, small = true) { sorting = true }
                Menu(sorting, { sorting = false }) { sorts.forEach { (key, name) -> Item(name, on = key == sort) { sorting = false; sort = key } } }
            }
        }
        Field("Search Modrinth", query, { query = it }, Modifier.padding(start = 16.dp, end = 16.dp, top = 6.dp, bottom = 8.dp), action = ImeAction.Search)
        LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(start = 12.dp, end = 16.dp, bottom = 40.dp)) {
            items(hits, { it["id"].text }) { hit ->
                val key = hit["id"].text
                val on = key in added
                Line(hit["title"].text, hit["description"].text, Modifier.animateItem().row { about = hit }, lead = { HitIcon(hit, 46.dp) }) {
                    Press(if (on) "On it" else if (key in adding) "Adding" else "Add", small = true, enabled = !on && key !in adding) { add(hit) }
                }
                Spacer(Modifier.fillMaxWidth().height(1.dp).background(Ink.line.copy(alpha = 0.6f)))
            }
            if (reading) item("reading") { Waiting() }
            else if (hits.isEmpty()) item("nothing") { Empty("g-map", "Nothing by that name works here", "Try another word.", Modifier.padding(horizontal = 6.dp)) }
            else if (hits.size < total) item("more ${hits.size}") { Spacer(Modifier.height(40.dp)); LaunchedEffect(Unit) { search(more = true) } }
        }
    }
    ClothSheet(about, { about = null }) { hit ->
        val key = hit["id"].text
        Row(Modifier.padding(bottom = 10.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) { HitIcon(hit, 58.dp); Text(hit["title"].text, style = pix(23)) }
        Text(hit["description"].text, style = fig(16))
        val downloads = remember(hit) { CompactDecimalFormat.getInstance(Locale.getDefault(), CompactDecimalFormat.CompactStyle.SHORT).format(hit["downloads"].long) }
        Small("By ${hit["author"].text}. $downloads downloads.", Modifier.padding(bottom = 16.dp))
        Press(if (key in added) "It's on the server" else "Add to the server", modifier = Modifier.fillMaxWidth(), enabled = key !in added && key !in adding) { add(hit); about = null }
        WebLink("Open on Modrinth", "https://modrinth.com/project/${Uri.encode(hit["slug"].text)}", Modifier.align(Alignment.CenterHorizontally).padding(top = 8.dp))
    }
}

// MARK: World and backups

@Composable
fun World(id: ServerID) {
    var backups by remember { mutableStateOf(JSON.Null) }
    var saving by remember { mutableStateOf(false) }
    var swapping by remember { mutableStateOf(false) }
    val server = Wisp.server(id)
    val doing = Doing(server)
    val context = LocalContext.current
    suspend fun read() = Wisp.attempt { backups = Wisp.ask(id, "get_server_backups") }
    LaunchedEffect(doing.state) { read() }
    Page("World and backups", server["name"].text) {
        Row(Modifier.padding(top = 10.dp), Arrangement.spacedBy(10.dp)) {
            Press(if (saving) "Backing up" else "Back up now", modifier = Modifier.weight(1f), enabled = !saving && server["worldExists"].on) {
                saving = true
                go {
                    if (Wisp.attempt { Wisp.ask(id, "back_up_server") }) { Wisp.say("The world is backed up"); read() }
                    saving = false
                }
            }
            if (id.computer != Here.ID) Press("Swap world", Kind.Wood, enabled = !doing.awake) { swapping = true }
        }
        if (doing.awake) Small(if (id.computer == Here.ID) "Stop the server to go back to a backup." else "Stop the server to swap its world or go back to a backup.")
        Heading("Backups")
        Frame(Modifier.padding(bottom = 12.dp)) { Switch("Back up by itself", "Before it starts and when it stops. Only what changed takes room.", server["backups"].on) { on -> go { Wisp.act(id, "update_hosted_server", json("changes" to json("backups" to on))) } } }
        if (!backups.exists) return@Page Waiting()
        if (backups.all.isEmpty()) return@Page Empty("g-book", "No backups yet")
        Frame {
            gradually(backups.all).forEach { backup ->
                val at = backup["createdAt"].date
                val why = when (backup["reason"].text) { "manual" -> "By hand"; "before-restore" -> "Before going back"; "sync" -> "From sync"; else -> "By itself" }
                Offer(backup["label"].some ?: ago(at), "${if (backup["label"].some == null) why else ago(at)}, ${Formatter.formatShortFileSize(context, backup["totalBytes"].long)}", "Go back", enabled = !doing.awake) {
                    Wisp.question = Question("Go back to this backup?", "The world becomes what it was ${agoSaid(at)}. How it is now is backed up first.", "Go back", "Leave it") {
                        go { if (Wisp.attempt { Wisp.ask(id, "restore_server_backup", json("backup" to backup["id"])) }) { Wisp.say("The world is back as it was"); read() } }
                    }
                }
            }
        }
    }
    ClothSheet(swapping, { swapping = false }) {
        PickWorld(id.computer, "Which world?", "A copy goes on the server. What's there now is backed up first.") { world ->
            swapping = false
            go { Wisp.act(id, "set_server_world", json("source" to json("instanceId" to world["instanceId"], "folder" to world["folder"])), "${world["name"].text} is on the server") }
        }
    }
}

@Composable
fun ColumnScope.PickWorld(computer: String, title: String, sub: String, pick: (JSON) -> Unit) {
    var worlds by remember { mutableStateOf(JSON.Null) }
    LaunchedEffect(computer) { Wisp.attempt { worlds = Wisp.ask(computer, "get_home")["worlds"] } }
    SheetTitle(title, sub)
    if (!worlds.exists) return Waiting()
    if (worlds.all.isEmpty()) return Small("There are no worlds on that computer yet.")
    Frame {
        gradually(worlds.all).forEach { world ->
            Line(world["name"].text, "${world["instanceName"].text}, played ${agoSaid(world["lastPlayed"].date)}", Modifier.row { pick(world) }, lead = { Sent(world["icon"].some, "i-globe", 42.dp) }) { Chevron() }
        }
    }
}

/** A picture that came along, or one of ours. */
@Composable
fun Sent(icon: String?, or: String, size: Dp) {
    val image = remember(icon) { icon?.let(Art::inline) }
    if (image != null) Image(image, null, Modifier.size(size), contentScale = ContentScale.Crop) else Pic(or, Modifier.size(size))
}

// MARK: How it looks

private val gameColours = listOf(
    Triple('f', 0xFFFFFFFF, "White"), Triple('7', 0xFFAAAAAA, "Grey"), Triple('8', 0xFF555555, "Dark grey"), Triple('c', 0xFFFF5555, "Red"), Triple('4', 0xFFAA0000, "Dark red"), Triple('6', 0xFFFFAA00, "Gold"), Triple('e', 0xFFFFFF55, "Yellow"), Triple('a', 0xFF55FF55, "Green"),
    Triple('2', 0xFF00AA00, "Dark green"), Triple('b', 0xFF55FFFF, "Aqua"), Triple('3', 0xFF00AAAA, "Teal"), Triple('9', 0xFF5555FF, "Blue"), Triple('1', 0xFF0000AA, "Dark blue"), Triple('d', 0xFFFF55FF, "Pink"), Triple('5', 0xFFAA00AA, "Purple"), Triple('0', 0xFF000000, "Black"),
)

private fun styled(text: String) = buildAnnotatedString {
    val plain = SpanStyle(Color(0xFFAAAAAA))
    var style = plain
    var n = 0
    while (n < text.length) {
        if (text[n] == '§') {
            val code = text.getOrNull(n + 1)?.lowercaseChar()
            style = when (code) {
                'l' -> style.copy(fontWeight = FontWeight.Black)
                'o' -> style.copy(fontStyle = FontStyle.Italic)
                'n' -> style.copy(textDecoration = TextDecoration.Underline)
                'r' -> plain
                else -> gameColours.firstOrNull { it.first == code }?.let { SpanStyle(Color(it.second)) } ?: style
            }
            n += 2
            continue
        }
        withStyle(style) { append(text[n]) }
        n++
    }
}

@Composable
fun ServerLook(id: ServerID) {
    var was by remember { mutableStateOf(JSON.Null) }
    var message by remember { mutableStateOf("") }
    var icon by remember { mutableStateOf<String?>(null) }
    var saving by remember { mutableStateOf(false) }
    val server = Wisp.server(id)
    val context = LocalContext.current
    fun take(look: JSON) { was = look; message = look["motd"].text; icon = look["icon"].some }
    LaunchedEffect(id) { Wisp.attempt { take(Wisp.ask(id, "get_server_look")) } }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { picture ->
        if (picture != null) go { withContext(Dispatchers.IO) { smallIcon(context, picture) }?.let { icon = it } ?: Wisp.say("Couldn't read that picture", bad = true) }
    }
    val pixels = TextStyle(fontSize = 13.5.sp, fontWeight = FontWeight.Medium, fontFamily = FontFamily.Monospace, lineHeight = 18.sp)
    Page("How it looks", server["name"].text) {
        Heading("In the game's list")
        Row(Modifier.fillMaxWidth().background(Color.Black.copy(alpha = 0.75f)).padding(12.dp), Arrangement.spacedBy(10.dp)) {
            val image = remember(icon) { icon?.let(Art::inline) }
            Box(Modifier.size(64.dp).background(Color.Black), Alignment.Center) { if (image != null) Image(image, null, Modifier.fillMaxSize(), filterQuality = FilterQuality.None) else Pic("i-server", Modifier.padding(8.dp)) }
            Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Row {
                    Text(server["name"].text, Modifier.weight(1f), style = pixels, color = Color.White, maxLines = 1)
                    Text("${Doing(server).players.size}/${server["maxPlayers"].int}", style = pixels, color = Color(0xFFAAAAAA))
                }
                Text(remember(message) { styled(message.ifEmpty { "A Minecraft Server" }) }, style = pixels, maxLines = 2)
            }
        }
        Heading("Message")
        Field("Two lines, any colours", message, { message = it }, multiline = true)
        Row(Modifier.padding(top = 10.dp).horizontalScroll(rememberScrollState()), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
            listOf("l" to "Bold", "o" to "Italic", "n" to "Underline", "r" to "Plain").forEach { (code, name) -> Press(name, Kind.Wood, small = true) { message += "§$code" } }
            gameColours.forEach { (code, colour, name) ->
                Box(Modifier.size(40.dp, 48.dp).clickable { Feel.play(Cue.Tick); message += "§$code" }.semantics { contentDescription = name }, Alignment.Center) { Spacer(Modifier.size(30.dp).background(Color(colour)).border(2.dp, Ink.line)) }
            }
        }
        Small("A colour counts for what you type after it.")
        Heading("Icon")
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Press("Choose a picture", Kind.Wood, Modifier.weight(1f)) { pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }
            if (icon != null) Press("Remove", Kind.Wood) { icon = null }
        }
        Press(if (saving) "Saving" else "Save", modifier = Modifier.padding(top = 26.dp).fillMaxWidth(), enabled = !saving && was.exists && (message != was["motd"].text || icon != was["icon"].some)) {
            saving = true
            go { if (Wisp.attempt { take(Wisp.ask(id, "set_server_look", json("motd" to message, "icon" to icon))) }) Wisp.say("Saved"); saving = false }
        }
        if (was["waiting"].on) Small("Players see it once the server restarts.")
    }
}

/** 64 by 64, cut from the middle: what the game takes. */
private fun smallIcon(context: Context, picture: Uri): String? = runCatching {
    val bytes = context.contentResolver.openInputStream(picture)!!.use { it.readBytes() }
    val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }.also { BitmapFactory.decodeByteArray(bytes, 0, bytes.size, it) }
    val whole = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = maxOf(1, minOf(size.outWidth, size.outHeight) / 128) })!!
    val side = minOf(whole.width, whole.height)
    val left = (whole.width - side) / 2
    val top = (whole.height - side) / 2
    val small = Bitmap.createBitmap(64, 64, Bitmap.Config.ARGB_8888)
    Canvas(small).drawBitmap(whole, Rect(left, top, left + side, top + side), Rect(0, 0, 64, 64), Paint(Paint.FILTER_BITMAP_FLAG))
    "data:image/png;base64," + Base64.encodeToString(ByteArrayOutputStream().also { small.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray(), Base64.NO_WRAP)
}.getOrNull()

// MARK: Ways in

@Composable
fun Connections(id: ServerID) {
    var playit by remember { mutableStateOf(JSON.Null) }
    var log by remember { mutableStateOf(listOf<JSON>()) }
    var reports by remember { mutableStateOf(listOf<JSON>()) }
    var check by remember { mutableStateOf(JSON.Null) }
    var busy by remember { mutableStateOf("") }
    var problemsOnly by remember { mutableStateOf(false) }
    val server = Wisp.server(id)
    val phones = server["phonePlay"]
    LaunchedEffect(Wisp.connections) {
        playit = Wisp.quiet { Wisp.ask(id.computer, "get_playit") } ?: JSON.Null
        log = Wisp.quiet { Wisp.ask(id.computer, "get_connection_log", json("serverId" to id.id)).all } ?: log
        reports = Wisp.quiet { Wisp.ask(id.computer, "get_received_reports", json("serverId" to id.id)).all } ?: reports
    }
    fun run(what: String, work: suspend () -> Unit) { busy = what; go { work(); busy = "" } }
    fun set(what: String, on: Boolean) = go { Wisp.act(id, "update_hosted_server", json("changes" to json(what to on))) }
    Page("Ways in", server["name"].text) {
        Heading("From anywhere")
        Frame {
            if (id.computer == Here.ID && server["address"].some != null) Small("Keep Wi-Fi or mobile data on: this phone is the server.", Modifier.padding(start = 9.dp, bottom = 4.dp))
            server["address"].some?.let { Copy("Works in any launcher", it) } ?: Line("No address yet", "Only people on your Wi-Fi can join by address.")
            server["code"].some?.let { Copy("Wisp code", it) }
            server["lanAddress"].some?.let { Copy("On your Wi-Fi", it) }
        }
        val phone = id.computer == Here.ID
        val link = phone && playit["builtIn"].on && (!playit["linked"].on || playit["problem"].some != null)
        if (link) LaunchedEffect(Wisp.connections) { Here.readPlayit() }
        if (link) LinkPlayit()
        val trouble = playit["problem"].some.takeIf { !phone }
        if (trouble != null) Small("$trouble Open Wisp on ${Wisp.computer(id.computer)?.name ?: "your computer"} to link it: playit asks you to sign in there.", color = Ink.amber)
        // While Wisp tries by itself, the countdown has the button.
        if (server["address"].some == null && server["addressProblem"].some == null && !link) { if (playit["builtIn"].on) Press(if (busy == "address") "Getting it" else "Get an address", modifier = Modifier.padding(top = 12.dp).fillMaxWidth(), enabled = busy.isEmpty()) { run("address") { Wisp.act(id, "set_up_server_address", done = "It has an address now") } } }
        else if (server["address"].some != null) Press(if (busy == "check") "Checking" else "Check it", Kind.Wood, Modifier.padding(top = 12.dp).fillMaxWidth(), enabled = busy.isEmpty()) { run("check") { Wisp.attempt { check = Wisp.ask(id, "check_server_address") } } }
        if (playit["builtIn"].on && playit["linked"].on && trouble == null && !link) Playit(id)
        if (check.exists) Small(if (check["reachable"].on) "It answers from the internet, as a game would see it." else check["hint"].text)

        if (!phone) Heading("Phones and tablets")
        if (!phone) Frame {
            val words = server["phonesCannot"].some ?: if (!phones.exists) server["phonesNeed"].some ?: "Minecraft on phones, tablets and Windows." else phones["problem"].some ?: when (phones["state"].text) { "ready" -> "Ready"; "starting" -> "Getting ready"; "restart" -> "Restart the server once"; "stopped" -> "Ready when the server is on"; else -> "" }
            Switch("Phones can join", words, phones.exists, enabled = server["phonesCannot"].some == null && (phones.exists || !server["phonesFit"].exists || server["phonesFit"].on)) { on -> go { Wisp.act(id, "set_phones", json("on" to on)) } }
            val outside = phones["host"].some
            (outside ?: phones["lanHost"].some)?.let { Copy("Address for phones", "$it, port ${phones[if (outside == null) "lanPort" else "port"].int}") }
        }
        val voice = server["voice"]
        if (server["voiceChat"].on || voice.exists) {
            Heading("Voice chat")
            Frame {
                Offer("Simple Voice Chat", if (voice.exists) voice["address"].some ?: "Works on your Wi-Fi" else "Give it a way in, so friends hear each other", if (voice.exists) "Take off" else "Set up", enabled = busy.isEmpty()) {
                    run("voice") { Wisp.act(id, if (voice.exists) "remove_voice_chat" else "set_up_voice_chat") }
                }
            }
        }
        if (!phone) Heading("How it's reached")
        if (!phone) Frame {
            Switch("Friends join through Wisp", "They press Join, and Wisp brings them the mods.", server["friendsJoin"].on) { set("friendsJoin", it) }
            Switch("Open the router's port", "A direct way in, where the router allows it.", server["openPort"].on) { set("openPort", it) }
        }
        if (reports.isNotEmpty()) {
            Heading("Couldn't join")
            Frame {
                reports.forEach { got ->
                    val report = got["report"]
                    Line(report["player"].text, "${report["cause"]["title"].text}. ${report["cause"]["hostFix"].text}", bad = true, lines = 6) { Text(ago(got["receivedAt"].date), style = fig(13, color = Ink.soft)) }
                }
            }
        }
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.Bottom) {
            Heading("What happened")
            Press(if (problemsOnly) "Show all" else "Only problems", Kind.Wood, Modifier.padding(bottom = 8.dp), small = true) { problemsOnly = !problemsOnly }
        }
        val shown = log.filter { !problemsOnly || it["level"].text != "info" }.takeLast(60).reversed()
        if (shown.isEmpty()) Small("Nothing yet.") else Frame {
            gradually(shown, 8).forEach { entry ->
                Row(Modifier.fillMaxWidth().padding(horizontal = 9.dp, vertical = 8.dp), Arrangement.spacedBy(10.dp)) {
                    Text(entry["at"].date?.let(::clock).orEmpty(), Modifier.width(62.dp), style = fig(13, color = Ink.soft))
                    Text(entry["text"].text, Modifier.weight(1f), style = fig(14.5, color = when (entry["level"].text) { "problem" -> Ink.emberSoft; "warn" -> Ink.amber; else -> Ink.cream }))
                }
            }
        }
    }
}
