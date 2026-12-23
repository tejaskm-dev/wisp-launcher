package app.wisp.phone

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.cos
import kotlin.math.roundToInt

private class Pose(val name: String, val icon: String, val ghost: String, val width: Dp)

private val poses = mapOf(
    Tab.Home to Pose("Home", "i-home", "g-tea", 68.dp),
    Tab.Servers to Pose("Servers", "i-server", "g-lantern", 84.dp),
    Tab.Friends to Pose("Friends", "i-friends", "g-pair", 90.dp),
    Tab.You to Pose("You", "i-skin", "g-wave", 72.dp),
)

private val beamHeight = 44.dp
private val shade = Brush.verticalGradient(0f to Color.Transparent, 0.36f to Ink.ink.copy(alpha = 0.88f), 0.64f to Ink.ink)
private val under = Brush.verticalGradient(listOf(Color(0xFF070504), Color(0xFF120C0A)))

/** Goes through what it's told to be at each moment, easing in between. */
private fun through(t: Float, vararg stops: Pair<Float, Float>): Float {
    if (t <= stops[0].first) return stops[0].second
    for (n in 1 until stops.size) {
        val (end, value) = stops[n]
        if (t < end) {
            val (start, from) = stops[n - 1]
            val part = (t - start) / (end - start)
            return from + (value - from) * part * part * (3 - 2 * part)
        }
    }
    return stops.last().second
}

private fun DrawScope.picture(image: ImageBitmap, x: Float, bottom: Float, width: Float, alpha: Float = 1f) {
    val height = width * image.height / image.width
    drawImage(image, dstOffset = IntOffset((x - width / 2).roundToInt(), (bottom - height).roundToInt()), dstSize = IntSize(width.roundToInt(), height.roundToInt()), alpha = alpha)
}

/**
 * The dock is a beam at the bottom edge. The ghost is where you are: it leaps to the tab you press,
 * the beam gives under it, and the paper name plate slides along underneath.
 */
@Composable
fun Dock(bottom: Dp, modifier: Modifier = Modifier) {
    val calm = LocalCalm.current
    val tab = Wisp.tab
    var from by remember { mutableStateOf(tab) }
    var to by remember { mutableStateOf(tab) }
    var length by remember { mutableStateOf(1f) }
    // How far along the leap is; 1 is landed, and the beam swings on until 2.
    val leap = remember { Animatable(2f) }
    BoxWithConstraints(modifier.fillMaxWidth().height(bottom + 122.dp)) {
        val slot = (maxWidth - 12.dp) / 4
        LaunchedEffect(tab) {
            if (tab == to) return@LaunchedEffect
            from = if (calm) tab else to
            to = tab
            if (calm) return@LaunchedEffect
            val far = slot.value * abs(tab.ordinal - from.ordinal)
            length = 0.43f + far / 1000 * 0.35f
            Feel.play(Cue.Hop, after = (length * 140).toLong())
            Feel.play(Cue.Land, after = (length * 720).toLong())
            leap.snapTo(0f)
            leap.animateTo(2f, tween((length * 2000).toInt(), easing = LinearEasing))
        }
        val tucked = Tab.entries.map { one -> animateFloatAsState(if (one == tab || Wisp.low) 1f else 0f, if (one == tab) tween(160) else bouncy(300f, 0.66f), label = "icon") }
        val dim = animateFloatAsState(if (Wisp.low) 0.55f else 1f, tween(300), label = "shade")
        Box(Modifier.fillMaxSize().drawBehind {
            val floor = size.height
            val beamTop = floor - (bottom + beamHeight).toPx()
            fun x(tab: Tab) = 6.dp.toPx() + slot.toPx() * (tab.ordinal + 0.5f)
            val t = leap.value
            val travel = ((t - 0.14f) / 0.58f).coerceIn(0f, 1f)
            val far = abs(x(to) - x(from))
            val height = 34.dp.toPx() + far * 0.09f
            val up = if (t < 0.72f) height * 4 * travel * (1 - travel) else if (t < 0.97f) ((t - 0.72f) / 0.25f).let { 4.dp.toPx() * 4 * it * (1 - it) } else 0f
            // Given a push, it swings back to rest.
            val beam = if (t < 0.7f) 0f else ((t - 0.7f) * length).let { 5.dp.toPx() * exp(-13 * it) * kotlin.math.sin(it * 26) }
            drawRect(shade, alpha = dim.value)
            // Icons stand behind the beam, and go down behind it.
            Tab.entries.forEach { one -> if (tucked[one.ordinal].value < 0.98f) picture(Art.image(poses.getValue(one).icon), x(one), beamTop + 3.dp.toPx() + tucked[one.ordinal].value * 58.dp.toPx(), 43.dp.toPx()) }
            drawRect(under, Offset(0f, floor - (bottom + 6.dp).toPx()), Size(size.width, (bottom + 6.dp).toPx()))
            slice(Art.image("wood"), 18, 17, 14.dp.toPx(), at = Offset(-13.dp.toPx(), beamTop + beam), area = Size(size.width + 26.dp.toPx(), beamHeight.toPx()))
            val plate = travel * travel * (3 - 2 * travel)
            slice(Art.image("paper"), 18, 17, 9.dp.toPx(), at = Offset(x(from) + (x(to) - x(from)) * plate - 41.dp.toPx(), beamTop + 7.dp.toPx() + beam), area = Size(82.dp.toPx(), 30.dp.toPx()))
            if (t > 0.7f && t < 1.4f) ((t - 0.7f) * length / 0.33f).let { if (it < 1) picture(Art.image("dust"), x(to), beamTop + 6.dp.toPx(), 46.dp.toPx() * (0.5f + 0.8f * it), 0.7f * (1 - it)) }
            val pose = poses.getValue(if (travel > 0.5f) to else from)
            val lean = (if (x(to) > x(from)) 9f else -9f) * through(t, 0.14f to 0f, 0.42f to 1f, 0.72f to 0f)
            val wide = through(t, 0f to 1f, 0.14f to 1.13f, 0.42f to 0.96f, 0.74f to 1.16f, 0.88f to 0.97f, 1f to 1f)
            val tall = through(t, 0f to 1f, 0.14f to 0.8f, 0.42f to 1.07f, 0.74f to 0.78f, 0.88f to 1.04f, 1f to 1f)
            val middle = x(from) + (x(to) - x(from)) * travel
            val feet = beamTop + 4.dp.toPx() - up + beam
            withTransform({ rotate(lean, Offset(middle, feet)); scale(wide, tall, Offset(middle, feet)) }) { picture(Art.image(pose.ghost), middle, feet, pose.width.toPx()) }
        })
        val density = LocalDensity.current
        // The names have their place on the plate, so they grow only a little.
        androidx.compose.runtime.CompositionLocalProvider(LocalDensity provides Density(density.density, minOf(density.fontScale, 1.15f))) {
            Row(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(bottom + beamHeight + 44.dp).padding(horizontal = 6.dp)) {
                Tab.entries.forEach { one ->
                    Box(Modifier.weight(1f).fillMaxHeight().clickable(null, null, role = Role.Tab) { press(one) }.semantics { selected = one == tab }, Alignment.BottomCenter) {
                        // Dark once the plate is under it.
                        val ink by animateColorAsState(if (one == tab) Ink.paperInk else Color(0xFFE3C7A2), if (calm) snap() else if (one == tab) tween(130, (length * 420).toInt()) else tween(130, 60), label = "name")
                        Text(poses.getValue(one).name, Modifier.padding(bottom = bottom + 7.dp).height(30.dp).wrapContentHeight(), style = fig(14, Semi, ink), maxLines = 1)
                        if (one == Tab.Friends && tab != one && !Wisp.low) Seal(Wisp.unread, Modifier.align(Alignment.TopCenter).offset(20.dp, 2.dp))
                    }
                }
            }
        }
    }
}

private fun press(tab: Tab) {
    Feel.play(Cue.Tap)
    Wisp.low = false
    if (tab != Wisp.tab) {
        Wisp.tab = tab
        return
    }
    // Pressed again: back to the start of it.
    if (Wisp.path.isNotEmpty()) Wisp.paths = Wisp.paths + (tab to emptyList()) else Wisp.toTop++
}
