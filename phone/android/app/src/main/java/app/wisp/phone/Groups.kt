package app.wisp.phone

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

// Groups: chats for a few friends. As many as you like, and each stays until you leave it.

/** The groups you're in. A computer with an older Wisp knows of one, and says its chat apart. */
val JSON.groupsIn: List<JSON>
    get() = when {
        this["groups"].exists -> this["groups"].all
        this["party"].exists -> listOf(this["party"])
        else -> emptyList()
    }

/** What's said in a group last, and how much of it is new. */
fun JSON.chatOf(group: JSON) = if (group["chat"].exists) group["chat"] else this["partyChat"]

/** The group a conversation belongs to. */
fun JSON.group(conversation: String) = groupsIn.firstOrNull { "party:${it["id"].text}" == conversation } ?: JSON.Null

/** Another can be made: an older Wisp would lose the one it has. */
val JSON.roomForGroups get() = this["groups"].exists || !this["party"].exists

/** Who's in a group, without you. */
val JSON.others get() = this["membersShown"].all.filter { !it["me"].on }.map { Talk.Member(it["name"].text, it["face"].some) }

/** Why you can't ask anyone into a group, if so. */
val JSON.closedBecause: String?
    get() {
        val limit = this["limit"].int
        return when {
            !this["leading"].on && !this["open"].on -> "Only ${this["membersShown"].all.firstOrNull { it["leader"].on }?.get("name")?.text ?: "whoever started it"} can ask people in"
            limit > 0 && this["members"].all.size >= limit -> "Full, with $limit people in it"
            else -> null
        }
    }

/** The pictures a group can have, by the names every Wisp knows them by. */
private val pictures = listOf("wave" to "Waving ghost", "pair" to "Two ghosts", "lantern" to "Ghost with a lantern", "map" to "Ghost with a map", "tea" to "Ghost with tea", "crate" to "Ghost with a crate", "book" to "Ghost with a book", "sleep" to "Sleeping ghost")

/** A group's picture, or the faces of the people in it. */
@Composable
fun GroupFace(picture: String?, members: List<Talk.Member>) {
    if (pictures.any { it.first == picture }) Pic("g-$picture", Modifier.size(44.dp, 48.dp)) else Faces(members)
}

@Composable
fun GroupFace(group: JSON) = GroupFace(group["picture"].some, group.others)

/** Makes a group and says which it is. */
suspend fun Wisp.makeGroup(name: String, picture: String? = null): JSON? {
    var made: JSON? = null
    attempt {
        Engine.call("friend", json("method" to "create_party", "params" to json("name" to name)))
        suspend fun newest(): JSON? {
            return freshFriends().groupsIn.filter { it["leading"].on }.maxByOrNull { it["created"].double }
        }
        made = newest()
        val one = made
        if (picture != null && one != null && friends["groups"].exists) {
            Engine.call("friend", json("method" to "edit_party", "params" to json("partyId" to one["id"], "name" to one["name"], "picture" to picture, "open" to true)))
            made = newest()
        }
    }
    return made
}

/** A new group, or the name and picture of the one you lead that's given. */
@Composable
fun ColumnScope.GroupSheet(group: JSON = JSON.Null, close: () -> Unit) {
    val new = remember { !group.exists }
    var name by remember { mutableStateOf(group["name"].text) }
    var picture by remember { mutableStateOf(group["picture"].some) }
    var open by remember { mutableStateOf(new || group["open"].on) }
    var busy by remember { mutableStateOf(false) }
    SheetTitle(if (new) "New group" else "Edit the group", if (new) "One chat for a few of you. You pick who's in it next." else null)
    if (new && !busy && !Wisp.friends.roomForGroups) return Small("Update Wisp on your computer first. The one it has now can only keep one group.", color = Ink.cream)
    Field("Name of the group", name, { name = it.take(32) }, names = false)
    Heading("Picture")
    // Who's in it, or friends who could be.
    val faces = group.others.ifEmpty { Wisp.friends["friends"].all.take(3).map { Talk.Member(it["name"].text, it["profile"]["face"].some) } }
    @Composable fun choice(id: String?, words: String, modifier: Modifier, face: @Composable () -> Unit) {
        val on = picture == id
        val shape = RoundedCornerShape(8.dp)
        Box(
            modifier.height(84.dp).clip(shape).background(if (on) Ink.amber.copy(alpha = 0.2f) else Ink.cream.copy(alpha = 0.05f)).border(2.dp, if (on) Ink.amber else Color.Transparent, shape)
                .selectable(on, role = Role.RadioButton) { Feel.play(Cue.Tick); picture = id }.semantics { contentDescription = words },
            Alignment.Center,
        ) { face() }
    }
    (listOf(null) + pictures).chunked(3).forEach { row ->
        Row(Modifier.fillMaxWidth().padding(bottom = 10.dp), Arrangement.spacedBy(10.dp)) {
            row.forEach { one -> choice(one?.first, one?.second ?: "Everyone's faces", Modifier.weight(1f)) { if (one == null) Faces(faces) else Pic("g-${one.first}", Modifier.size(66.dp)) } }
        }
    }
    if (!new) Switch("Everyone can invite friends", "Off: only you can.", open) { open = it }
    Press(if (new) "Make the group" else "Save", modifier = Modifier.padding(top = 10.dp).fillMaxWidth(), enabled = !busy && name.isNotBlank()) {
        busy = true
        go {
            if (new) {
                val made = Wisp.makeGroup(name.trim(), picture)
                if (made != null) {
                    close()
                    Wisp.open(Route.Chat("party:${made["id"].text}"))
                    // This sheet goes before the next one comes.
                    delay(450)
                    Wisp.inviting = Inviting.Group(made["id"].text)
                }
            } else if (Wisp.friend("edit_party", json("partyId" to group["id"], "name" to name.trim(), "picture" to picture, "open" to open), "Saved")) close()
            busy = false
        }
    }
}
