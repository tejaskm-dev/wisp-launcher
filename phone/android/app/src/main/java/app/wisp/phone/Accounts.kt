package app.wisp.phone

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch

// Every computer has a Friends account of its own, and this phone can have one too, by your
// gamertag. With several you're one of them at a
// time, and stay it until you pick another; the servers of all of them are always there.

/** Your face, where there's more than one you could have. It has the seal when someone waits for
 *  you elsewhere. */
@Composable
fun WhoButton(modifier: Modifier = Modifier) {
    if (!Wisp.several) return
    val who = Wisp.account
    val name = Wisp.accountName(who)
    Box(modifier) {
        AnimatedContent(who["computer"].text, transitionSpec = { (scaleIn(bouncy(), 0.5f) + fadeIn()) togetherWith (scaleOut(targetScale = 0.5f) + fadeOut()) }, label = "who") { computer ->
            val shown = Wisp.accounts.firstOrNull { it["computer"].text == computer } ?: who
            Box(
                Modifier.size(48.dp).clickable(null, null, onClickLabel = "Switch account", role = Role.Button) { Feel.play(Cue.Tap); Wisp.choosing = true }.semantics { contentDescription = "You're $name" }.drawBehind { drawCircle(Ink.ink, 22.dp.toPx(), alpha = 0.6f) },
                Alignment.Center,
            ) { Face(Wisp.accountName(shown), shown["face"].some, 31.dp) }
        }
        Seal(Wisp.elsewhere, Modifier.align(Alignment.TopEnd).offset(4.dp, (-2).dp))
    }
}

@Composable
fun ChooseAccount() {
    var going by remember { mutableStateOf<String?>(null) }
    SheetTitle("Who are you?", "Your friends, chats and code change with it. Servers stay as they are.")
    Frame {
        Wisp.accounts.forEach { one ->
            val id = one["computer"].text
            val name = Wisp.accountName(one)
            val now = one["now"].on
            key(id) {
                Line(name, about(one), Modifier.semantics { selected = now }.row(one["enabled"].on && going == null) {
                    if (now) Wisp.choosing = false else {
                        going = id
                        Feel.play(Cue.On)
                        Wisp.scope.launch { Wisp.become(one); Wisp.choosing = false }
                    }
                }, lead = { Face(name, one["face"].some, 48.dp, Modifier.alpha(if (one["enabled"].on) 1f else 0.5f)) }) {
                    if (!now) Seal(one["waiting"].int)
                    Lantern(going?.let { it == id } ?: now, 22.dp)
                }
            }
        }
        if (!Wisp.own.exists) Line("Add your Bedrock account", "With your gamertag, on this phone", Modifier.row { Wisp.choosing = false; Wisp.naming = true }, lead = { Pic("i-plus", Modifier.padding(horizontal = 10.dp).size(28.dp)) }) { Chevron() }
        Line(if (Wisp.linked) "Link another computer" else "Link a computer", null, Modifier.row { Wisp.choosing = false; Wisp.linking = true }, lead = { Pic("i-plus", Modifier.padding(horizontal = 10.dp).size(28.dp)) }) { Chevron() }
    }
}

private fun about(one: JSON): String {
    val computer = Wisp.computer(one["computer"].text)
    val name = computer?.name ?: "your computer"
    return when {
        one["own"].on -> "Bedrock, on this phone"
        one["enabled"].on -> if (computer?.way == "off") "On $name, which is off" else "On $name"
        computer?.reachable == true -> "Friends is off there. Turn it on in Wisp on $name."
        else -> "Turn on $name once to see who you are there."
    }
}

// MARK: Servers by computer

/** Which computer's servers are on the page: all of them, or one's. */
@Composable
fun Places(place: String, pick: (String) -> Unit) {
    @Composable fun plate(id: String, name: String, lit: Boolean?) = Press(
        name, if (place == id) Kind.Paper else Kind.Wood, Modifier.semantics { selected = place == id }, small = true, lead = lit?.let { { Lantern(it, 13.dp) } },
    ) { pick(id) }
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(start = 18.dp, end = 18.dp, top = 12.dp), Arrangement.spacedBy(8.dp)) {
        plate("", "All", null)
        Wisp.computers.forEach { key(it.id) { plate(it.id, it.name, it.reachable) } }
    }
}

/** A computer's name over its servers, and how it is. */
@Composable
fun ComputerHead(computer: Computer, servers: List<JSON>) {
    val awake = servers.count { Doing(it).awake }
    val what = when {
        servers.isEmpty() -> "no servers yet"
        awake == 0 -> "all asleep"
        awake == servers.size -> if (awake == 1) "1 server awake" else "all $awake awake"
        else -> "$awake of ${servers.size} awake"
    }
    val words = when (computer.way) {
        "direct" -> "On, $what"
        "relayed" -> "On, but far away: $what"
        "looking" -> "Looking for it"
        else -> "Off, or Wisp is closed there"
    }
    Row(Modifier.fillMaxWidth().padding(top = 24.dp, bottom = 10.dp, end = 17.dp).alpha(if (computer.way == "off") 0.75f else 1f).semantics(mergeDescendants = true) { heading() }, Arrangement.spacedBy(13.dp), Alignment.CenterVertically) {
        Pic("i-server", Modifier.size(38.dp))
        Column(Modifier.weight(1f)) {
            Text(computer.name, style = pix(20), maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(words, style = fig(14.5, color = Ink.soft))
        }
        Lantern(computer.reachable, 18.dp)
    }
}
