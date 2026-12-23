package app.wisp.phone

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlin.math.roundToInt

/** When Wisp tries again, in words that count down. */
fun retryIn(at: Long, now: Long): String {
    val left = ((at - now + 999) / 1000).toInt()
    return when {
        left <= 0 -> "Trying again now…"
        left < 90 -> "Trying again in $left second${if (left == 1) "" else "s"}"
        else -> "Trying again in ${(left / 60.0).roundToInt()} minutes"
    }
}

/** "Trying again in 8 seconds", counted down, with a way not to wait. */
@Composable
fun Retry(at: Long?, trying: Boolean, now: () -> Unit) {
    if (!trying && at == null) return
    var time by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(at, trying) { while (!trying) { time = System.currentTimeMillis(); delay(500) } }
    Row(Modifier.fillMaxWidth().padding(top = 10.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Text(if (trying || at == null) "Trying now…" else retryIn(at, time), Modifier.weight(1f), style = fig(14.5))
        if (!trying) Press("Try now", Kind.Wood, small = true, press = now)
    }
}

/** playit from the phone: why there's no address, when Wisp tries again, making room, and the owner's own hand on it. */
@Composable
fun Playit(id: ServerID) {
    val server = Wisp.server(id)
    val full = server["accountFull"].on
    val address = server["address"].some
    var account by remember { mutableStateOf(JSON.Null) }
    var busy by remember { mutableStateOf("") }
    var open by remember { mutableStateOf(false) }
    suspend fun load() { account = Wisp.quiet { Wisp.ask(id.computer, "get_playit_account") } ?: account }
    fun run(what: String, work: suspend () -> Unit) { busy = what; go { work(); busy = "" } }
    LaunchedEffect(open, full, address, server["addressProblem"].text) { if (open || full) load() }

    Column(Modifier.fillMaxWidth().animateContentSize()) {
        if (address == null) server["lostAddress"].some?.let { Small("Its old address, $it, stopped working.") }
        server["addressProblem"].some?.let { problem ->
            Small(problem, color = Ink.amber)
            Retry(server["addressRetryAt"].date?.time, server["addressAsking"].on) { go { Wisp.act(id, "set_up_server_address", done = "It has an address now") } }
        }
        if (full) Holds(id, account, room = true) { load() }
        Row(Modifier.clickable { open = !open }.heightIn(min = 48.dp).fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
            Text(if (open) "Hide" else "Do it yourself", style = fig(14.5, color = Ink.soft))
        }
        if (open) {
            Frame {
                Offer("Connect to playit.gg again", "If friends can't get in though this looks right.", if (busy == "reconnect") "One moment" else "Reconnect", enabled = busy.isEmpty()) {
                    run("reconnect") { Wisp.attempt { Wisp.ask(id.computer, "reconnect_playit") } }
                }
                Offer("Get a different address", if (address == null) "Asks for a new one from scratch." else "The one it has now stops working for good.", if (busy == "renew") "One moment" else "New address", enabled = busy.isEmpty()) {
                    run("renew") { Wisp.act(id, "renew_server_address", done = "It has a new address") }
                }
                if (!server["playitOff"].on) Offer("Keep it private", "No public address until you want one.", if (busy == "private") "One moment" else "Make private", enabled = busy.isEmpty()) {
                    run("private") { Wisp.act(id, "leave_server_private") }
                }
            }
            if (!full) Holds(id, account, room = false) { load() }
        }
    }
}

@Composable
private fun Holds(id: ServerID, account: JSON, room: Boolean, load: suspend () -> Unit) {
    if (!account.exists) return
    Small("${account["used"].int} of ${account["allowed"].int} addresses used on your playit account.", Modifier.padding(bottom = 6.dp))
    val tunnels = account["tunnels"].all.filter { !room || (it["kind"].text != "voice" && it["address"].some != null) }
    if (tunnels.isNotEmpty()) Frame {
        tunnels.forEach { tunnel ->
            val name = tunnel["name"].some ?: "A tunnel without a name"
            val whose = tunnel["server"].some?.let { "Used by your server $it" } ?: if (tunnel["here"].on) if (id.computer == Here.ID) "On this phone, but no server uses it" else "On your computer, but no server uses it" else tunnel["computer"].some?.let { "Another computer or an old link ($it)" } ?: "No computer uses it"
            Offer(name, whose, "Remove") {
                Wisp.question = Question("Remove $name?", tunnel["address"].some?.let { "$it stops working for good." } ?: "It has no address yet.", "Remove it", "Keep it", true) {
                    go { Wisp.attempt { Wisp.ask(id.computer, "remove_playit_tunnel", json("id" to tunnel["id"].text)) }; load() }
                }
            }
        }
    }
}
