package app.wisp.phone

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.content.res.AssetManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.RadialGradient
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.IBinder
import android.text.TextPaint
import android.text.TextUtils
import android.util.SizeF
import android.view.View
import android.widget.RemoteViews
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import java.io.File
import java.util.Date
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** What the widgets know: written whenever the app learns something, read when a widget draws. */
class Glance(val servers: List<Server>, val main: String?, val friends: List<Friend>, val friendsOn: Boolean, val waiting: Int, val at: Long = System.currentTimeMillis()) {
    /** `here` says its computer could be reached, `agreed` that Minecraft's rules were agreed to, so it can be started. */
    class Server(val key: String, val computer: String, val name: String, val state: String, val players: List<String>, val here: Boolean, val agreed: Boolean) {
        val on get() = here && state == "running"
        val busy get() = here && (state == "preparing" || state == "starting" || state == "stopping")
    }

    class Friend(val name: String, val face: String?, val on: Boolean, val doing: String)

    fun server(key: String?) = servers.firstOrNull { it.key == key } ?: servers.firstOrNull { it.key == main } ?: servers.firstOrNull()

    private val said get() = json(
        "servers" to servers.map { json("key" to it.key, "computer" to it.computer, "name" to it.name, "state" to it.state, "players" to it.players, "here" to it.here, "agreed" to it.agreed) }, "main" to main,
        "friends" to friends.map { json("name" to it.name, "face" to it.face, "on" to it.on, "doing" to it.doing) }, "friendsOn" to friendsOn, "waiting" to waiting,
    )

    companion object {
        private var last = JSON.Null
        private var lastAt = 0L
        private fun file(context: Context) = File(context.filesDir, "glance.json")

        fun read(context: Context): Glance? {
            val known = runCatching { JSON.parse(file(context).readText()) }.getOrNull()?.takeIf { it.exists } ?: return null
            return Glance(
                known["servers"].all.map { Server(it["key"].text, it["computer"].text, it["name"].text, it["state"].text, it["players"].texts, it["here"].on, it["agreed"].on) }, known["main"].some,
                known["friends"].all.map { Friend(it["name"].text, it["face"].some, it["on"].on, it["doing"].text) }, known["friendsOn"].on, known["waiting"].int, known["at"].long,
            )
        }

        fun write(context: Context, now: Glance) {
            val said = now.said
            // The same news is worth writing down again only to say it's still so.
            if (said == last && now.at - lastAt < 5 * 60_000) return
            last = said
            lastAt = now.at
            Faces.work.execute {
                runCatching { file(context).writeText(said.with("at" to now.at).sent) }
                Faces.drawAll(context)
            }
        }
    }
}

class ServerWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, widgets: AppWidgetManager, ids: IntArray) {
        Looker.later(context)
        draw(context, ids)
    }
    override fun onAppWidgetOptionsChanged(context: Context, widgets: AppWidgetManager, id: Int, options: Bundle) = draw(context, intArrayOf(id))
    override fun onDeleted(context: Context, ids: IntArray) = Faces.picks(context).edit { ids.forEach { remove("$it") } }
    private fun draw(context: Context, ids: IntArray) = goAsync().let { waits -> Faces.work.execute { runCatching { ids.forEach { Faces.server(context, it) } }; waits.finish() } }
}

class FriendsWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, widgets: AppWidgetManager, ids: IntArray) {
        Looker.later(context)
        draw(context, ids)
    }
    override fun onAppWidgetOptionsChanged(context: Context, widgets: AppWidgetManager, id: Int, options: Bundle) = draw(context, intArrayOf(id))
    private fun draw(context: Context, ids: IntArray) = goAsync().let { waits -> Faces.work.execute { runCatching { ids.forEach { Faces.friends(context, it) } }; waits.finish() } }
}

/** Draws the widgets. Home screens can't use our letters or painted edges, so each is one picture, with a place to press on it. */
object Faces {
    val work = Executors.newSingleThreadExecutor()!!
    private val pictures = ConcurrentHashMap<String, Bitmap>()
    private var letters: Triple<Typeface, Typeface, Typeface>? = null

    fun picks(context: Context) = context.getSharedPreferences("widgets", Context.MODE_PRIVATE)!!
    private fun ids(context: Context, kind: Class<*>) = AppWidgetManager.getInstance(context).getAppWidgetIds(ComponentName(context, kind))
    fun any(context: Context) = ids(context, ServerWidget::class.java).isNotEmpty() || ids(context, FriendsWidget::class.java).isNotEmpty()

    fun drawAll(context: Context) = runCatching {
        ids(context, ServerWidget::class.java).forEach { server(context, it) }
        ids(context, FriendsWidget::class.java).forEach { friends(context, it) }
    }

    private fun show(context: Context, id: Int, face: (Float, Float) -> RemoteViews) {
        val widgets = AppWidgetManager.getInstance(context)
        val options = widgets.getAppWidgetOptions(id)
        @Suppress("DEPRECATION") val sizes = if (Build.VERSION.SDK_INT >= 31) options.getParcelableArrayList<SizeF>(AppWidgetManager.OPTION_APPWIDGET_SIZES).orEmpty() else emptyList()
        val views = if (Build.VERSION.SDK_INT >= 31 && sizes.isNotEmpty()) RemoteViews(sizes.take(4).associateWith { face(it.width, it.height) }) else {
            // Upright, a widget is as narrow and as tall as it gets.
            face(options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 160).toFloat().coerceAtLeast(110f), options.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, 160).toFloat().coerceAtLeast(100f))
        }
        widgets.updateAppWidget(id, views)
    }

    private fun open(context: Context, link: String?) = PendingIntent.getActivity(context, 0, Intent(Intent.ACTION_VIEW, link?.let(Uri::parse), context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

    // MARK: A server

    fun server(context: Context, id: Int) {
        val glance = Glance.read(context)
        val server = glance?.server(picks(context).getString("$id", null))
        show(context, id) { width, height -> serverFace(context, glance, server, width, height) }
    }

    private fun serverFace(context: Context, glance: Glance?, server: Glance.Server?, width: Float, height: Float): RemoteViews {
        val age = System.currentTimeMillis() - (glance?.at ?: 0)
        val old = age > 32 * 60_000
        // Starting takes a minute or two. Longer than that, nobody has looked since.
        val lost = server?.busy == true && age > 4 * 60_000
        val then = glance?.let { " at ${android.text.format.DateFormat.getTimeFormat(context).format(Date(it.at))}" }.orEmpty()
        val words = when {
            server == null -> "Make one in Wisp"
            !server.here -> "${server.computer} is off"
            server.state == "running" -> if (old) "Was on$then" else if (server.players.isEmpty()) "On, nobody playing" else "On, ${server.players.size} playing"
            server.state == "preparing" || server.state == "starting" -> "Waking up" + if (lost) then else ""
            server.state == "stopping" -> if (lost) "Stopping$then" else "Saving the world"
            server.state == "crashed" -> "Stopped by itself"
            else -> "Asleep" + if (old) then else ""
        }
        val lit = server?.on == true
        val large = height >= 230 && width >= 230
        val medium = !large && width >= 250
        val canvas = Easel(context, width, height)
        val scene = (if (large) "large" else if (medium) "medium" else "small") + if (lit) "-lit" else "-night"
        canvas.cover(picture(context, scene))
        if (medium) canvas.shade(false, 0.38f to 0f, 0.6f to 0.5f, 1f to 0.5f) else canvas.shade(true, 0.3f to 0f, 0.68f to 0.74f, 1f to 0.94f)
        val ghost = picture(context, if (lit) "g-lantern" else if (server?.busy == true) "g-tea" else "g-sleep")
        val name = server?.name ?: "No servers yet"

        // The one thing to do with it now.
        val check = server != null && (old || lost || !server.here)
        val doing = when { server == null -> null; check -> "Check"; server.on -> "Join"; !server.busy && server.agreed -> "Start"; else -> null }
        val views = RemoteViews(context.packageName, R.layout.widget)
        views.setOnClickPendingIntent(android.R.id.background, open(context, server?.let { "wisp://server/${it.key}" }))
        // Small ones open as a whole, so there's no Join on them.
        val shown = if (doing == "Join" && !large && !medium) null else doing
        val area = if (large) R.id.press_large else if (medium) R.id.press_medium else R.id.press_small
        listOf(R.id.press_large, R.id.press_medium, R.id.press_small).forEach { views.setViewVisibility(it, if (it == area && shown != null) View.VISIBLE else View.GONE) }
        if (shown != null) {
            views.setOnClickPendingIntent(area, if (shown == "Join") open(context, "wisp://join/${server!!.key}") else Looker.press(context, if (shown == "Start") server!!.key else null))
            views.setContentDescription(area, if (shown == "Start") "Start $name" else if (shown == "Check") "Check again" else "Join $name")
        }
        val heads = if (lit && !old) server!!.players else emptyList()

        if (large) {
            var y = height - 18
            if (shown != null) { canvas.plate(shown, RectF(18f, y - 44, width - 18, y), check); y -= 57 }
            canvas.lantern(18f, y - 23, 16f, lit)
            canvas.text(words, 40f, y - 5, width - 60 - heads.size.coerceAtMost(5) * 21, 16f, bold = false)
            canvas.heads(heads, width - 18, y - 24)
            canvas.text(name, 18f, y - 34, width - 36, 30f, title = true)
            canvas.fit(ghost, RectF(18f, y - 152, 130f, y - 62))
        } else if (medium) {
            val room = minOf(186f, width * 0.53f)
            val x = width - 15 - room
            var y = height - 15
            if (shown != null) { canvas.plate(shown, RectF(x, y - 36, x + 98, y), check); y -= 46 }
            if (heads.isNotEmpty() && height > 130) { canvas.heads(heads, x + 19f * heads.size.coerceAtMost(5) + 5, y - 24); y -= 30 }
            canvas.lantern(x, y - 18, 12.5f, lit)
            canvas.text(words, x + 18, y - 3, room - 18, 14f)
            canvas.text(name, x, y - 27, room, 23f, title = true)
            canvas.fit(ghost, RectF(14f, height - 15 - 72, 104f, height - 13))
        } else {
            canvas.lantern(14f, height - 31, 11.5f, lit)
            canvas.text(words, 30f, height - 17, width - 42, 13f)
            canvas.text(name, 14f, height - 39, width - 28, 20f, title = true)
            canvas.fit(ghost, RectF(14f, height - 122, 84f, height - 62))
            if (shown != null) canvas.plate(null, RectF(width - 58, height - 104, width - 14, height - 66), check)
        }
        views.setImageViewBitmap(R.id.picture, canvas.done())
        views.setContentDescription(R.id.picture, "$name, $words")
        return views
    }

    // MARK: Friends

    fun friends(context: Context, id: Int) {
        val glance = Glance.read(context)
        show(context, id) { width, height -> friendsFace(context, glance, width, height) }
    }

    private fun friendsFace(context: Context, glance: Glance?, width: Float, height: Float): RemoteViews {
        val small = width < 250
        val old = System.currentTimeMillis() - (glance?.at ?: 0) > 32 * 60_000
        val friends = glance?.friends.orEmpty()
        val on = friends.count { it.on }
        val title = if (glance?.friendsOn != true || friends.isEmpty()) "Add a friend" else if (old) "Open to look" else if (on == 0) "Nobody's here" else if (on == 1) "1 friend here" else "$on friends here"
        val line = when {
            glance == null || friends.isEmpty() -> "They show up here"
            glance.waiting > 0 -> if (glance.waiting == 1) "1 thing waiting for you" else "${glance.waiting} things waiting for you"
            on > 0 && !old -> friends.first { it.on }.let { "${it.name}: ${it.doing}" }
            else -> "Last looked at ${android.text.format.DateFormat.getTimeFormat(context).format(Date(glance.at))}"
        }
        val canvas = Easel(context, width, height)
        canvas.slice(picture(context, "cloth"), 22, 22, 14f, RectF(-12f, -12f, width + 12, height + 12), tiled = true)
        canvas.shade(true, 0f to 0f, 1f to 0.55f)
        canvas.rope(picture(context, "rope"), 16f)
        val hung = friends.take(if (small) 3 else 5)
        val step = (width - 16) / maxOf(1, hung.size)
        // The lanterns and ghosts grow with the room there is.
        val more = ((height - 150) / 100).coerceIn(0f, 1f)
        val lamp = minOf(28 + 26 * more, step * 0.62f)
        hung.forEachIndexed { n, friend ->
            val x = 8 + step * (n + 0.5f)
            val lit = friend.on && !old
            if (lit) canvas.glow(x, 18 + lamp * 0.72f, lamp * 1.45f)
            canvas.lantern(x - lamp / 2, 18f, lamp, lit)
            canvas.text(friend.name, x, 31 + lamp * 1.44f, step - 4, (if (small) 11f else 12f) + 2 * more, bold = true, color = if (lit) 0xFFF6E7CC else 0xFFC4AB8C, middle = true)
        }
        val wide = if (small) 58f else 84 + 22 * more
        canvas.fit(picture(context, "g-pair"), RectF(14f, height - 13 - wide * 0.8f, 14 + wide, height - 12))
        val x = 14 + wide + 11
        if (small) {
            val words = title.split(" ").let { if (it.size > 1) listOf(it.dropLast(1).joinToString(" "), it.last()) else it }
            words.forEachIndexed { n, one -> canvas.text(one, x, height - 17 - (words.size - 1 - n) * 18f, width - x - 10, 17f, title = true) }
        } else {
            canvas.text(title, x, height - 37, width - x - 14, 21f, title = true)
            canvas.text(line, x, height - 17, width - x - 14, 14f, color = 0xFFC4AB8C, bold = false)
        }
        return RemoteViews(context.packageName, R.layout.widget).apply {
            setImageViewBitmap(R.id.picture, canvas.done())
            setContentDescription(R.id.picture, "$title. $line")
            setOnClickPendingIntent(android.R.id.background, open(context, "wisp://friends"))
        }
    }

    // MARK: Painting

    private fun picture(context: Context, name: String) = pictures.getOrPut(name) { Art.plain(name, context.assets) }

    private class Easel(private val context: Context, val width: Float, val height: Float) {
        private val dense = minOf(context.resources.displayMetrics.density, 2.75f)
        private val bitmap = Bitmap.createBitmap((width * dense).toInt().coerceAtLeast(1), (height * dense).toInt().coerceAtLeast(1), Bitmap.Config.ARGB_8888)
        private val canvas = Canvas(bitmap).apply { scale(dense, dense) }
        private val brush = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)

        fun done() = bitmap

        fun cover(image: Bitmap) {
            val scale = maxOf(width / image.width, height / image.height)
            val w = image.width * scale
            val h = image.height * scale
            canvas.drawBitmap(image, null, RectF((width - w) / 2, (height - h) / 2, (width + w) / 2, (height + h) / 2), brush)
        }

        /** In the box, standing on its floor. */
        fun fit(image: Bitmap, box: RectF) {
            val scale = minOf(box.width() / image.width, box.height() / image.height)
            canvas.drawBitmap(image, null, RectF(box.left, box.bottom - image.height * scale, box.left + image.width * scale, box.bottom), brush)
        }

        fun shade(down: Boolean, vararg stops: Pair<Float, Float>) {
            val colours = IntArray(stops.size) { ((stops[it].second * 255).toInt() shl 24) or 0x120E0C }
            canvas.drawRect(0f, 0f, width, height, Paint().apply { shader = LinearGradient(0f, 0f, if (down) 0f else width, if (down) height else 0f, colours, FloatArray(stops.size) { stops[it].first }, Shader.TileMode.CLAMP) })
        }

        fun glow(x: Float, y: Float, reach: Float) = canvas.drawCircle(x, y, reach, Paint().apply { shader = RadialGradient(x, y, reach, 0x66F4B04E, 0x00F4B04E, Shader.TileMode.CLAMP) })
        fun lantern(x: Float, y: Float, wide: Float, lit: Boolean) = canvas.drawBitmap(picture(context, if (lit) "lantern-on" else "lantern-off"), null, RectF(x, y, x + wide, y + wide * 1.44f), brush)

        fun heads(names: List<String>, right: Float, y: Float) {
            val shown = names.take(5)
            shown.forEachIndexed { n, name -> fit(picture(context, ghost(name)), RectF(right - 24 - (shown.size - 1 - n) * 19f, y, right - (shown.size - 1 - n) * 19f, y + 24)) }
        }

        fun rope(image: Bitmap, y: Float) {
            var x = 0f
            while (x < width) {
                canvas.drawBitmap(image, null, RectF(x, y, x + image.width / 1.5f, y + image.height / 1.5f), brush)
                x += image.width / 1.5f
            }
        }

        fun slice(image: Bitmap, cutX: Int, cutY: Int, edge: Float, to: RectF, tiled: Boolean = false) {
            val scale = edge / cutY
            val fromX = intArrayOf(0, cutX, image.width - cutX, image.width)
            val fromY = intArrayOf(0, cutY, image.height - cutY, image.height)
            val toX = floatArrayOf(to.left, to.left + cutX * scale, to.right - cutX * scale, to.right)
            val toY = floatArrayOf(to.top, to.top + edge, to.bottom - edge, to.bottom)
            for (row in 0..2) for (column in 0..2) {
                val from = Rect(fromX[column], fromY[row], fromX[column + 1], fromY[row + 1])
                val stepX = if (tiled && column == 1) from.width() * scale else toX[column + 1] - toX[column]
                val stepY = if (tiled && row == 1) from.height() * scale else toY[row + 1] - toY[row]
                canvas.save()
                canvas.clipRect(toX[column], toY[row], toX[column + 1], toY[row + 1])
                var y = toY[row]
                while (y < toY[row + 1] - 0.1f) {
                    var x = toX[column]
                    while (x < toX[column + 1] - 0.1f) { canvas.drawBitmap(image, from, RectF(x, y, x + stepX + 0.3f, y + stepY + 0.3f), brush); x += stepX }
                    y += stepY
                }
                canvas.restore()
            }
        }

        fun plate(text: String?, at: RectF, wood: Boolean) {
            slice(picture(context, if (wood) "wood" else "paper"), 18, 17, 9f, at)
            val icon = picture(context, if (wood) "i-compass" else "i-play")
            if (text == null) return fit(icon, RectF(at.centerX() - 9, at.centerY() - 9, at.centerX() + 9, at.centerY() + 9))
            val paint = paint(15f, bold = true, title = false, if (wood) 0xFFF6E7CC else 0xFF2A1811)
            val wide = paint.measureText(text) + 21
            fit(icon, RectF(at.centerX() - wide / 2, at.centerY() - 7, at.centerX() - wide / 2 + 14, at.centerY() + 7))
            canvas.drawText(text, at.centerX() - wide / 2 + 21, at.centerY() + 5.2f, paint)
        }

        private fun paint(size: Float, bold: Boolean, title: Boolean, color: Long) = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
            val (pix, plain, heavy) = letters ?: Triple(face("PixelifySans.ttf", 600), face("Figtree.ttf", 500), face("Figtree.ttf", 700)).also { letters = it }
            typeface = if (title) pix else if (bold) heavy else plain
            textSize = size
            this.color = color.toInt()
        }

        private fun face(file: String, weight: Int) = Typeface.Builder(context.assets, file).setFontVariationSettings("'wght' $weight").build()

        /** On one line: a little smaller when it has to be, and cut off after that. */
        fun text(text: String, x: Float, y: Float, room: Float, size: Float, title: Boolean = false, bold: Boolean = false, color: Long = 0xFFF6E7CC, middle: Boolean = false) {
            val paint = paint(size, bold, title, color)
            val long = paint.measureText(text)
            if (long > room) paint.textSize = size * maxOf(0.68f, room / long)
            val fits = TextUtils.ellipsize(text, paint, room, TextUtils.TruncateAt.END).toString()
            paint.setShadowLayer(3f, 0f, 1f, 0xAA000000.toInt())
            canvas.drawText(fits, if (middle) x - paint.measureText(fits) / 2 else x, y, paint)
        }
    }
}

// MARK: Without the app open

/** Starts a server from a widget, or has a look, while a small notification says so. */
class Looker : Service() {
    private var job: Job? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, id: Int): Int {
        val key = intent?.getStringExtra("start")
        val name = Glance.read(this)?.servers?.firstOrNull { it.key == key }?.name
        getSystemService(NotificationManager::class.java).createNotificationChannel(NotificationChannel("work", "Starting servers", NotificationManager.IMPORTANCE_LOW))
        val note = Notification.Builder(this, "work").setSmallIcon(R.drawable.ic_small).setColor(0xFFE2553B.toInt()).setContentTitle(if (name == null) "Checking on your servers" else "Starting $name")
            .setContentIntent(PendingIntent.getActivity(this, 1, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)).setOngoing(true).build()
        if (Build.VERSION.SDK_INT >= 34) startForeground(1, note, ServiceInfo.FOREGROUND_SERVICE_TYPE_SHORT_SERVICE) else startForeground(1, note)
        val before = job
        job = Wisp.scope.launch {
            before?.join()
            withTimeoutOrNull(150_000) { Wisp.quiet { Wisp.quietly(key) } }
            stopSelf(id)
        }
        return START_NOT_STICKY
    }

    override fun onTimeout(id: Int) = stopSelf()

    companion object {
        fun press(context: Context, key: String?): PendingIntent = PendingIntent.getForegroundService(context, key?.hashCode() ?: 0, Intent(context, Looker::class.java).putExtra("start", key), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

        /** Looks again in half an hour, as long as there's a widget to tell. */
        fun later(context: Context) {
            if (!Faces.any(context)) return
            context.getSystemService(JobScheduler::class.java).schedule(JobInfo.Builder(1, ComponentName(context, LookJob::class.java)).setMinimumLatency(28 * 60_000).setOverrideDeadline(60 * 60_000).setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY).build())
        }
    }
}

@SuppressLint("SpecifyJobSchedulerIdRange")
class LookJob : JobService() {
    private var job: Job? = null

    override fun onStartJob(params: JobParameters): Boolean {
        job = Wisp.scope.launch {
            withTimeoutOrNull(120_000) { Wisp.quiet { Wisp.quietly() } }
            Faces.work.execute { Faces.drawAll(this@LookJob) }
            Looker.later(this@LookJob)
            jobFinished(params, false)
        }
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean {
        job?.cancel()
        return true
    }
}

// MARK: Putting them there

/** In the app's settings: puts a widget on the home screen, where the phone's home screen can. */
@Composable
fun Widgets() {
    val context = androidx.compose.ui.platform.LocalContext.current
    val widgets = AppWidgetManager.getInstance(context)
    if (!widgets.isRequestPinAppWidgetSupported) return Small("Hold an empty spot on your home screen, press Widgets, and look for Wisp.")
    fun put(kind: Class<*>) { widgets.requestPinAppWidget(ComponentName(context, kind), null, null) }
    Frame {
        Offer("Your server", "Lit up when it's on, with a button to wake it.", "Add") { put(ServerWidget::class.java) }
        Offer("Friends", "A lantern for each friend, lit when they're here.", "Add") { put(FriendsWidget::class.java) }
    }
}

/** Which server a widget shows. Opened by holding the widget. */
class WidgetSetup : ComponentActivity() {
    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        enableEdgeToEdge(SystemBarStyle.dark(0), SystemBarStyle.dark(0))
        val id = intent.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID)
        setResult(RESULT_CANCELED, Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id))
        val servers = Glance.read(this)?.servers.orEmpty()
        val pick = { key: String? ->
            Faces.picks(this).edit { putString("$id", key) }
            Faces.work.execute { Faces.drawAll(applicationContext) }
            setResult(RESULT_OK, Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id))
            finish()
        }
        if (servers.size < 2) return pick(null)
        setContent {
            androidx.compose.material3.MaterialTheme(androidx.compose.material3.darkColorScheme()) {
                Column(Modifier.fillMaxSize().inked().statusBarsPadding().padding(18.dp)) {
                    Text("Which server?", Modifier.padding(vertical = 14.dp), style = pix(27))
                    Frame {
                        Line("The one that's on", "Or the last one that was.", Modifier.row { pick(null) }, lead = { Lantern(true) })
                        servers.forEach { one -> Line(one.name, one.computer, Modifier.row { pick(one.key) }, lead = { Lantern(one.on) }) }
                    }
                }
            }
        }
    }
}
