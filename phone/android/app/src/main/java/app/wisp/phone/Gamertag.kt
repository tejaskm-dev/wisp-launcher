package app.wisp.phone

import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp

// Playing only on this phone: Friends goes by your gamertag, without a computer. And the servers
// friends host, which can be joined from here when they let phones in.

/** Typing your gamertag, seeing that it's you, and that's the account. */
@Composable
fun ColumnScope.GamertagSheet() {
    var text by remember { mutableStateOf("") }
    var found by remember { mutableStateOf(JSON.Null) }
    var problem by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    fun look() {
        if (text.isBlank() || busy) return
        busy = true
        problem = null
        go {
            try {
                found = Engine.call("gamertag", json("name" to text.trim()))
                Feel.play(Cue.On)
            } catch (said: Said) {
                Feel.play(Cue.Wrong)
                problem = said.message
            }
            busy = false
        }
    }
    if (!found.exists) {
        SheetTitle("What's your gamertag?", "The name you have in Minecraft on this phone. Friends see it, and can find you by it.")
        Field("Your gamertag", text, { text = it }, action = ImeAction.Search, done = ::look)
        problem?.let { Small(it, color = Ink.emberSoft) }
        Press(if (busy) "Looking" else "Find me", modifier = Modifier.padding(top = 16.dp).fillMaxWidth(), enabled = !busy && text.isNotBlank()) { look() }
        Small("No password and no sign-in: Wisp only looks the name up on Xbox.")
        if (!Wisp.own.exists) AgreeLine("friends")
        return
    }
    val name = found["name"].text
    SheetTitle("Is this you?")
    Row(Modifier.padding(bottom = 18.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Face(name, found["face"].some, 78.dp)
        Column(Modifier.weight(1f)) {
            Text(name, style = pix(24), maxLines = 2)
            Text(if (found["known"].on) "Found on Xbox" else "Xbox didn't answer, so this is as you typed it", style = fig(15, color = Ink.soft))
        }
    }
    Press("That's me", modifier = Modifier.fillMaxWidth(), enabled = !busy) {
        busy = true
        go { if (Wisp.makeOwn(found)) Wisp.naming = false; busy = false }
    }
    Press("Type it again", Kind.Wood, Modifier.padding(top = 10.dp).fillMaxWidth(), enabled = !busy) { found = JSON.Null }
    Small(if (Wisp.own.exists) "Your friends and chats stay, and friends see the new name." else "Your friends and chats are kept on this phone only. Deleting the app deletes them.")
}

// MARK: Friends' servers

/** A friend's server, about to be joined. */
data class FriendDoor(val host: String, val server: JSON) {
    val id get() = "$host ${server["id"].text}"
    val address get() = server["phones"].some

    /** Opens Minecraft on this phone with the server in its list. */
    fun join() {
        val name = server["name"].text.filter { it.isLetterOrDigit() || it in " -_'" }.take(32)
        if (!visitOutside("minecraft://?addExternalServer=${Uri.encode(name)}%7C$address")) Wisp.say("Minecraft isn't on this phone", bad = true)
    }
}

/** A server a friend hosts, and the way in from this phone. `says`: whose it is, where that isn't
 *  clear already. */
@Composable
fun FriendServerRow(door: FriendDoor, says: Boolean = true) {
    val server = door.server
    val playing = if (!server["online"].on) "Waking up" else if (server["players"].int == 0) "On, nobody playing" else "${server["players"].int} of ${server["maxPlayers"].int} playing"
    Line(server["name"].text, if (says) "${door.host}'s. $playing" else playing, Modifier.row { Wisp.door = door }, lead = { Lantern(server["online"].on, modifier = Modifier.padding(horizontal = 3.dp)) }) {
        if (door.address != null) Text("Join", style = fig(15, Bold, Ink.amber)) else Chevron()
    }
}

@Composable
fun ColumnScope.JoinFriend(door: FriendDoor) {
    val server = door.server
    SheetTitle("Join ${server["name"].text}", "${door.host} hosts it, on ${Doing.loader(server["software"].some ?: server["loader"].text)} ${server["gameVersion"].text}.")
    val address = door.address
    if (address != null) {
        Press("Play on this phone", modifier = Modifier.fillMaxWidth()) { Wisp.door = null; door.join() }
        Frame(Modifier.padding(top = 14.dp)) { Copy("Or type it in Minecraft", address) }
        Small("If Minecraft says you aren't on the list, ask ${door.host} to add your gamertag under Players.")
    } else Small("Phones can't join this one yet. ${door.host} can let them in: in Wisp, on the server's page, under Ways in.", color = Ink.cream)
    if (Wisp.computers.any { !it.isHere }) Small("On a computer, join it from Friends in Wisp.")
}

/** A server's chat before the host's Wisp knows which player you are: say a number in the game. */
@Composable
fun SayNumber(number: String, host: String, join: (() -> Unit)?) {
    Column(Modifier.fillMaxWidth().cloth().padding(18.dp, 18.dp, 18.dp, 16.dp), Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally) {
        Row(Modifier.clearAndSetSemantics { contentDescription = number.toList().joinToString(" ") }, Arrangement.spacedBy(7.dp)) {
            number.forEach { digit -> Box(Modifier.size(50.dp, 58.dp).parchment(9.dp), Alignment.Center) { Text("$digit", style = pix(34, Ink.paperInk)) } }
        }
        Text("Say this number in the game's chat once. Then $host's Wisp knows it's you, and you can write here.", style = fig(15.5), textAlign = TextAlign.Center)
        if (join != null) Press("Join the game", Kind.Wood, small = true, press = join)
    }
}
