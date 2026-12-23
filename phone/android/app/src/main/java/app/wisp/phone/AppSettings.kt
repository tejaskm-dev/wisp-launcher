package app.wisp.phone

import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

/** Before a computer is linked, there's one thing to do. */
@Composable
fun Welcome() {
    var lit by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { delay(700); lit = true }
    Box(Modifier.fillMaxSize().inked(), Alignment.BottomStart) {
        Scene(lit, Modifier.fillMaxSize())
        if (Taste.petals && !LocalCalm.current) Petals(Modifier.fillMaxSize())
        Spacer(Modifier.fillMaxSize().shade(0.3f to Color.Transparent, 0.58f to Ink.ink.copy(alpha = 0.85f), 0.72f to Ink.ink))
        Column(Modifier.navigationBarsPadding().padding(start = 22.dp, end = 22.dp, bottom = 26.dp)) {
            Pic("wordmark", Modifier.height(72.dp))
            Text("Your servers and friends, wherever you are.", Modifier.padding(top = 14.dp), style = fig(18))
            Text("On your computer, open Wisp, go to Settings, then Phone, and press Link a phone.", Modifier.padding(top = 6.dp), style = fig(15.5, color = Ink.soft))
            Mascot(true, 96.dp, Modifier.align(Alignment.End).padding(end = 18.dp).offset(y = 3.dp))
            Press("Scan the code", modifier = Modifier.fillMaxWidth()) { Wisp.linking = true }
            if (Here.can) Press("No computer? Host on this phone", Kind.Wood, Modifier.padding(top = 10.dp).fillMaxWidth()) {
                Here.goAlone()
                Wisp.open(Route.NewServer(Here.ID), Tab.Servers)
            }
            UpdateCard()
        }
    }
}

/** How the app itself behaves on this phone. A server's settings are on its own page. */
@Composable
fun AppSettings() {
    val context = LocalContext.current
    val phoneCalm = remember { Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
    Page("Wisp on this phone") {
        Heading("Sound and touch")
        Frame {
            Switch("Sounds", "Wood, paper doors and a small bell. Your phone's silent mode keeps them quiet.", Taste.sounds) { Taste.sounds = it }
            if (Taste.sounds) Pick("How loud", listOf("soft" to "Soft", "normal" to "Normal", "loud" to "Loud"), Taste.loud) { Taste.loud = it; Feel.play(Cue.Bell, after = 150) }
            Switch("Vibration", "A small knock under your finger, shaped like the sound.", Taste.haptics) { Taste.haptics = it }
        }
        Heading("Movement")
        Frame {
            Switch("Calmer movement", if (phoneCalm) "On already: animations are off in your phone's settings." else "Pages fade in place, and the ghost doesn't leap.", Taste.calm || phoneCalm, enabled = !phoneCalm) { Taste.calm = it }
            Switch("Falling petals", null, Taste.petals && !Taste.calm && !phoneCalm, enabled = !Taste.calm && !phoneCalm) { Taste.petals = it }
        }
        Heading("In the app")
        Frame {
            Pick("Open Wisp on", listOf("home" to "Home", "servers" to "Servers", "friends" to "Friends", "last" to "Where I was"), Taste.start) { Taste.start = it }
            Switch("Say who wrote", "A sign comes up when a message comes in and you're somewhere else.", Taste.signs) { Taste.signs = it }
        }
        Heading("Widgets")
        Widgets()
        Heading("About")
        Frame {
            VersionLine(remember { context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty() })
            Line("Write to us", "wisplaunchercontact@gmail.com", Modifier.row { runCatching { context.startActivity(Intent(Intent.ACTION_SENDTO, Uri.parse("mailto:wisplaunchercontact@gmail.com"))) } }) { Chevron() }
        }
        Small("NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.")
    }
}
