package app.wisp.phone

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.net.Uri
import android.provider.Settings
import android.view.ViewGroup
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.core.resolutionselector.AspectRatioStrategy
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.animateOffsetAsState
import androidx.compose.animation.core.keyframes
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.zIndex
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import com.google.zxing.qrcode.detector.FinderPattern
import java.util.concurrent.Executors
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** The scan page, over everything. */
@Composable
fun Linking() {
    AnimatedVisibility(Wisp.linking, Modifier.fillMaxSize(), slideInVertically(tween(420, easing = Settle)) { it } + fadeIn(tween(120)), slideOutVertically(tween(300)) { it } + fadeOut(tween(260))) { LinkComputer { Wisp.linking = false } }
}

private enum class Stage { Looking, Linking, Linked }

private val doorEase = CubicBezierEasing(0.5f, 0f, 0.12f, 1f)

/**
 * Linking a computer. You look out through the shrine's paper doors; the seals fly to the code and
 * stamp it, the doors shut while the computer is found, and a lantern lights for each thing that's
 * done. Then they open on the shrine, lit.
 */
@Composable
private fun LinkComputer(close: () -> Unit) {
    val context = LocalContext.current
    val calm = LocalCalm.current
    val scope = rememberCoroutineScope()
    var stage by remember { mutableStateOf(Stage.Looking) }
    /** How many lanterns are lit: the code is read, the computer answered, its servers are here. */
    var lit by remember { mutableIntStateOf(0) }
    var corners by remember { mutableStateOf<List<Offset>?>(null) }
    var stamped by remember { mutableStateOf(false) }
    var typing by remember { mutableStateOf(false) }
    var allowed by remember { mutableStateOf(ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) }
    var denied by remember { mutableStateOf(false) }
    var link by remember { mutableStateOf("") }
    var problem by remember { mutableStateOf<String?>(null) }
    var strange by remember { mutableStateOf(false) }
    var name by remember { mutableStateOf("") }
    var count by remember { mutableIntStateOf(0) }
    var hops by remember { mutableIntStateOf(0) }
    var tried by remember { mutableStateOf("") }
    var triedAt by remember { mutableLongStateOf(0) }
    var open by remember { mutableStateOf(false) }
    val doors = remember { Animatable(0f) }

    fun slide(to: Boolean, gently: Boolean = false) {
        if (open == to) return
        open = to
        Feel.play(if (to) Cue.Open else Cue.Close)
        if (!to) Feel.play(Cue.Land, 0.6f, 300)
        scope.launch { doors.animateTo(if (to) 1f else 0f, if (calm) tween(300) else tween(if (gently) 950 else 460, easing = doorEase)) }
    }
    fun light(number: Int) {
        Feel.play(Cue.On)
        lit = number
    }
    fun use(code: String) {
        if (stage != Stage.Looking || code.isBlank()) return
        problem = null
        stage = Stage.Linking
        hops++
        light(1)
        slide(false)
        scope.launch {
            try {
                val shown = async { delay(900) }
                val made = Wisp.computerFrom(code)
                shown.await()
                name = made.name
                light(2)
                val pause = async { delay(700) }
                val end = System.currentTimeMillis() + 5000
                while (made.id !in Wisp.servers && System.currentTimeMillis() < end) delay(80)
                pause.await()
                count = Wisp.servers[made.id]?.size ?: 0
                light(3)
                delay(520)
                stage = Stage.Linked
                hops++
                Feel.play(Cue.Bell)
                slide(true, gently = true)
                delay(4000)
                close()
            } catch (said: Said) {
                tried = code
                triedAt = System.currentTimeMillis()
                problem = said.message
                Feel.play(Cue.Wrong)
                stage = Stage.Looking
                lit = 0
                stamped = false
                corners = null
                if (!typing && !denied) slide(true)
            }
        }
    }
    fun seen(code: String?, at: List<Offset>) {
        if (stage != Stage.Looking || stamped || !open) return
        if (code == null) {
            corners = null
            if (strange) { strange = false; problem = null }
            return
        }
        if (corners == null) Feel.play(Cue.Tick)
        corners = at
        if (!code.startsWith("wisp://link/")) {
            strange = true
            problem = "That's some other code. Wisp's is under Settings, Phone, on your computer."
            return
        }
        // The one that just didn't work gets a rest before it's tried again.
        if (code == tried && System.currentTimeMillis() - triedAt < 6000) return
        stamped = true
        problem = null
        scope.launch {
            delay(330)
            Feel.play(Cue.Land)
            delay(260)
            use(code)
        }
    }

    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { yes ->
        allowed = yes
        denied = !yes
        if (yes && !typing) slide(true)
    }
    LaunchedEffect(Unit) {
        delay(460)
        if (allowed) slide(true) else ask.launch(Manifest.permission.CAMERA)
    }
    // Allowed in the phone's settings meanwhile.
    LifecycleResumeEffect(Unit) {
        if (denied && ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) { allowed = true; denied = false; if (!typing) slide(true) }
        onPauseOrDispose {}
    }
    BackHandler { if (stage != Stage.Linking) close() }

    Column(Modifier.fillMaxSize().inked().clickable(null, null) {}) {
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth().clipToBounds()) {
            val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + 48.dp
            Box(Modifier.padding(top = top).fillMaxSize().clipToBounds().drawBehind { drawRect(Color.Black) }) {
                if (stage == Stage.Linked) {
                    Scene(true, Modifier.fillMaxSize(), up = 24.dp, zoom = 1.12f)
                    if (!calm) Petals(Modifier.fillMaxSize())
                } else if (!typing && allowed) {
                    Camera(stage == Stage.Looking && open && !stamped, Modifier.fillMaxSize(), ::seen) { denied = true; slide(false) }
                    Spacer(Modifier.fillMaxSize().shade(0f to Color.Black.copy(alpha = 0.5f), 0.22f to Color.Transparent, 0.8f to Color.Transparent, 1f to Color.Black.copy(alpha = 0.45f)))
                    Seals(corners, stamped, Modifier.fillMaxSize())
                }
                val glow = animateFloatAsState(if (lit > 0) 1f else 0f, tween(500), label = "glow")
                Spacer(Modifier.fillMaxSize().drawBehind {
                    val half = size.width / 2 + 5.dp.toPx()
                    val away = doors.value * if (stage == Stage.Linked) half + 14.dp.toPx() else half - 30.dp.toPx()
                    leaf(Offset(-away, -5.dp.toPx()), Size(half, size.height + 10.dp.toPx()), glow.value)
                    leaf(Offset(size.width - half + away, -5.dp.toPx()), Size(half, size.height + 10.dp.toPx()), glow.value)
                })
            }
            Hung(lit, Modifier.padding(top = top).fillMaxWidth())
            // The beam they hang from, and the dark above it.
            Spacer(Modifier.fillMaxWidth().height(top + 2.dp).drawBehind {
                drawRect(Color(0xFF0D0908), size = Size(size.width, size.height - 20.dp.toPx()))
                slice(Art.image("wood"), 18, 17, 14.dp.toPx(), at = Offset(-13.dp.toPx(), size.height - 44.dp.toPx()), area = Size(size.width + 26.dp.toPx(), 44.dp.toPx()))
            })
            IconPress("i-close", "Close", 17.dp, Modifier.padding(start = 6.dp, top = top - 44.dp), enabled = stage != Stage.Linking) { close() }
            Ghost(if (problem != null) "g-sleep" else when (stage) { Stage.Looking -> "g-map"; Stage.Linking -> "g-lantern"; else -> "g-wave" }, hops, Modifier.align(Alignment.BottomEnd).padding(end = 20.dp).offset(y = 5.dp).width(if (stage == Stage.Linking) 118.dp else 104.dp))
        }
        Column(
            Modifier.fillMaxWidth().zIndex(1f).drawBehind {
                val out = 12.dp.toPx()
                slice(Art.image("cloth"), 22, 22, 14.dp.toPx(), tiled = true, at = Offset(-out, 0f), area = Size(size.width + out * 2, size.height + 40.dp.toPx()))
                slice(Art.image("wood"), 18, 17, 12.dp.toPx(), at = Offset(-13.dp.toPx(), -12.dp.toPx()), area = Size(size.width + 26.dp.toPx(), 34.dp.toPx()))
            }.imePadding().navigationBarsPadding().padding(22.dp, 34.dp, 22.dp, 18.dp),
            Arrangement.spacedBy(12.dp),
        ) {
            Text(when (stage) { Stage.Looking -> "Link a computer"; Stage.Linking -> if (lit < 2) "Knocking" else "It opened"; else -> "$name is linked" }, Modifier.semantics { heading() }, style = pix(27))
            val words = problem ?: when (stage) {
                Stage.Looking -> if (typing) "On your computer, press Copy as a link instead, and paste it here." else if (denied) "Wisp can't use the camera. Allow it in your phone's settings, or paste the link your computer shows." else "Hold it up to the code on your computer: Settings, Phone, Link a phone."
                Stage.Linking -> if (lit < 2) "Finding your computer. This takes a few seconds." else "Fetching what's on $name."
                Stage.Linked -> if (count == 0) "You can make a server on it from here." else if (count == 1) "Its server is ready for you." else "Its $count servers are ready for you."
            }
            Text(words, Modifier.heightIn(min = 42.dp), style = fig(16, color = if (problem == null) Ink.soft else Ink.emberSoft))
            when (stage) {
                Stage.Looking -> if (typing) {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                        Field("wisp://link/", link, { link = it }, Modifier.weight(1f), action = ImeAction.Go) { use(link) }
                        Press("Link", enabled = link.isNotBlank()) { use(link) }
                    }
                    Press("Scan the code instead", Kind.Wood, Modifier.fillMaxWidth()) { typing = false; problem = null; if (allowed) slide(true) else ask.launch(Manifest.permission.CAMERA) }
                } else {
                    if (denied) Press("Open settings", modifier = Modifier.fillMaxWidth()) { context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))) }
                    Press("Paste a link instead", Kind.Wood, Modifier.fillMaxWidth()) { typing = true; problem = null; slide(false) }
                }
                Stage.Linking -> Spacer(Modifier.height(52.dp))
                Stage.Linked -> Press("Come in", modifier = Modifier.fillMaxWidth()) { close() }
            }
        }
    }
}

/** One paper door: panes in a wooden frame, lit from behind once there's light. */
private fun androidx.compose.ui.graphics.drawscope.DrawScope.leaf(at: Offset, area: Size, glow: Float) {
    if (at.x > size.width || at.x + area.width < 0) return
    val gap = 5.dp.toPx()
    val edge = 12.dp.toPx()
    for (n in 1..4) drawRect(Color.Black, at - Offset(n * 3.dp.toPx(), 0f), Size(area.width + n * 6.dp.toPx(), area.height), 0.12f)
    slice(Art.image("wood"), 18, 17, 10.dp.toPx(), at = at, area = area)
    val foot = 62.dp.toPx()
    val wide = (area.width - edge * 2 - gap) / 2
    val tall = (area.height - edge * 2 - foot - gap * 4) / 4
    for (row in 0..3) for (column in 0..1) {
        val pane = Offset(at.x + edge + column * (wide + gap), at.y + edge + row * (tall + gap))
        slice(Art.image("paper"), 18, 17, 6.dp.toPx(), at = pane, area = Size(wide, tall))
        val inner = pane + Offset(4.dp.toPx(), 4.dp.toPx())
        val room = Size(wide - 8.dp.toPx(), tall - 8.dp.toPx())
        if (glow < 1) drawRect(Color(0xFF1C1217), inner, room, 0.42f * (1 - glow))
        if (glow > 0) drawRect(Brush.verticalGradient(listOf(Ink.amber.copy(alpha = 0.12f + row * 0.07f), Ink.amber.copy(alpha = 0.2f + row * 0.09f)), inner.y, inner.y + room.height), inner, room, glow)
    }
    slice(Art.image("field"), 13, 13, 7.dp.toPx(), at = Offset(at.x + edge, at.y + area.height - edge - foot), area = Size(area.width - edge * 2, foot))
}

/** The shrine's red seals. They drift where the code should go, and land on its corners. */
@Composable
private fun Seals(corners: List<Offset>?, stamped: Boolean, modifier: Modifier) {
    val calm = LocalCalm.current
    BoxWithConstraints(modifier) {
        val room = with(LocalDensity.current) { Size(maxWidth.toPx(), maxHeight.toPx()) }
        // Under the lanterns, on a short phone too.
        val free = maxHeight - 144.dp
        val side = with(LocalDensity.current) { minOf(maxWidth - 150.dp, 230.dp, free).toPx() / 2 }
        val middle = with(LocalDensity.current) { maxOf(maxHeight / 2, 108.dp + free / 2).toPx() }
        val places = List(4) { n ->
            val idle = Offset(room.width / 2 + if (n == 0 || n == 3) -side else side, middle + if (n < 2) -side else side)
            animateOffsetAsState(corners?.getOrNull(n) ?: idle, if (corners == null) spring(0.7f, 110f) else spring(0.72f, 460f), label = "seal")
        }
        val rest = animateFloatAsState(if (corners == null) 1f else 0f, tween(200), label = "rest")
        val press = animateFloatAsState(if (stamped) 1.25f else 1f, bouncy(700f, 0.45f), label = "stamp")
        val time = ticks(!calm)
        Spacer(Modifier.fillMaxSize().drawBehind {
            val image = Art.image("seal")
            val t = time()
            places.forEachIndexed { n, place ->
                val drift = Offset(sin(t * 1.1f + n * 1.7f), cos(t * 0.9f + n * 2.1f)) * (5.dp.toPx() * rest.value)
                val at = place.value + drift
                val wide = 30.dp.toPx() * press.value
                val dst = IntOffset((at.x - wide / 2).roundToInt(), (at.y - wide / 2).roundToInt())
                val whole = IntSize(wide.roundToInt(), wide.roundToInt())
                withTransform({ rotate(sin(t * 0.8f + n) * 9 * rest.value, at) }) {
                    val down = if (stamped) 1.dp.toPx() else 4.dp.toPx()
                    drawRect(Color.Black, Offset(dst.x + 2.dp.toPx(), dst.y + down + 1.dp.toPx()), Size(wide - 4.dp.toPx(), wide - 3.dp.toPx()), 0.35f)
                    drawImage(image, dstOffset = dst, dstSize = whole)
                }
            }
        })
    }
}

@Composable
private fun Ghost(name: String, hops: Int, modifier: Modifier) {
    val up = remember { Animatable(0f) }
    val tall = remember { Animatable(1f) }
    val calm = LocalCalm.current
    LaunchedEffect(hops) {
        if (hops == 0 || calm) return@LaunchedEffect
        launch { up.animateTo(0f, keyframes { durationMillis = 440; 0f at 90; 44f at 260; 0f at 440 }) }
        tall.animateTo(1f, keyframes { durationMillis = 630; 0.82f at 90; 1.07f at 250; 0.82f at 450; 1.03f at 540; 1f at 630 })
    }
    Pic(name, modifier.graphicsLayer {
        transformOrigin = TransformOrigin(0.5f, 1f)
        translationY = -up.value * density
        scaleY = tall.value
        scaleX = 2 - tall.value
    })
}

/** Three lanterns on a rope. They hang down whichever way the phone is held, and swing with it. */
@Composable
private fun Hung(lit: Int, modifier: Modifier) {
    val context = LocalContext.current
    val calm = LocalCalm.current
    val swing = remember { Swing(context) }
    var frame by remember { mutableLongStateOf(0) }
    DisposableEffect(Unit) {
        swing.start()
        onDispose { swing.stop() }
    }
    LaunchedEffect(calm) { while (!calm) withFrameNanos { swing.step(it); frame = it } }
    LaunchedEffect(lit) { if (lit > 0) swing.push(lit - 1) }
    val glow = List(3) { n -> animateFloatAsState(if (lit > n) 1f else 0f, tween(600), label = "hung") }
    Box(modifier.height(84.dp).semantics { contentDescription = "$lit of 3 lanterns lit" }) {
        Spacer(Modifier.fillMaxWidth().height(9.dp).rope())
        Spacer(Modifier.fillMaxSize().drawBehind {
            frame
            for (n in 0..2) {
                val x = size.width * (0.25f + 0.25f * n)
                val y = 3.dp.toPx()
                val whole = IntSize(40.dp.roundToPx(), 57.6.dp.roundToPx())
                val dst = IntOffset((x - whole.width / 2f).roundToInt(), y.roundToInt())
                val pin = Offset(x, y + 2.dp.toPx())
                withTransform({ rotate(Math.toDegrees(swing.at[n]).toFloat(), pin) }) {
                    val shine = glow[n].value
                    if (shine > 0) Offset(x, y + 30.dp.toPx()).let { drawCircle(Brush.radialGradient(listOf(Ink.amber.copy(alpha = 0.5f * shine), Color.Transparent), it, 78.dp.toPx()), 78.dp.toPx(), it) }
                    drawImage(Art.image("lantern-off"), dstOffset = dst, dstSize = whole)
                    if (shine > 0) drawImage(Art.image("lantern-on"), dstOffset = dst, dstSize = whole, alpha = shine)
                }
            }
        })
    }
}

/** Pendulums pulled by where down is. */
private class Swing(context: Context) : SensorEventListener {
    private val sensors = context.getSystemService(SensorManager::class.java)
    private val sensor = sensors.getDefaultSensor(Sensor.TYPE_GRAVITY)
    private var tilt: Double? = null
    val at = DoubleArray(3)
    private val speed = DoubleArray(3)
    private var last = 0L

    fun start() { sensor?.let { sensors.registerListener(this, it, SensorManager.SENSOR_DELAY_GAME) } }
    fun stop() = sensors.unregisterListener(this)
    fun push(n: Int) { speed[n] += if (n == 1) -3.2 else 3.2 }

    override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) {}
    override fun onSensorChanged(event: SensorEvent) {
        // It reads what holds the phone up, the other way than it's pulled. Lying flat there's no
        // down to hang to, so they go back to straight.
        tilt = atan2(event.values[0] / 9.81, maxOf(0.25, event.values[1] / 9.81)).coerceIn(-0.9, 0.9)
    }

    fun step(now: Long) {
        val passed = if (last == 0L) 0.0 else ((now - last) / 1e9).coerceIn(0.0, 0.05)
        last = now
        val down = (tilt ?: 0.0) + sin(now / 1e9 * 1.3) * 0.02
        for (n in 0..2) repeat(2) {
            speed[n] += ((down - at[n]) * (62 + n * 9) - speed[n] * 2.6) * passed / 2
            at[n] += speed[n] * passed / 2
        }
    }
}

/** What the camera sees, and where in it a code is. */
@SuppressLint("ClickableViewAccessibility")
@Composable
private fun Camera(watching: Boolean, modifier: Modifier, seen: (String?, List<Offset>) -> Unit, failed: () -> Unit) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val tell by rememberUpdatedState(seen)
    val fail by rememberUpdatedState(failed)
    val finder = remember { Finder() }
    finder.watching = watching
    val view = remember {
        PreviewView(context).apply {
            layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
            // Drawn with everything else, so the doors slide over it.
            implementationMode = PreviewView.ImplementationMode.COMPATIBLE
            scaleType = PreviewView.ScaleType.FILL_CENTER
        }
    }
    DisposableEffect(owner) {
        val main = ContextCompat.getMainExecutor(context)
        val worker = Executors.newSingleThreadExecutor()
        val coming = ProcessCameraProvider.getInstance(context)
        var gone = false
        var lost = 0L
        coming.addListener({
            if (gone) return@addListener
            runCatching {
                // The same shape for both, so what's found in one is at the same place in the other.
                val shape = AspectRatioStrategy.RATIO_4_3_FALLBACK_AUTO_STRATEGY
                val preview = Preview.Builder().setResolutionSelector(ResolutionSelector.Builder().setAspectRatioStrategy(shape).build()).build()
                preview.surfaceProvider = view.surfaceProvider
                val look = ImageAnalysis.Builder().setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                    .setResolutionSelector(ResolutionSelector.Builder().setAspectRatioStrategy(shape).setResolutionStrategy(ResolutionStrategy(android.util.Size(1280, 960), ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER)).build()).build()
                look.setAnalyzer(worker) { picture ->
                    val found = picture.use(finder::find)
                    val now = System.currentTimeMillis()
                    if (found != null) lost = now
                    if (finder.watching && (found != null || now - lost > 500)) main.execute { if (!gone) found?.let { tell(it.text, it.on(view.width.toFloat(), view.height.toFloat())) } ?: tell(null, emptyList()) }
                }
                coming.get().unbindAll()
                val provider = coming.get()
                provider.bindToLifecycle(owner, if (provider.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA)) CameraSelector.DEFAULT_BACK_CAMERA else CameraSelector.DEFAULT_FRONT_CAMERA, preview, look)
            }.onFailure { fail() }
        }, main)
        onDispose {
            gone = true
            runCatching { if (coming.isDone) coming.get().unbindAll() }
            worker.shutdown()
        }
    }
    AndroidView({ view }, modifier)
}

private class Finder {
    @Volatile var watching = false
    private val reader = QRCodeReader()
    private var bytes = ByteArray(0)

    class Found(val text: String, private val corners: List<Offset>, private val width: Float, private val height: Float) {
        /** Where the corners are in a view that the picture fills. */
        fun on(viewWidth: Float, viewHeight: Float): List<Offset> {
            val scale = maxOf(viewWidth / width, viewHeight / height)
            return corners.map { Offset(it.x * scale + (viewWidth - width * scale) / 2, it.y * scale + (viewHeight - height * scale) / 2) }
        }
    }

    fun find(picture: ImageProxy): Found? {
        if (!watching) return null
        val plane = picture.planes[0]
        val size = plane.buffer.remaining()
        if (bytes.size != plane.rowStride * picture.height) bytes = ByteArray(plane.rowStride * picture.height)
        plane.buffer.get(bytes, 0, minOf(size, bytes.size))
        val source = PlanarYUVLuminanceSource(bytes, plane.rowStride, picture.height, 0, 0, picture.width, picture.height, false)
        val result = runCatching { reader.decode(BinaryBitmap(HybridBinarizer(source)), mapOf(DecodeHintType.TRY_HARDER to true, DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE))) }.getOrNull() ?: return null
        val marks = result.resultPoints.take(3)
        if (marks.size < 3) return null
        // The marks are in the middle of three corners, three and a half dots in.
        val (low, first, right) = marks.map { Offset(it.x, it.y) }
        val dot = marks.map { (it as? FinderPattern)?.estimatedModuleSize ?: 0f }.average().toFloat()
        fun along(to: Offset) = (to - first).let { it / maxOf(1f, hypot(it.x, it.y)) } * (dot * 3.5f)
        val x = along(right)
        val y = along(low)
        val corners = listOf(first - x - y, right + x - y, right + low - first + x + y, low - x + y)
        val (w, h) = picture.width.toFloat() to picture.height.toFloat()
        return when (picture.imageInfo.rotationDegrees) {
            90 -> Found(result.text, corners.map { Offset(h - it.y, it.x) }, h, w)
            180 -> Found(result.text, corners.map { Offset(w - it.x, h - it.y) }, w, h)
            270 -> Found(result.text, corners.map { Offset(it.y, w - it.x) }, h, w)
            else -> Found(result.text, corners, w, h)
        }
    }
}
