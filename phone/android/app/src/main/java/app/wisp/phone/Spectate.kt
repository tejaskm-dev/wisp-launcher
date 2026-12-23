package app.wisp.phone

import android.annotation.SuppressLint
import android.view.ViewGroup
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.gestures.detectDragGestures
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
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import kotlin.math.roundToInt
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

/**
 * The server's world, as somebody floating over it would see it. The world is drawn by the page
 * in phone/spectate (the same one the desktop uses); the buttons are the app's own.
 */
@Composable
fun Spectate(id: ServerID) {
    val watch = remember(id) { Watch(id) }
    val server = Wisp.server(id)
    val name = watch.name
    Box(Modifier.fillMaxSize().background(Ink.ink)) {
        AndroidView({ watch.page(it) }, Modifier.fillMaxSize())
        DisposableEffect(watch) { onDispose { watch.end() } }
        val problem = watch.problem
        AnimatedVisibility(watch.loading || problem != null, enter = fadeIn(tween(120)), exit = fadeOut(tween(350))) {
            Cover {
                if (problem != null) {
                    Text("Can't show this world", style = pix(24), textAlign = TextAlign.Center)
                    Text(problem, style = fig(16, color = Ink.soft), textAlign = TextAlign.Center)
                    Press("Try again", modifier = Modifier.padding(top = 8.dp)) { watch.begin() }
                } else {
                    Lantern(true, 46.dp)
                    Text("Reading the world", style = pix(24), textAlign = TextAlign.Center)
                    Text("The first look at a new Minecraft version can take a minute.", style = fig(16, color = Ink.soft), textAlign = TextAlign.Center)
                }
            }
        }
        Row(Modifier.fillMaxWidth().statusBarsPadding().padding(horizontal = 14.dp, vertical = 6.dp), Arrangement.spacedBy(10.dp), Alignment.Top) {
            Box(Modifier.weight(1f)) {
                Column(Modifier.background(Ink.ink.copy(alpha = 0.66f), RoundedCornerShape(8.dp)).padding(horizontal = 14.dp, vertical = 9.dp)) {
                    Text(server["name"].text, style = pix(18), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    val line = when {
                        server["state"].text != "running" -> "It's off: this is the last save"
                        name != null -> if (watch.eyes) "Seeing what $name sees" else "Following $name"
                        watch.players.isEmpty() -> "Nobody is on right now"
                        else -> "Flying around"
                    }
                    Text(line, style = fig(14, color = Ink.soft), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            IconPress("i-close", "Stop watching", 18.dp) { Wisp.back() }
        }
        if (!watch.loading && problem == null) Column(Modifier.align(Alignment.BottomCenter).fillMaxWidth().navigationBarsPadding().padding(bottom = 10.dp), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
            if (name != null) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Choice("From behind", !watch.eyes) { watch.follow(name) }
                Choice("Their view", watch.eyes) { watch.follow(name, true) }
            } else Steering(watch)
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 14.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Choice("Fly around", name == null) { watch.fly() }
                watch.players.forEach { player -> Choice(player, name == player, watch.faces[player]) { watch.follow(player) } }
                if (watch.places.size > 1) {
                    Spacer(Modifier.width(1.dp).height(24.dp).background(Ink.cream.copy(alpha = 0.25f)))
                    watch.places.forEach { place -> Choice(Watch.called(place), watch.place == place) { watch.visit(place) } }
                }
            }
        }
    }
}

@Composable
private fun Choice(title: String, on: Boolean, face: ImageBitmap? = null, press: () -> Unit) =
    Press(title, if (on) Kind.Paper else Kind.Wood, Modifier.semantics { selected = on }, small = true, lead = face?.let { { Image(it, null, Modifier.size(24.dp).clip(RoundedCornerShape(3.dp)), filterQuality = FilterQuality.None) } }, press = press)

@Composable
private fun Cover(content: @Composable ColumnScope.() -> Unit) =
    Column(Modifier.fillMaxSize().background(Ink.ink.copy(alpha = 0.86f)).padding(30.dp), Arrangement.spacedBy(10.dp, Alignment.CenterVertically), Alignment.CenterHorizontally, content)

/** A stick to fly with, and up and down. */
@Composable
private fun Steering(watch: Watch) {
    var push by remember { mutableStateOf(Offset.Zero) }
    var up by remember { mutableStateOf(0f) }
    Row(Modifier.fillMaxWidth().padding(horizontal = 22.dp), Arrangement.SpaceBetween, Alignment.Bottom) {
        Box(
            Modifier.size(118.dp).background(Ink.ink.copy(alpha = 0.5f), CircleShape).border(2.dp, Ink.amber.copy(alpha = 0.5f), CircleShape).semantics { contentDescription = "Fly" }
                .pointerInput(watch) {
                    val most = 40.dp.toPx()
                    var at = Offset.Zero
                    val stop = {
                        push = Offset.Zero
                        watch.move(0f, 0f, up)
                    }
                    detectDragGestures({ at = Offset.Zero; Feel.play(Cue.Tick) }, stop, stop) { change, by ->
                        change.consume()
                        at += by
                        val far = at.getDistance()
                        push = if (far > most) at * (most / far) else at
                        watch.move(push.x / most, -push.y / most, up)
                    }
                },
            Alignment.Center,
        ) {
            Box(Modifier.offset { IntOffset(push.x.roundToInt(), push.y.roundToInt()) }.size(60.dp).background(Ink.ink.copy(alpha = 0.75f), CircleShape), Alignment.Center) { Lantern(push != Offset.Zero, 28.dp) }
        }
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            for ((words, turn, way) in listOf(Triple("Up", -90f, 1f), Triple("Down", 90f, -1f))) {
                Box(
                    Modifier.size(54.dp).background(Ink.ink.copy(alpha = if (up == way) 0.9f else 0.6f), CircleShape).semantics { contentDescription = words }.pointerInput(watch) {
                        awaitEachGesture {
                            awaitFirstDown()
                            Feel.play(Cue.Tick)
                            up = way
                            watch.move(0f, 0f, way)
                            waitForUpOrCancellation()
                            up = 0f
                            watch.move(0f, 0f, 0f)
                        }
                    },
                    Alignment.Center,
                ) { Pic("i-chevron", Modifier.size(20.dp).rotate(turn)) }
            }
        }
    }
}

/** What's being watched, and the page that draws it. */
class Watch(private val id: ServerID) {
    var players by mutableStateOf(listOf<String>()); private set
    var faces by mutableStateOf(mapOf<String, ImageBitmap>()); private set
    var places by mutableStateOf(listOf<String>()); private set
    var place by mutableStateOf("minecraft:overworld"); private set
    var name by mutableStateOf<String?>(null); private set
    var eyes by mutableStateOf(false); private set
    var loading by mutableStateOf(true); private set
    var problem by mutableStateOf<String?>(null); private set
    private var page: WebView? = null
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    @SuppressLint("SetJavaScriptEnabled")
    fun page(context: android.content.Context) = WebView(context).also { view ->
        page = view
        // Without this the page counts itself as having no height.
        view.layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        view.settings.javaScriptEnabled = true
        view.settings.allowContentAccess = false
        view.setBackgroundColor(android.graphics.Color.rgb(18, 14, 12))
        view.isHorizontalScrollBarEnabled = false
        view.isVerticalScrollBarEnabled = false
        view.keepScreenOn = true
        view.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true
        }
        view.addJavascriptInterface(this, "WispHost")
        view.loadUrl("file:///android_asset/spectate.html")
    }

    fun begin() {
        loading = true
        problem = null
        // Further out where the phone is sure to keep up.
        val memory = android.app.ActivityManager.MemoryInfo().also { Wisp.context.getSystemService(android.app.ActivityManager::class.java).getMemoryInfo(it) }.totalMem
        run("start(${quote(id.id)}, ${if (memory > 7_000_000_000) 8 else 6})")
    }
    fun fly() = run("fly()")
    fun follow(name: String, eyes: Boolean = false) = run("follow(${quote(name)}, $eyes)")
    fun visit(place: String) = run("visit(${quote(place)})")
    fun move(side: Float, ahead: Float, up: Float) = run("move($side, $ahead, $up)")
    fun end() {
        scope.cancel()
        page?.destroy()
        page = null
    }

    private fun quote(text: String) = org.json.JSONObject.quote(text)
    private fun run(call: String) { page?.evaluateJavascript("window.wisp && wisp.$call", null) }

    /** The page asks the computer something: only what the view needs, and only about this server. */
    @JavascriptInterface
    fun ask(number: Int, method: String, params: String) {
        scope.launch {
            val (worked, text) = try {
                if (!method.startsWith("spectate_")) throw Said("Not something this page may ask")
                true to Wisp.ask(id, method, JSON.parse(params)).sent
            } catch (stopped: CancellationException) { throw stopped } catch (failure: Exception) { false to failure.message.orEmpty() }
            run("answer($number, $worked, ${quote(text)})")
        }
    }

    @JavascriptInterface
    fun told(text: String) {
        scope.launch {
            val told = JSON.parse(text)
            val face = told["face"].some
            when {
                told["ready"].on -> begin()
                face != null -> told["picture"].some?.let(Art::inline)?.let { faces = faces + (face to it) }
                else -> {
                    players = told["players"].texts
                    places = told["places"].texts
                    place = told["place"].text
                    name = told["mode"]["name"].some
                    eyes = told["mode"]["kind"].text == "eyes"
                    loading = told["loading"].on
                    problem = told["problem"].some
                }
            }
        }
    }

    companion object {
        fun called(place: String) = when (place) {
            "minecraft:overworld" -> "Overworld"
            "minecraft:the_nether" -> "The Nether"
            "minecraft:the_end" -> "The End"
            else -> place.substringAfter(':').replace('_', ' ').replaceFirstChar { it.uppercase() }
        }
    }
}
