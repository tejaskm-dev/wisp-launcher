package app.wisp.phone

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Where the camera and the ghost are on the way up: everything here is in shares of the picture (its
 * width and its height), so it stays put in the scene whatever the phone's size.
 */
private class Climb(
    /** What the camera looks at, and how close it is. */
    val lookX: Float, val lookY: Float, val zoom: Float,
    /** Where the ghost stands (its feet), and how wide it is. */
    val ghostX: Float, val ghostY: Float, val ghost: Float,
) {
    companion object {
        val stops = listOf(
            Climb(0.33f, 0.585f, 1.7f, 0.15f, 0.707f, 0.2f),
            Climb(0.5f, 0.6f, 1.5f, 0.62f, 0.722f, 0.17f),
            Climb(0.5f, 0.53f, 1.32f, 0.56f, 0.632f, 0.13f),
            Climb(0.5f, 0.4f, 1f, 0.47f, 0.533f, 0.1f),
        )

        /** Anywhere between two stops, the ghost in mid-hop. */
        fun at(place: Float): Climb {
            val here = place.coerceIn(0f, (stops.size - 1).toFloat())
            val from = stops[here.toInt()]
            val to = stops[min(here.toInt() + 1, stops.size - 1)]
            val part = here - here.toInt()
            fun mix(a: Float, b: Float) = a + (b - a) * part
            // Two hops from one stop to the next.
            val hop = abs(sin(part * 2 * Math.PI.toFloat())) * 0.028f
            return Climb(mix(from.lookX, to.lookX), mix(from.lookY, to.lookY), mix(from.zoom, to.zoom), mix(from.ghostX, to.ghostX), mix(from.ghostY, to.ghostY) - hop, mix(from.ghost, to.ghost))
        }

        const val TALL = 941f / 680f
    }

    /** The picture's place on a screen this big: what's looked at goes a third of the way down, and no edge ever shows. */
    fun frame(screen: Size): Pair<Size, IntOffset> {
        val whole = Size(screen.width * zoom, screen.width * zoom * TALL)
        val x = (screen.width / 2 - lookX * whole.width).coerceIn(screen.width - whole.width, 0f)
        val y = min(0f, screen.height * 0.34f - lookY * whole.height)
        return whole to IntOffset(x.roundToInt(), y.roundToInt())
    }
}

private val climbing = CubicBezierEasing(0.45f, 0f, 0.2f, 1f)

/**
 * The first time Wisp opens on this phone: up the steps to the shrine, one swipe at a time. The
 * camera follows the finger, the ghost hops along, and the lanterns light on the way. At the top are
 * the ways in: linking a computer, or hosting right here. Afterwards only the top is shown.
 */
@Composable
fun Welcome() {
    val last = Climb.stops.size - 1
    val pages = rememberPagerState(if (Taste.welcomed) last else 0) { last + 1 }
    val scope = rememberCoroutineScope()
    val calm = LocalCalm.current
    var lit by remember { mutableStateOf(Taste.welcomed) }
    val lamp by animateFloatAsState(if (lit) 1f else 0f, tween(1300), label = "lantern")
    val place = { pages.currentPage + pages.currentPageOffsetFraction }
    fun go(to: Int) { scope.launch { if (calm) pages.scrollToPage(to) else pages.animateScrollToPage(to, animationSpec = tween(900, easing = climbing)) } }
    fun light() { Feel.play(Cue.Bell); lit = true }

    var was by remember { mutableIntStateOf(pages.settledPage) }
    LaunchedEffect(pages.currentPage) {
        val now = pages.currentPage
        if (now == was) return@LaunchedEffect
        if (now > 0 && !lit) light() else Feel.play(if (now > was) Cue.Hop else Cue.Tick)
        was = now
        if (now == last) { Taste.welcomed = true; Feel.play(Cue.Chime, after = 250) }
    }

    Box(Modifier.fillMaxSize().inked()) {
        Hillside(place) { min(1f, max(place(), lamp * 0.62f)) }
        if (Taste.petals && !calm) Petals(Modifier.fillMaxSize())
        Spacer(Modifier.fillMaxSize().shade(0f to Ink.ink.copy(alpha = 0.62f), 0.17f to Color.Transparent, 0.4f to Color.Transparent, 0.6f to Ink.ink.copy(alpha = 0.88f), 0.7f to Ink.ink))
        HorizontalPager(pages, Modifier.fillMaxSize(), beyondViewportPageCount = 1) { page ->
            Box(Modifier.fillMaxSize(), Alignment.BottomStart) {
                Column(Modifier.fillMaxWidth().navigationBarsPadding().padding(start = 22.dp, end = 22.dp, bottom = 26.dp)) {
                    when (page) {
                        0 -> {
                            Pic("wordmark", 163.dp)
                            Text("Your Minecraft servers and friends, wherever you are.", Modifier.padding(top = 14.dp), style = fig(18))
                            Press("Light the lantern", modifier = Modifier.padding(top = 26.dp).fillMaxWidth()) {
                                light()
                                scope.launch { delay(if (calm) 200 else 1100); if (pages.currentPage == 0) go(1) }
                            }
                        }
                        1 -> Stop("Run your servers", "Start one from the bus, let a friend in, read the console, add a mod. Try the switch:", { go(2) }) { TryServer() }
                        2 -> Stop("Never miss a night", "Talk to friends and to everyone on a server, whatever they play on.", { go(3) }) { TryChat(pages.settledPage == 2) }
                        else -> Top()
                    }
                }
            }
        }
        if (pages.currentPage < last) {
            Text(
                "Skip",
                Modifier.align(Alignment.TopEnd).statusBarsPadding().clickable(onClickLabel = "Skip to the end") { Feel.play(Cue.Tap); go(last) }.padding(horizontal = 22.dp, vertical = 14.dp),
                style = fig(15.5, color = Ink.cream.copy(alpha = 0.85f)),
            )
        }
    }
}

/** The ways in. */
@Composable
private fun Top() {
    Text("Link your computer", Modifier.semantics { heading() }, style = pix(30))
    Text("On your computer, open Wisp, go to Settings, then Phone, and press Link a phone. Then point this phone at the code.", Modifier.padding(top = 8.dp), style = fig(16, color = Ink.soft))
    Press("Scan the code", modifier = Modifier.padding(top = 26.dp).fillMaxWidth()) { Wisp.linking = true }
    Press("I only play on this phone", Kind.Wood, Modifier.padding(top = 10.dp).fillMaxWidth()) { Wisp.naming = true }
    Text("Without a computer you still have friends, groups and chats, and can join friends' servers.", Modifier.padding(top = 10.dp), style = fig(14.5, color = Ink.soft))
    if (Here.can) Press("Host a server on this phone", Kind.Wood, Modifier.padding(top = 14.dp).fillMaxWidth()) {
        Here.goAlone()
        Wisp.open(Route.NewServer(Here.ID), Tab.Servers)
    }
    AgreeLine("start")
    UpdateCard()
}

/** The scene from where the camera is, night and lit, and the ghost on its way up it. Drawn anew as you swipe, never laid out again. */
@Composable
private fun Hillside(place: () -> Float, lit: () -> Float) {
    val night = remember { Art.image("night") }
    val day = remember { Art.image("lit") }
    Box(Modifier.fillMaxSize().clipToBounds()) {
        Spacer(Modifier.fillMaxSize().drawBehind {
            val (whole, at) = Climb.at(place()).frame(size)
            val dst = IntSize(whole.width.roundToInt(), whole.height.roundToInt())
            val glow = lit()
            if (glow < 1f) drawImage(night, dstOffset = at, dstSize = dst)
            if (glow > 0f) drawImage(day, dstOffset = at, dstSize = dst, alpha = glow)
        })
        // The ghost is made once, as big as it ever gets, and moved and scaled from there.
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val screen = Size(constraints.maxWidth.toFloat(), constraints.maxHeight.toFloat())
            Mascot(true, maxWidth * GHOST, Modifier.graphicsLayer {
                val climb = Climb.at(place())
                val (whole, at) = climb.frame(screen)
                val scale = climb.ghost * whole.width / size.width
                transformOrigin = TransformOrigin(0.5f, 1f)
                scaleX = scale
                scaleY = scale
                translationX = at.x + climb.ghostX * whole.width - size.width / 2
                translationY = at.y + climb.ghostY * whole.height - size.height
            })
        }
    }
}

/** The ghost at its closest, against the screen's width. */
private const val GHOST = 0.34f

@Composable
private fun ColumnScope.Stop(title: String, say: String, next: () -> Unit, attempt: @Composable () -> Unit) {
    Text(title, Modifier.semantics { heading() }, style = pix(30))
    Text(say, Modifier.padding(top = 8.dp, bottom = 16.dp), style = fig(16, color = Ink.soft))
    attempt()
    Press("Next", modifier = Modifier.padding(top = 18.dp).fillMaxWidth(), press = next)
}

/** A server to switch on and off. It isn't a real one: it only shows how it feels. */
@Composable
private fun TryServer() {
    var on by remember { mutableStateOf(false) }
    Frame {
        Box(contentAlignment = Alignment.CenterEnd) {
            Line("Friday night survival", if (on) "Running. 3 playing" else "Asleep", lead = { Pic(if (on) "g-wave" else "g-sleep", Modifier.size(40.dp)) }) { Spacer(Modifier.size(70.dp, 1.dp)) }
            Switch("", on = on, words = "Friday night survival") { on = it }
        }
    }
}

/** Two messages that come in when you get here. */
@Composable
private fun TryChat(here: Boolean) {
    val lines = remember { listOf(Triple("ghost-teal", "Mira", "The nether hub is done, come see"), Triple("ghost-pink", "Theo", "On my way!")) }
    var shown by remember { mutableIntStateOf(0) }
    LaunchedEffect(here) {
        if (!here) return@LaunchedEffect
        while (shown < lines.size) { delay(if (shown == 0) 700 else 1000); Feel.play(Cue.Tick); shown++ }
    }
    Frame {
        lines.forEachIndexed { index, (ghost, name, said) ->
            val come by animateFloatAsState(if (index < shown) 1f else 0f, bouncy(420f, 0.7f), label = "message")
            Line(name, said, Modifier.alpha(come.coerceIn(0f, 1f)).graphicsLayer { translationY = (1 - come) * 12.dp.toPx() }, lead = { Pic(ghost, Modifier.size(40.dp)) }) {}
        }
    }
}
