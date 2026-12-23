package app.wisp.phone

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlinx.coroutines.delay

/** Material's own way of slowing down: fast away, long and soft into place. */
val Settle = CubicBezierEasing(0.05f, 0.7f, 0.1f, 1f)

fun <T> bouncy(stiffness: Float = 520f, damping: Float = 0.62f) = spring<T>(damping, stiffness)

// MARK: Pressing

enum class Kind { Paper, Wood, Danger }

/** The main thing to press is paper, the rest is wood. */
@Composable
fun Press(text: String, kind: Kind = Kind.Paper, modifier: Modifier = Modifier, small: Boolean = false, enabled: Boolean = true, icon: String? = null, lead: (@Composable () -> Unit)? = null, press: () -> Unit) {
    val touch = remember { MutableInteractionSource() }
    val down by touch.collectIsPressedAsState()
    val give = animateFloatAsState(if (down) 1f else 0f, bouncy(900f), label = "press")
    val color = when (kind) { Kind.Paper -> Ink.paperInk; Kind.Danger -> Ink.emberSoft; else -> Ink.cream }
    LaunchedEffect(down) { if (down) Feel.play(Cue.Press) }
    Row(
        modifier
            .graphicsLayer {
                scaleX = 1 - 0.025f * give.value
                scaleY = scaleX
                translationY = 2.dp.toPx() * give.value
                alpha = if (enabled) 1f else 0.5f
            }
            .defaultMinSize(minHeight = if (small) 40.dp else 52.dp)
            .then(if (kind == Kind.Paper) Modifier.parchment() else Modifier.wood())
            .clickable(touch, null, enabled, role = Role.Button, onClick = press)
            .padding(horizontal = if (small) 16.dp else 20.dp),
        Arrangement.spacedBy(9.dp, Alignment.CenterHorizontally), Alignment.CenterVertically,
    ) {
        if (icon != null) Pic(icon, Modifier.size(if (small) 16.dp else 18.dp))
        lead?.invoke()
        Text(text, style = fig(if (small) 15 else 17, Bold, color), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** A row you can press: it lights up under the finger. */
fun Modifier.row(enabled: Boolean = true, press: () -> Unit) = clickable(null, ripple(color = Ink.amber), enabled, role = Role.Button) { Feel.play(Cue.Tap); press() }

/** A button that's only a picture: it gives a little and clicks. */
@Composable
fun IconPress(icon: String, words: String, size: Dp = 20.dp, modifier: Modifier = Modifier, turn: Float = 0f, quiet: Boolean = false, enabled: Boolean = true, press: () -> Unit) {
    val touch = remember { MutableInteractionSource() }
    val down by touch.collectIsPressedAsState()
    val scale = animateFloatAsState(if (down && !LocalCalm.current) 0.86f else 1f, bouncy(), label = "icon")
    LaunchedEffect(down) { if (down && !quiet) Feel.play(Cue.Tap) }
    Box(
        modifier.size(48.dp).graphicsLayer { scaleX = scale.value; scaleY = scale.value }.clickable(touch, null, enabled, words, Role.Button, press).semantics { contentDescription = words }
            .drawBehind { drawCircle(Ink.ink, 22.dp.toPx(), alpha = 0.6f) },
        Alignment.Center,
    ) { Pic(icon, Modifier.size(size).graphicsLayer { rotationZ = turn }) }
}

@Composable
fun BackButton() = IconPress("i-chevron", "Back", 20.dp, turn = 180f, quiet = true) { Wisp.back() }

// MARK: Rows

/** A walnut frame around rows, with a line between them. */
@Composable
fun Frame(modifier: Modifier = Modifier, rows: @Composable () -> Unit) {
    var lines by remember { mutableStateOf(listOf<Int>()) }
    Layout(rows, modifier.fillMaxWidth().framed().padding(8.dp).drawBehind {
        for (y in lines) drawRect(Ink.line, Offset(9.dp.toPx(), y.toFloat()), Size(size.width - 18.dp.toPx(), 1.dp.toPx()), alpha = 0.6f)
    }) { parts, space ->
        val placed = parts.map { it.measure(space.copy(minWidth = space.maxWidth, minHeight = 0)) }.filter { it.height > 0 }
        lines = placed.dropLast(1).runningFold(0) { y, one -> y + one.height }.drop(1)
        layout(space.maxWidth, placed.sumOf { it.height }) {
            var y = 0
            placed.forEach { it.placeRelative(0, y); y += it.height }
        }
    }
}

private val rowPadding = PaddingValues(horizontal = 9.dp, vertical = 9.dp)

@Composable
fun Line(
    title: String, sub: String? = null, modifier: Modifier = Modifier, bad: Boolean = false, lines: Int = 2, padding: PaddingValues = rowPadding,
    lead: (@Composable () -> Unit)? = null, end: (@Composable RowScope.() -> Unit)? = null,
) {
    Row(modifier.fillMaxWidth().heightIn(min = 62.dp).padding(padding), Arrangement.spacedBy(13.dp), Alignment.CenterVertically) {
        lead?.invoke()
        Column(Modifier.weight(1f)) {
            Text(title, style = fig(16.5, Semi), maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (!sub.isNullOrEmpty()) Text(sub, style = fig(14.5, color = if (bad) Ink.emberSoft else Ink.soft), maxLines = lines, overflow = TextOverflow.Ellipsis)
        }
        end?.invoke(this)
    }
}

/** A row with a button at its end. */
@Composable
fun Offer(title: String, sub: String?, button: String, kind: Kind = Kind.Wood, enabled: Boolean = true, lead: (@Composable () -> Unit)? = null, press: () -> Unit) =
    Line(title, sub, lead = lead) { Press(button, kind, small = true, enabled = enabled, press = press) }

@Composable
fun Chevron() = Pic("i-chevron", Modifier.size(15.dp).alpha(0.75f))

/** A row that opens a screen, with its picture. */
@Composable
fun Door(icon: String, title: String, sub: String? = null, route: Route, bad: Boolean = false) {
    Line(title, sub, Modifier.opens(route).row { Wisp.open(route) }, bad, lead = { Pic(icon, Modifier.size(34.dp)) }) { Chevron() }
}

/** A switch: the lantern slides over and lights. */
@Composable
fun Switch(title: String, sub: String? = null, on: Boolean, modifier: Modifier = Modifier, enabled: Boolean = true, words: String = title, set: (Boolean) -> Unit) {
    // Where it was put, until the computer says so too.
    var wanted by remember { mutableStateOf<Boolean?>(null) }
    val now = wanted ?: on
    LaunchedEffect(on) { wanted = null }
    LaunchedEffect(wanted) { if (wanted != null) { delay(6000); wanted = null } }
    val slide by animateDpAsState(if (now) 31.dp else 7.dp, bouncy(480f, 0.6f), label = "switch")
    Row(
        modifier.toggleable(now, remember { MutableInteractionSource() }, null, enabled, Role.Switch) { Feel.play(if (it) Cue.On else Cue.Off); wanted = it; set(it) }
            .semantics { contentDescription = words }.alpha(if (enabled) 1f else 0.5f).padding(end = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (title.isNotEmpty()) Line(title, sub, Modifier.weight(1f), lines = 6)
        Box(Modifier.size(62.dp, 34.dp).slice("track", 17, 12, 9.dp), Alignment.CenterStart) { Lantern(now, 24.dp, Modifier.offset { IntOffset(slide.roundToPx(), 0) }) }
    }
}

@Composable
fun Seal(count: Int, modifier: Modifier = Modifier) {
    AnimatedVisibility(count > 0, modifier, enter = scaleIn(bouncy()) + fadeIn(), exit = scaleOut() + fadeOut()) {
        Text(
            if (count > 99) "99+" else "${maxOf(1, count)}", Modifier.defaultMinSize(22.dp, 22.dp).slice("seal", 14, 14, 5.dp).padding(horizontal = 6.dp, vertical = 3.dp).semantics { contentDescription = "$count unread" },
            style = fig(12.5, Bold, Color(0xFFFFF2E3)), textAlign = TextAlign.Center,
        )
    }
}

@Composable
fun Heading(text: String, modifier: Modifier = Modifier) = Text(text, modifier.padding(top = 26.dp, bottom = 9.dp).semantics { heading() }, style = pix(18))

@Composable
fun Small(text: String, modifier: Modifier = Modifier, color: Color = Ink.soft) = Text(text, modifier.fillMaxWidth().padding(top = 8.dp), style = fig(13.5, color = color))

/** Something isn't there, and what to do about it. */
@Composable
fun Empty(ghost: String, title: String, sub: String? = null, modifier: Modifier = Modifier) {
    Row(modifier.fillMaxWidth().padding(top = 30.dp, bottom = 10.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Pic(ghost, 92.dp)
        Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(title, style = fig(16.5, Semi))
            if (sub != null) Text(sub, style = fig(15, color = Ink.soft))
        }
    }
}

@Composable
fun Waiting(modifier: Modifier = Modifier) {
    var lit by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { while (true) { lit = !lit; delay(900) } }
    Box(modifier.fillMaxWidth().padding(vertical = 34.dp).semantics { contentDescription = "Loading" }, Alignment.Center) { Lantern(lit, 26.dp) }
}

// MARK: Writing

/** A place to type, in a walnut frame. */
@Composable
fun Field(
    placeholder: String, text: String, change: (String) -> Unit, modifier: Modifier = Modifier, multiline: Boolean = false, names: Boolean = true, enabled: Boolean = true,
    action: ImeAction = if (multiline) ImeAction.Default else ImeAction.Done, done: (() -> Unit)? = null,
) {
    var focused by remember { mutableStateOf(false) }
    val focus = LocalFocusManager.current
    BasicTextField(
        text, change, modifier.fillMaxWidth().onFocusChanged { focused = it.isFocused }.semantics { contentDescription = placeholder }, enabled, textStyle = fig(17), cursorBrush = SolidColor(Ink.amber), singleLine = !multiline, maxLines = if (multiline) 5 else 1,
        // Names and codes are left as they're typed.
        keyboardOptions = KeyboardOptions(if (names) KeyboardCapitalization.None else KeyboardCapitalization.Sentences, !names, imeAction = action),
        keyboardActions = KeyboardActions { if (done != null) done() else focus.clearFocus() },
    ) { inner ->
        Box(Modifier.defaultMinSize(minHeight = 50.dp).drawBehind { drawRect(Ink.lacquer, Offset(5.dp.toPx(), 5.dp.toPx()), Size(size.width - 10.dp.toPx(), size.height - 10.dp.toPx())) }.field(focused).padding(horizontal = 18.dp, vertical = 13.dp), Alignment.CenterStart) {
            if (text.isEmpty()) Text(placeholder, style = fig(17, color = Color(0xFFB59C7D)), maxLines = 1, overflow = TextOverflow.Ellipsis)
            inner()
        }
    }
}

/** A name to add to something, with its button. */
@Composable
fun AddLine(placeholder: String, button: String = "Add", modifier: Modifier = Modifier, add: (String) -> Unit) {
    var name by remember { mutableStateOf("") }
    val go = { name.trim().let { if (it.isNotEmpty()) { name = ""; add(it) } } }
    Row(modifier.padding(vertical = 10.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        Field(placeholder, name, { name = it }, Modifier.weight(1f), done = go)
        Press(button, small = true, enabled = name.isNotBlank()) { go() }
    }
}

/** Where you write, with the paper button that sends it. */
@Composable
fun WriteBar(placeholder: String, text: String, change: (String) -> Unit, modifier: Modifier = Modifier, multiline: Boolean = false, enabled: Boolean = true, send: () -> Unit) {
    Row(modifier, Arrangement.spacedBy(8.dp), Alignment.Bottom) {
        Field(placeholder, text, change, Modifier.weight(1f), multiline, names = !multiline, enabled = enabled, action = if (multiline) ImeAction.Default else ImeAction.Send, done = send)
        val touch = remember { MutableInteractionSource() }
        val down by touch.collectIsPressedAsState()
        val scale = animateFloatAsState(if (down) 0.9f else 1f, bouncy(), label = "send")
        val can = enabled && text.isNotBlank()
        Box(
            Modifier.size(50.dp).graphicsLayer { scaleX = scale.value; scaleY = scale.value; alpha = if (can) 1f else 0.6f }.parchment().clickable(touch, null, can, role = Role.Button, onClick = send).semantics { contentDescription = "Send" },
            Alignment.Center,
        ) { Pic("i-play", Modifier.size(19.dp)) }
    }
}

/** A number or words, saved when you're done with it. */
@Composable
fun Fill(title: String, now: String, sub: String? = null, number: Boolean = false, set: (String) -> Unit) {
    var text by remember { mutableStateOf(now) }
    var focused by remember { mutableStateOf(false) }
    val focus = LocalFocusManager.current
    LaunchedEffect(now) { if (!focused) text = now }
    val save = {
        val new = text.trim()
        if (new != now) { if (number && new.toLongOrNull() == null) text = now else set(new) }
    }
    val box: @Composable (Modifier) -> Unit = { modifier ->
        BasicTextField(
            text, { text = it }, modifier.height(42.dp).onFocusChanged { if (focused && !it.isFocused) save(); focused = it.isFocused }.semantics { contentDescription = title }, textStyle = fig(16, Semi).copy(textAlign = if (number) TextAlign.End else TextAlign.Start), cursorBrush = SolidColor(Ink.amber), singleLine = true,
            keyboardOptions = KeyboardOptions(KeyboardCapitalization.None, false, if (number) KeyboardType.Number else KeyboardType.Text, ImeAction.Done), keyboardActions = KeyboardActions { focus.clearFocus() },
        ) { inner -> Box(Modifier.drawBehind { drawRect(Ink.ink, Offset(4.dp.toPx(), 4.dp.toPx()), Size(size.width - 8.dp.toPx(), size.height - 8.dp.toPx())) }.field(focused, 7.dp).padding(horizontal = 14.dp), Alignment.CenterStart) { inner() } }
    }
    if (number) Line(title, sub) { box(Modifier.width(104.dp)) } else Column(Modifier.fillMaxWidth().padding(horizontal = 9.dp, vertical = 12.dp), Arrangement.spacedBy(7.dp)) {
        Column {
            Text(title, style = fig(16.5, Semi))
            if (sub != null) Text(sub, style = fig(14.5, color = Ink.soft))
        }
        box(Modifier.fillMaxWidth())
    }
}

// MARK: Menus and sheets

/** The phone's own menu, in Wisp's frame. */
@Composable
fun Menu(open: Boolean, close: () -> Unit, items: @Composable ColumnScope.() -> Unit) {
    DropdownMenu(open, close, Modifier.widthIn(min = 180.dp), shape = RectangleShape, containerColor = Color(0xFF241814), shadowElevation = 10.dp, border = androidx.compose.foundation.BorderStroke(2.dp, Color(0xFF6D422C)), content = items)
}

@Composable
fun Item(text: String, danger: Boolean = false, on: Boolean = false, press: () -> Unit) {
    DropdownMenuItem({ Text(text, style = fig(16, if (on) Bold else FontMedium, if (danger) Ink.emberSoft else if (on) Ink.amber else Ink.cream)) }, { Feel.play(Cue.Tick); press() }, trailingIcon = if (on) { { Lantern(true, 14.dp) } } else null)
}

private val FontMedium = androidx.compose.ui.text.font.FontWeight.Medium

/** Picking one of a few. */
@Composable
fun Pick(title: String, options: List<Pair<String, String>>, now: String, sub: String? = null, set: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Line(title, sub) {
        Box {
            Press(options.firstOrNull { it.first == now }?.second ?: now, Kind.Wood, small = true) { open = true }
            Menu(open, { open = false }) { for ((id, name) in options) Item(name, on = id == now) { open = false; if (id != now) set(id) } }
        }
    }
}

/** A sheet of cloth from the bottom, as tall as what's in it. It leaves by itself when its thing goes. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun <T : Any> ClothSheet(item: T?, close: () -> Unit, content: @Composable ColumnScope.(T) -> Unit) {
    var kept by remember { mutableStateOf(item) }
    if (item != null && item != kept) kept = item
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    LaunchedEffect(item == null) {
        if (item != null) Feel.play(Cue.Sheet) else if (kept != null) {
            Feel.play(Cue.Sheet, 0.5f)
            state.hide()
            kept = null
        }
    }
    val shown = kept ?: return
    ModalBottomSheet(close, sheetState = state, shape = RectangleShape, containerColor = Color.Transparent, contentColor = Ink.cream, tonalElevation = 0.dp, scrimColor = Color.Black.copy(alpha = 0.6f), dragHandle = null, contentWindowInsets = { WindowInsets(0) }) {
        val rod = Art.image("rod-bottom")
        val cloth = Art.image("cloth")
        Box {
            Column(
                Modifier.fillMaxWidth().clipToBounds().drawBehind {
                    val out = 12.dp.toPx()
                    slice(cloth, 22, 22, 14.dp.toPx(), tiled = true, at = Offset(-out, 8.dp.toPx()), area = Size(size.width + out * 2, size.height + 40.dp.toPx()))
                    slice(rod, 18, 11, 10.dp.toPx(), area = Size(size.width, 21.dp.toPx()))
                }.imePadding().navigationBarsPadding().verticalScroll(rememberScrollState()).padding(22.dp, 38.dp, 22.dp, 18.dp),
            ) { content(shown) }
            // The app's own sign is behind the sheet.
            Notice(Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = 14.dp), onlyBad = true)
        }
    }
}

@Composable
fun ClothSheet(open: Boolean, close: () -> Unit, content: @Composable ColumnScope.() -> Unit) = ClothSheet(if (open) Unit else null, close) { content() }

@Composable
fun SheetTitle(title: String, sub: String? = null) {
    Column(Modifier.fillMaxWidth().padding(bottom = 14.dp), Arrangement.spacedBy(6.dp)) {
        Text(title, Modifier.semantics { heading() }, style = pix(25))
        if (!sub.isNullOrEmpty()) Text(sub, style = fig(16, color = Color(0xFFDBC4A3)))
    }
}

/** A question, in the middle of the screen, with its answers side by side. */
@Composable
fun Asking() {
    val question = Wisp.question ?: return
    val seen = remember(question) { MutableTransitionState(false).apply { targetState = true } }
    Dialog({ Wisp.question = null }, DialogProperties(usePlatformDefaultWidth = false)) {
        AnimatedVisibility(seen, enter = scaleIn(tween(280, easing = Settle), 0.9f) + fadeIn(tween(160))) {
            Column(Modifier.padding(horizontal = 28.dp).widthIn(max = 420.dp).cloth().padding(24.dp, 26.dp, 24.dp, 22.dp)) {
                SheetTitle(question.title, question.text)
                Row(Modifier.padding(top = 6.dp), Arrangement.spacedBy(10.dp)) {
                    Press(question.no, if (question.danger) Kind.Paper else Kind.Wood, Modifier.weight(1f)) { Wisp.question = null }
                    Press(question.yes, if (question.danger) Kind.Danger else Kind.Paper, Modifier.weight(1f)) { Wisp.question = null; question.action() }
                }
            }
        }
    }
    LaunchedEffect(question) { Feel.play(Cue.Sheet) }
}

// MARK: The shrine

/** The shrine at night, and with its lanterns lit. `up` is how far the picture is moved up. */
@Composable
fun Scene(lit: Boolean, modifier: Modifier = Modifier, up: Dp = 0.dp, zoom: Float = 1f) {
    val glow = animateFloatAsState(if (lit) 1f else 0f, tween(if (lit) 1500 else 600, easing = CubicBezierEasing(0.3f, 0f, 0.2f, 1f)), label = "scene")
    Spacer(modifier.clipToBounds().drawBehind {
        val width = size.width * zoom
        val whole = IntSize(width.roundToInt(), (width * 941 / 680).roundToInt())
        val at = IntOffset(((size.width - width) / 2).roundToInt(), -up.roundToPx())
        if (glow.value < 1f) drawImage(Art.image("night"), dstOffset = at, dstSize = whole)
        if (glow.value > 0f) drawImage(Art.image("lit"), dstOffset = at, dstSize = whole, alpha = glow.value)
    })
}

fun Modifier.shade(vararg stops: Pair<Float, Color>): Modifier {
    val brush = Brush.verticalGradient(*stops)
    return drawBehind { drawRect(brush) }
}

/** Seconds, thirty times each: enough for what drifts, and half the work. Stands still when it isn't seen. */
@Composable
fun ticks(run: Boolean): () -> Float {
    val now = remember { mutableFloatStateOf(0f) }
    val moves = run && LocalShown.current
    LaunchedEffect(moves) {
        if (!moves) return@LaunchedEffect
        var last = 0L
        while (true) withFrameNanos {
            if (last == 0L) last = it
            if (it - last >= 30_000_000) {
                now.floatValue += minOf(0.1f, (it - last) / 1e9f)
                last = it
            }
        }
    }
    return { now.floatValue }
}

/** Petals. Where each one is follows from the time, so there's nothing to keep. */
@Composable
fun Petals(modifier: Modifier = Modifier, strength: Float = 1f) {
    val time = ticks(true)
    val pictures = remember { (1..3).map { Art.image("petal$it") } }
    Spacer(modifier.clipToBounds().drawBehind {
        val t = time() + 40
        for (n in 0..6) {
            val life = 13f + n % 3 * 2
            val turn = (t + n * 2.17f) / life
            val age = turn % 1f
            val seed = sin(turn.toInt() * 12.9898f + n * 78.233f) * 43758.547f
            val place = seed - kotlin.math.floor(seed)
            val image = pictures[n % 3]
            val width = (9 + n % 3 * 2).dp.toPx()
            val y = -14.dp.toPx() + age * life * (27 + n % 4 * 4).dp.toPx()
            if (y > size.height) continue
            val x = place * (size.width + 120.dp.toPx()) - age * 120.dp.toPx() + sin(t * 0.9f + n) * 9.dp.toPx()
            withTransform({ translate(x, y); rotate(t * (22 + n * 5) + n * 60, Offset.Zero) }) {
                drawImage(image, dstOffset = IntOffset((-width / 2).roundToInt(), (-width / 2).roundToInt()), dstSize = IntSize(width.roundToInt(), (width * image.height / image.width).roundToInt()), alpha = (1f - age * 0.75f) * strength)
            }
        }
    })
}

/** The straw-hat ghost: breathes, blinks, and sleeps when the server does. */
@Composable
fun Mascot(awake: Boolean, width: Dp, modifier: Modifier = Modifier) {
    val calm = LocalCalm.current
    val time = ticks(!calm)
    var shut by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { while (true) { delay((2400..5600L).random()); shut = true; delay(130); shut = false } }
    val up by animateFloatAsState(if (awake) 1f else 0f, tween(500), label = "awake")
    val body = Art.image("ghost")
    Box(modifier.size(width, width * body.height / body.width).graphicsLayer {
        val breath = sin(time() * 1.75f)
        transformOrigin = TransformOrigin(0.5f, 1f)
        scaleX = 1 + 0.0075f * breath
        scaleY = 1 - 0.0075f * breath
    }.drawBehind {
        if (up > 0) {
            drawImage(body, dstSize = IntSize(size.width.roundToInt(), size.height.roundToInt()), alpha = up)
            fun eye(name: String, x: Float, y: Float, w: Float, h: Float) {
                val image = Art.image(name)
                val fit = minOf(size.width * w / image.width, size.height * h / image.height)
                val wide = image.width * fit
                val tall = image.height * fit
                drawImage(image, dstOffset = IntOffset((size.width * x - wide / 2).roundToInt(), (size.height * y - tall / 2).roundToInt()), dstSize = IntSize(wide.roundToInt(), tall.roundToInt()), alpha = up)
            }
            eye(if (shut) "shutL" else "eyeL", 0.608f, 0.412f, if (shut) 0.088f else 0.056f, if (shut) 0.09f else 0.176f)
            eye(if (shut) "shutR" else "eyeR", 0.776f, 0.399f, if (shut) 0.088f else 0.058f, if (shut) 0.09f else 0.176f)
        }
        if (up < 1) {
            val asleep = Art.image("g-sleep")
            val wide = size.width * 1.15f
            val tall = wide * asleep.height / asleep.width
            drawImage(asleep, dstOffset = IntOffset(((size.width - wide) / 2).roundToInt(), (size.height - tall).roundToInt()), dstSize = IntSize(wide.roundToInt(), tall.roundToInt()), alpha = 0.85f * (1 - up))
        }
    })
}

// MARK: Pages

/** A tab's top: its name over a strip of the scene. */
@Composable
fun Top(title: String, lit: Boolean, end: @Composable RowScope.() -> Unit = {}) {
    Box(Modifier.fillMaxWidth().height(176.dp), Alignment.BottomStart) {
        Scene(lit, Modifier.fillMaxSize(), up = 40.dp)
        Spacer(Modifier.fillMaxSize().shade(0f to Ink.ink.copy(alpha = 0.25f), 0.6f to Ink.ink.copy(alpha = 0.75f), 1f to Ink.ink))
        Row(Modifier.fillMaxWidth().padding(start = 18.dp, end = 14.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(title, Modifier.weight(1f).semantics { heading() }, style = pix(35).copy(shadow = Shadow(Color.Black.copy(alpha = 0.5f), Offset(0f, 8f))))
            end()
        }
    }
}

/** Scrolling down tucks the dock's icons away; scrolling up brings them back. */
@Composable
fun DuckDock(scroll: ScrollState) {
    LaunchedEffect(scroll) {
        var was = 0
        snapshotFlow { scroll.value }.collect { now ->
            if (now > was + 6 && now > 100) Wisp.low = true else if (now < was - 6 || now < 20) Wisp.low = false
            was = now
        }
    }
}

/** A tab's own page. Once the picture at the top has gone by, its name stays. */
@Composable
fun TabPage(tab: Tab, name: String, after: Dp, content: @Composable ColumnScope.() -> Unit) {
    val scroll = rememberScrollState()
    DuckDock(scroll)
    LaunchedEffect(Unit) {
        var first = true
        snapshotFlow { Wisp.toTop }.collect { if (!first && Wisp.tab == tab) scroll.animateScrollTo(0, tween(420, easing = Settle)); first = false }
    }
    Box(Modifier.fillMaxSize().inked()) {
        Pull({ Wisp.wake() }) { Column(Modifier.fillMaxSize().verticalScroll(scroll).padding(bottom = 150.dp), content = content) }
        KeptName(name, scroll, after)
    }
}

@Composable
fun BoxScope.KeptName(name: String, scroll: ScrollState, after: Dp) {
    val gone by remember(after) { derivedStateOf { scroll.value > after.value * 2.6f } }
    val shown = animateFloatAsState(if (gone) 1f else 0f, tween(180), label = "name")
    Text(
        name, Modifier.align(Alignment.TopCenter).graphicsLayer { alpha = shown.value }.fillMaxWidth().shade(0f to Ink.ink, 0.8f to Ink.ink.copy(alpha = 0.96f), 1f to Color.Transparent).statusBarsPadding().padding(start = 60.dp, end = 60.dp, top = 10.dp, bottom = 22.dp).clearAndSetSemantics {},
        style = pix(20), textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis,
    )
}

/** A screen that's been opened: a way back, its name, and what's in it. */
@Composable
fun Page(title: String, sub: String? = null, end: @Composable RowScope.() -> Unit = {}, content: @Composable ColumnScope.() -> Unit) {
    val scroll = rememberScrollState()
    DuckDock(scroll)
    Column(Modifier.fillMaxSize().inked().statusBarsPadding().imePadding()) {
        TopLine(title, sub, end)
        Column(Modifier.fillMaxSize().clipToBounds().verticalScroll(scroll).padding(start = 18.dp, end = 18.dp, top = 2.dp, bottom = 140.dp), content = content)
    }
}

@Composable
fun TopLine(title: String, sub: String? = null, end: @Composable RowScope.() -> Unit = {}) {
    Row(Modifier.fillMaxWidth().padding(start = 8.dp, end = 16.dp).heightIn(min = 54.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
        BackButton()
        Column(Modifier.weight(1f)) {
            Text(title, Modifier.semantics { heading() }, style = pix(23), maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (sub != null) Text(sub, style = fig(13.5, color = Ink.soft), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        end()
    }
}

/** Long lists come in a few rows at a time, so a page opens at once whatever's on it. */
@Composable
fun <T> gradually(all: List<T>, first: Int = 9): List<T> {
    var most by remember { mutableIntStateOf(first) }
    LaunchedEffect(all.size) {
        if (all.size <= most) return@LaunchedEffect
        delay(380)
        while (most < all.size) { withFrameNanos {}; most += 4 }
    }
    return if (all.size <= most) all else all.subList(0, most)
}
