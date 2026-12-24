package app.wisp.phone

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.constrainWidth
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.offset

// The privacy policy and the terms, and telling Wisp's developers about someone. The words are the
// engine's (legal/legal.json), the same ones the desktop app and the website show.

object Legal {
    var text by mutableStateOf(JSON.Null)
        private set

    suspend fun read() { if (!text.exists) runCatching { Engine.call("legal") }.onSuccess { text = it } }
    fun document(id: String) = text["documents"].all.firstOrNull { it["id"].text == id } ?: JSON.Null
}

/** Wisp's address opens an email, and the two documents open where they're named. */
private fun linked(line: String, documents: Boolean = false): AnnotatedString = buildAnnotatedString {
    append(line)
    val look = TextLinkStyles(SpanStyle(color = if (documents) Ink.cream else Ink.amber, textDecoration = TextDecoration.Underline))
    fun link(words: String, open: () -> Unit) {
        val at = if (words.isEmpty()) -1 else line.indexOf(words)
        if (at >= 0) addLink(LinkAnnotation.Clickable(words, look) { open() }, at, at + words.length)
    }
    val contact = Legal.text["contact"].text
    link(contact) { visitOutside("mailto:$contact") }
    if (documents) {
        link("terms of service") { Wisp.policy = "terms" }
        link("privacy policy") { Wisp.policy = "privacy" }
    }
}

/** A page of its own, from the app's settings. */
@Composable
fun LegalPage(id: String) = Page(Legal.document(id)["title"].some ?: if (id == "terms") "Terms of service" else "Privacy policy") { LegalWords(id) }

/** The same over whatever's open, where there's something to agree to. */
@Composable
fun LegalSheet(id: String) {
    SheetTitle(Legal.document(id)["title"].text)
    LegalWords(id, 22)
}

/** Five notes that say it all, then every part, unrolling where it's pressed. `edge`: how far the page keeps from the screen's side. */
@Composable
private fun LegalWords(id: String, edge: Int = 18) {
    LaunchedEffect(Unit) { Legal.read() }
    val shown = Legal.document(id)
    var open by remember(id) { mutableStateOf(setOf<String>()) }
    Text(shown["tagline"].text, Modifier.padding(top = 6.dp), style = fig(17))
    // The notes run off both sides of the page.
    Row(
        Modifier.padding(top = 18.dp).layout { inside, room ->
            val more = (edge * 2).dp.roundToPx()
            val placed = inside.measure(room.copy(minWidth = 0, maxWidth = room.maxWidth + more))
            layout(room.constrainWidth(placed.width), placed.height) { placed.place(-more / 2, 0) }
        }.horizontalScroll(rememberScrollState()).padding(horizontal = edge.dp).height(IntrinsicSize.Max),
        Arrangement.spacedBy(12.dp),
    ) {
        shown["short"].all.forEach { note ->
            Column(Modifier.width(206.dp).fillMaxHeight().parchment().padding(18.dp, 20.dp).semantics(mergeDescendants = true) {}, horizontalAlignment = Alignment.CenterHorizontally) {
                Pic("g-${note["ghost"].text}", Modifier.height(82.dp))
                Text(note["title"].text, Modifier.padding(top = 10.dp), style = pix(19, Ink.paperInk), textAlign = TextAlign.Center)
                Text(note["text"].text, Modifier.padding(top = 5.dp), style = fig(14.5, color = Ink.paperInk.copy(alpha = 0.82f)), textAlign = TextAlign.Center)
            }
        }
    }
    Heading("Every part in full")
    Frame {
        shown["sections"].all.forEach { section ->
            val key = section["id"].text
            val on = key in open
            val turn by animateFloatAsState(if (on) 90f else 0f, bouncy(damping = 0.8f), label = "chevron")
            Column {
                Line(section["title"].text, null, Modifier.semantics { stateDescription = if (on) "Open" else "Closed" }.row { open = if (on) open - key else open + key }) { Pic("i-chevron", Modifier.size(15.dp).rotate(turn)) }
                AnimatedVisibility(on, enter = if (LocalCalm.current) fadeIn() else expandVertically() + fadeIn(), exit = if (LocalCalm.current) fadeOut() else shrinkVertically() + fadeOut()) {
                    Column(Modifier.fillMaxWidth().padding(start = 9.dp, end = 9.dp, bottom = 16.dp), Arrangement.spacedBy(11.dp)) { section["blocks"].all.forEach { Part(it) } }
                }
            }
        }
    }
    Small("Last changed ${Legal.text["updated"].text}")
}

@Composable
private fun Part(block: JSON) {
    val said = block["text"].some
    if (said != null) return Text(linked(said), style = fig(16, color = Ink.soft))
    block["list"].texts.forEach { line ->
        Row(horizontalArrangement = Arrangement.spacedBy(11.dp)) {
            Box(Modifier.padding(top = 9.dp).size(6.dp).background(Ink.emberSoft))
            Text(linked(line), Modifier.weight(1f), style = fig(16, color = Ink.soft))
        }
    }
    block["who"].all.forEach { one ->
        Column(Modifier.semantics(mergeDescendants = true) {}) {
            Text(one["name"].text, style = fig(16, Semi))
            Text(one["why"].text, style = fig(15, color = Ink.soft))
            Text(one["when"].text, style = fig(14, color = Ink.amber))
        }
    }
}

/** What you agree to, said right where you do it. `to`: "start" or "friends". */
@Composable
fun AgreeLine(to: String, modifier: Modifier = Modifier) {
    LaunchedEffect(Unit) { Legal.read() }
    Text(linked(Legal.text["agree"][to].text, documents = true), modifier.fillMaxWidth().padding(top = 12.dp), style = fig(13.5, color = Ink.soft))
}

// MARK: Reporting

/** Who a report is about, and what they wrote when it's about one message. `key`: their friend key,
 *  when they're someone in Friends (a player on a server has none). */
data class Reported(val name: String, val key: String = "", val friendCode: String = "", val server: String = "", val message: String = "", val at: JSON = JSON.Null)

/** What it's about, what happened, then the email Wisp writes of it. */
@Composable
fun ColumnScope.ReportSheet(who: Reported) {
    LaunchedEffect(Unit) { Legal.read() }
    var reason by remember { mutableStateOf("") }
    var words by remember { mutableStateOf("") }
    var block by remember { mutableStateOf(true) }
    var busy by remember { mutableStateOf(false) }
    var written by remember { mutableStateOf(JSON.Null) }
    var copied by remember { mutableStateOf(false) }
    var blocked by remember { mutableStateOf(false) }
    if (written.exists) {
        SheetTitle("Press Send in your email app", if (written["whole"].on) "Wisp put your report in a new email. It only reaches us once you send it." else "Wisp opened a new email and copied your report. Paste it in, then send it.")
        if (blocked) Small("${who.name} is blocked. They can't ask or write to you again.", color = Ink.cream)
        Small("No email app here? Copy the report and send it to ${Legal.text["contact"].text} from anywhere.")
        Press("Done", modifier = Modifier.padding(top = 16.dp).fillMaxWidth()) { Wisp.reporting = null }
        Press(if (copied) "Copied" else "Copy the report", Kind.Wood, Modifier.padding(top = 10.dp).fillMaxWidth()) { copy(written["text"].text); copied = true }
        return
    }
    val about = Legal.text["report"]
    SheetTitle("Report ${who.name}", about["note"].text)
    if (who.message.isNotEmpty()) Text("They wrote: \u201C${who.message}\u201D", Modifier.padding(bottom = 16.dp), style = fig(15.5), maxLines = 4, overflow = TextOverflow.Ellipsis)
    Text("What's it about?", Modifier.padding(bottom = 9.dp), style = fig(16.5, Semi))
    Column(verticalArrangement = Arrangement.spacedBy(9.dp)) {
        about["reasons"].all.chunked(2).forEach { pair ->
            Row(horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                pair.forEach { one ->
                    val on = one["id"].text == reason
                    Box(
                        Modifier.weight(1f).heightIn(min = 52.dp).then(if (on) Modifier.parchment(9.dp) else Modifier.wood(9.dp)).semantics { selected = on }
                            .clickable(null, null, role = Role.RadioButton) { Feel.play(Cue.Tap); reason = one["id"].text }.padding(10.dp, 8.dp),
                        Alignment.Center,
                    ) { Text(one["label"].text, style = fig(15, Semi, if (on) Ink.paperInk else Ink.cream), textAlign = TextAlign.Center, maxLines = 2) }
                }
            }
        }
    }
    if (reason == "child" || reason == "threats") Small(about["danger"].text, color = Ink.amber)
    Field("What happened? (optional)", words, { words = it }, Modifier.padding(top = 16.dp), multiline = true)
    if (who.key.isNotEmpty()) Switch("Block ${who.name} too", "They're taken off your friends and can't ask or write to you again.", block, Modifier.padding(top = 6.dp)) { block = it }
    Press("Write the email", modifier = Modifier.padding(top = 14.dp).fillMaxWidth(), enabled = reason.isNotEmpty() && !busy) {
        busy = true
        go {
            Wisp.attempt {
                val app = Wisp.context.packageManager.getPackageInfo(Wisp.context.packageName, 0)
                val email = Engine.call(
                    "report",
                    json("reason" to reason, "name" to who.name, "key" to who.key, "friendCode" to who.friendCode, "server" to who.server, "message" to who.message, "at" to (who.at.takeIf { it.exists } ?: 0), "words" to words, "version" to "${app.versionName} (${app.longVersionCode}) on Android"),
                )
                // Blocking comes first: it helps even if the email never goes.
                if (block && who.key.isNotEmpty() && Wisp.friend("block_friend", json("code" to who.key))) {
                    blocked = true
                    if (Wisp.path.lastOrNull().let { it == Route.Friend(who.key) || it == Route.Chat("friend:${who.key}") }) Wisp.back()
                }
                if (!email["whole"].on) { copy(email["text"].text); copied = true }
                written = email
                visitOutside(email["url"].text)
            }
            busy = false
        }
    }
}
