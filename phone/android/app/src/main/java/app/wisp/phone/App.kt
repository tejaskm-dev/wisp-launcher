package app.wisp.phone

import android.app.Application
import android.content.Intent
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.PredictiveBackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.AnimatedVisibilityScope
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.Crossfade
import androidx.compose.animation.ExperimentalSharedTransitionApi
import androidx.compose.animation.SharedTransitionLayout
import androidx.compose.animation.SharedTransitionScope
import androidx.compose.animation.core.SeekableTransitionState
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.rememberTransition
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusManager
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import java.util.concurrent.CancellationException
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

class WispApp : Application() {
    override fun onCreate() {
        super.onCreate()
        Taste.load(this)
        Letters.load(assets)
        Art.load(assets)
        Feel.load(this)
        Wisp.start(this)
        Updates.start(this)
    }
}

class MainActivity : ComponentActivity() {
    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        enableEdgeToEdge(SystemBarStyle.dark(0), SystemBarStyle.dark(0))
        setContent { Root() }
        if (saved == null) intent.data?.let(Wisp::visit)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        intent.data?.let(Wisp::visit)
    }

    override fun onStart() {
        super.onStart()
        Wisp.appeared()
    }

    override fun onStop() {
        super.onStop()
        if (!isChangingConfigurations) Wisp.left()
    }
}

/** This tab is the one on screen: what drifts on the others stands still. */
val LocalShown = compositionLocalOf { true }

private val colours = darkColorScheme(primary = Ink.amber, onPrimary = Ink.paperInk, background = Ink.ink, surface = Ink.lacquer, onSurface = Ink.cream, onBackground = Ink.cream)

@Composable
fun Root() {
    val context = LocalContext.current
    // The phone's own "remove animations" sets this to nothing.
    val phoneCalm = remember { Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
    val calm = phoneCalm || Taste.calm
    val density = LocalDensity.current
    val bottom = maxOf(WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding(), 10.dp)
    val focus = LocalFocusManager.current
    MaterialTheme(colours) {
        CompositionLocalProvider(LocalCalm provides calm, LocalDensity provides Density(density.density, minOf(density.fontScale, 1.5f))) {
            Box(Modifier.fillMaxSize().inked()) {
                Crossfade(Wisp.isNew && Wisp.ready, animationSpec = tween(400), label = "linked") { alone ->
                    if (alone) Welcome() else Box(Modifier.fillMaxSize()) {
                        BackHandler(Wisp.tab != Tab.Home && Wisp.path.isEmpty()) { Feel.play(Cue.Tap); Wisp.tab = Tab.Home }
                        Tab.entries.forEach { Kept(it) }
                        val away by animateDpAsState(if (Wisp.hidesDock) bottom + 150.dp else 0.dp, if (calm) snap() else spring(0.86f, 420f), label = "dock")
                        Dock(bottom, Modifier.align(Alignment.BottomCenter).zIndex(2f).offset { IntOffset(0, away.roundToPx()) })
                    }
                }
                Notice(Modifier.align(Alignment.BottomCenter).imePadding().padding(bottom = bottom + if (Wisp.hidesDock || Wisp.isNew) 74.dp else 112.dp))
                Linking()
            }
            Asking()
            ClothSheet(Wisp.joining, { Wisp.joining = null }) { JoinSheet(it) }
            ClothSheet(Wisp.choosing, { Wisp.choosing = false }) { ChooseAccount() }
            ClothSheet(Wisp.naming, { Wisp.naming = false }) { GamertagSheet() }
            ClothSheet(Wisp.door, { Wisp.door = null }) { JoinFriend(it) }
            ClothSheet(Wisp.inviting, { Wisp.inviting = null }) { InviteSheet(it) }
            // One opened before Wisp is set up waits for the welcome to be over.
            ClothSheet(if (Wisp.ready && !Wisp.isNew) Wisp.invited else null, { Wisp.invited = null }) { Invited(it) }
            ClothSheet(Wisp.reporting, { Wisp.reporting = null }) { ReportSheet(it) }
            ClothSheet(Wisp.policy, { Wisp.policy = null }) { LegalSheet(it) }
        }
    }
    LaunchedEffect(Wisp.tab) {
        Taste.was(Wisp.tab)
        // The tabs are kept, and so would be a keyboard that was open in the one you left.
        focus.clearFocus()
    }
}

// MARK: Tabs and pages

/**
 * A tab is made the first time it's opened, or a little before, and kept as it was left. The tabs lie
 * side by side the way the dock has them, so pressing one further right brings it in from the right.
 */
@Composable
private fun Kept(tab: Tab) {
    val shown = Wisp.tab == tab
    val calm = LocalCalm.current
    var made by remember { mutableStateOf(shown) }
    LaunchedEffect(shown) {
        if (!shown) delay(500L + 200 * tab.ordinal)
        made = true
    }
    val alpha = animateFloatAsState(if (shown) 1f else 0f, if (shown) tween(260, 50) else tween(170), label = "tab")
    val side = animateFloatAsState(if (shown || calm) 0f else if (tab < Wisp.tab) -1f else 1f, if (calm) snap() else spring(0.8f, 210f), label = "side")
    if (!made && !shown) return
    CompositionLocalProvider(LocalShown provides shown) {
        Box(
            Modifier.fillMaxSize().zIndex(if (shown) 1f else 0f).graphicsLayer {
                this.alpha = alpha.value
                // Out of the way of fingers, too.
                translationX = if (alpha.value == 0f && !shown) size.width * 2 else side.value * 110.dp.toPx()
                val size = 1 - 0.035f * kotlin.math.abs(side.value)
                scaleX = size
                scaleY = size
            },
        ) { Pages(tab, shown) }
    }
}

/** Where a page grows from, and into. */
@OptIn(ExperimentalSharedTransitionApi::class)
private class Growing(val shared: SharedTransitionScope, val seen: AnimatedVisibilityScope, val sources: MutableSet<Route>)

private val LocalGrowing = compositionLocalOf<Growing?> { null }

/** The pages of a tab, one on top of the other. Swiping back shows where it leads before you let go. */
@OptIn(ExperimentalSharedTransitionApi::class)
@Composable
private fun Pages(tab: Tab, shown: Boolean) {
    val calm = LocalCalm.current
    val scope = rememberCoroutineScope()
    val path = Wisp.paths[tab].orEmpty()
    val state = remember { SeekableTransitionState(path) }
    val sources = remember { HashSet<Route>() }
    val grew = remember { HashSet<Route>() }
    val kept = rememberSaveableStateHolder()
    LaunchedEffect(path) {
        path.lastOrNull()?.let { if (path.size > state.currentState.size) { if (it in sources) grew += it else grew -= it } }
        if (state.currentState != path || state.targetState != path) state.animateTo(path)
        // What was typed or scrolled on a page that's gone goes with it.
        grew.retainAll(path.toSet())
    }
    PredictiveBackHandler(shown && path.isNotEmpty() && !Wisp.linking) { swipe ->
        val before = path.dropLast(1)
        try {
            swipe.collect { if (!calm) state.seekTo(it.progress * 0.55f, before) }
            Wisp.back()
        } catch (stopped: CancellationException) {
            scope.launch {
                animate(state.fraction, 0f, animationSpec = tween(180)) { value, _ -> scope.launch { if (value > 0) state.seekTo(value, before) else state.snapTo(path) } }
            }
            throw stopped
        }
    }
    SharedTransitionLayout(Modifier.fillMaxSize()) {
        rememberTransition(state, "pages").AnimatedContent(
            Modifier.fillMaxSize(),
            transitionSpec = {
                val opening = targetState.size > initialState.size
                val page = if (opening) targetState.last() else initialState.lastOrNull()
                val time = if (opening) 400 else 340
                val change = when {
                    calm -> ContentTransform(fadeIn(tween(200)), fadeOut(tween(200)))
                    // It grows over the one below, which only dims.
                    page in grew || (opening && page in sources) -> if (opening) ContentTransform(fadeIn(tween(1)), fadeOut(tween(time), 0.5f)) else ContentTransform(fadeIn(tween(time), 0.5f), fadeOut(tween(time, easing = Settle)))
                    opening -> ContentTransform(slideInHorizontally(tween(time, easing = Settle)) { it / 5 } + fadeIn(tween(200)), slideOutHorizontally(tween(time, easing = Settle)) { -it / 12 } + fadeOut(tween(time), 0.5f))
                    else -> ContentTransform(slideInHorizontally(tween(time, easing = Settle)) { -it / 12 } + fadeIn(tween(time), 0.5f), slideOutHorizontally(tween(time, easing = Settle)) { it / 5 } + fadeOut(tween(200)))
                }
                change.apply { targetContentZIndex = targetState.size.toFloat() }
            },
            contentKey = { "${it.size} ${it.lastOrNull()}" },
        ) { at ->
            val route = at.lastOrNull()
            val here = this
            CompositionLocalProvider(LocalGrowing provides if (calm) null else Growing(this@SharedTransitionLayout, here, sources)) {
                kept.SaveableStateProvider("${at.size} $route") {
                    val page: @Composable () -> Unit = {
                        when (route) {
                            null -> when (tab) { Tab.Home -> Home(); Tab.Servers -> Servers(); Tab.Friends -> Friends(); Tab.You -> You() }
                            else -> Screen(route)
                        }
                    }
                    if (route != null && !calm && (route in grew || route in sources)) {
                        Box(
                            Modifier.fillMaxSize().sharedBounds(
                                rememberSharedContentState(route), here, fadeIn(tween(140)), fadeOut(tween(200, 60)), { _, _ -> tween(400, easing = Settle) },
                                SharedTransitionScope.ResizeMode.scaleToBounds(ContentScale.FillWidth, Alignment.TopCenter), clipInOverlayDuringTransition = OverlayClip(RoundedCornerShape(10.dp)),
                            ),
                        ) { page() }
                    } else page()
                }
            }
        }
    }
}

/** What's pressed grows into the page it opens, and the page goes back into it. */
@OptIn(ExperimentalSharedTransitionApi::class)
@Composable
fun Modifier.opens(route: Route, round: Boolean = false): Modifier {
    val growing = LocalGrowing.current ?: return this
    DisposableEffect(route) {
        growing.sources += route
        onDispose { growing.sources -= route }
    }
    return with(growing.shared) {
        this@opens.sharedBounds(
            rememberSharedContentState(route), growing.seen, fadeIn(tween(160, 120)), fadeOut(tween(120)), { _, _ -> tween(400, easing = Settle) },
            SharedTransitionScope.ResizeMode.scaleToBounds(ContentScale.FillWidth, Alignment.TopCenter), clipInOverlayDuringTransition = OverlayClip(RoundedCornerShape(if (round) 24.dp else 6.dp)),
        )
    }
}

@Composable
private fun Screen(route: Route) = when (route) {
    is Route.Server -> ServerPage(route.id)
    is Route.Players -> Players(route.id)
    is Route.Role -> RolePage(route.id, route.role)
    is Route.Mods -> Mods(route.id)
    is Route.AddMods -> AddMods(route.id)
    is Route.World -> World(route.id)
    is Route.Look -> ServerLook(route.id)
    is Route.WaysIn -> Connections(route.id)
    is Route.Settings -> ServerSettings(route.id)
    is Route.AllSettings -> AllSettings(route.id)
    is Route.Console -> Console(route.id)
    is Route.Spectate -> Spectate(route.id)
    is Route.NewServer -> NewServer(route.computer)
    is Route.Moderate -> Moderate(route.computer, route.server)
    is Route.Chat -> Chat(route.conversation)
    is Route.Friend -> FriendPage(route.code)
    Route.App -> AppSettings()
    is Route.Legal -> LegalPage(route.id)
}

/** Pulled down, a lantern comes along on its cord, and lights while everything is looked at again. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Pull(refresh: suspend () -> Unit, content: @Composable BoxScope.() -> Unit) {
    var busy by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val state = rememberPullToRefreshState()
    PullToRefreshBox(busy, { busy = true; scope.launch { Feel.play(Cue.On); refresh(); delay(500); busy = false } }, Modifier.fillMaxSize(), state, indicator = {
        Lantern(busy || state.distanceFraction >= 1f, 30.dp, Modifier.align(Alignment.TopCenter).statusBarsPadding().graphicsLayer {
            translationY = minOf(1.3f, state.distanceFraction) * 58.dp.toPx() - 60.dp.toPx()
            alpha = minOf(1f, state.distanceFraction * 2)
        })
    }, content = content)
}

/** What just happened, on a wooden sign that comes up behind the dock. Flick it down to put it away. */
@Composable
fun Notice(modifier: Modifier, onlyBad: Boolean = false) {
    val now = Wisp.toast?.takeIf { it.bad || !onlyBad }
    var kept by remember { mutableStateOf(now) }
    if (now != null) kept = now
    var pull by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(now) {
        pull = 0f
        if (now == null) return@LaunchedEffect
        delay(if (now.bad) 6000 else 2800)
        if (Wisp.toast === now) Wisp.toast = null
    }
    AnimatedVisibility(now != null, modifier, slideInVertically(bouncy(420f, 0.72f)) { it } + fadeIn(tween(120)), slideOutVertically(tween(200)) { it } + fadeOut(tween(160))) {
        val toast = kept ?: return@AnimatedVisibility
        Row(
            Modifier.padding(horizontal = 22.dp).widthIn(max = 460.dp).offset { IntOffset(0, maxOf(0f, pull).roundToInt()) }
                .pointerInput(toast) { detectVerticalDragGestures(onDragEnd = { if (pull > 14.dp.toPx()) Wisp.toast = null else pull = 0f }, onDragCancel = { pull = 0f }) { _, by -> pull += by } }
                .clickable(null, null) { Wisp.toast = null; toast.open?.let { Wisp.open(it) } }
                .semantics { liveRegion = LiveRegionMode.Polite }.wood().padding(horizontal = 20.dp, vertical = 13.dp),
            Arrangement.spacedBy(11.dp), Alignment.CenterVertically,
        ) {
            Lantern(!toast.bad, 15.dp)
            Text(toast.text, style = fig(15, Semi, if (toast.bad) Ink.emberSoft else Ink.cream), maxLines = if (toast.bad) 6 else 2)
        }
    }
}
