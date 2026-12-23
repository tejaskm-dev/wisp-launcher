package app.wisp.phone

import android.Manifest
import android.annotation.SuppressLint
import android.app.ActivityManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.provider.Settings
import android.system.Os
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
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
import androidx.compose.ui.unit.dp
import androidx.core.content.edit
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import java.io.File
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Servers on this phone itself. The engine runs them and answers for them like one more computer,
 * called `phone`; what's here is Android's side: staying on while one runs, saying so in a
 * notification, and what only a phone has to be asked for.
 */
@SuppressLint("StaticFieldLeak")
object Here {
    const val ID = "phone"

    /** What's on this phone can run Java, and there's room in its memory for a server. */
    var can = false
        private set

    /** There's no computer, and the player went on without one. */
    var alone by mutableStateOf(false)
        private set
    var playit by mutableStateOf(JSON.Null)
        private set

    private lateinit var context: Context
    private val kept by lazy { context.getSharedPreferences("here", Context.MODE_PRIVATE) }
    private var ending: Job? = null
    private var returning = false

    private val servers get() = Wisp.servers[ID].orEmpty()

    /** The server that's on, or on its way. */
    val awake get() = servers.firstOrNull { Doing(it).awake }

    /** Before the engine starts: where Java is, for the programs it starts. What the engine is told. */
    fun place(app: Context): JSON? {
        context = app
        alone = kept.getBoolean("alone", false)
        val starter = File(app.applicationInfo.nativeLibraryDir, "libwispjava.so")
        val memory = ActivityManager.MemoryInfo().also { app.getSystemService(ActivityManager::class.java).getMemoryInfo(it) }.totalMem
        can = starter.canExecute() && Build.SUPPORTED_ABIS.firstOrNull() == "arm64-v8a" && memory > 2_800_000_000
        if (!can) return null
        val host = File(app.filesDir, "host")
        Os.setenv("JAVA_HOME", "$host/java/home", true)
        Os.setenv("LD_LIBRARY_PATH", "$host/java/libs", true)
        Os.setenv("TMPDIR", "$host/tmp", true)
        return json("starter" to starter.path)
    }

    fun goAlone() {
        alone = true
        kept.edit { putBoolean("alone", true) }
    }

    /** The one that ran when Android ended Wisp. */
    val interrupted get() = kept.getString("on", null)

    /** Keeps Wisp on for as long as a server here is. */
    fun follow() {
        val server = awake
        val on = server?.get("id")?.text
        // A restart is off for a moment: Android wouldn't let the service start again from there.
        if (on == null) {
            if (returning) return
            if (Keeper.running && ending == null) ending = Wisp.scope.launch {
                delay(12_000)
                ending = null
                if (awake == null) {
                    kept.edit { remove("on") }
                    context.stopService(Intent(context, Keeper::class.java))
                }
            }
            if (Keeper.running) Keeper.show(context)
            return
        }
        ending?.cancel()
        ending = null
        if (kept.getString("on", null) != on) kept.edit { putString("on", on) }
        if (Keeper.running) Keeper.show(context)
        else runCatching { context.startForegroundService(Intent(context, Keeper::class.java)) }
    }

    /** Starts the server that was on when Android ended Wisp. */
    suspend fun again(id: String): Boolean {
        returning = true
        // The one from before may still be saving.
        delay(4_000)
        Wisp.quiet { Wisp.take(Engine.call("computers")) }
        // What was last written down says it's on.
        Wisp.quiet { Wisp.readNow(ID) }
        val started = awake != null || Wisp.act(ServerID(ID, id), "start_hosted_server")
        returning = false
        follow()
        return started
    }

    fun stop() {
        val id = awake?.get("id")?.text ?: return
        Wisp.scope.launch { Wisp.act(ServerID(ID, id), "stop_hosted_server") }
    }

    // MARK: What a phone has to be asked for

    fun mayNotify() = Build.VERSION.SDK_INT < 33 || context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

    fun staysOn() = context.getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(context.packageName)

    @SuppressLint("BatteryLife")
    fun askToStayOn() {
        val ask = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:${context.packageName}"))
        val list = Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)
        if (runCatching { context.startActivity(ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }.isFailure) runCatching { context.startActivity(list.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
    }

    suspend fun readPlayit() { playit = Wisp.quiet { Wisp.ask(ID, "get_playit") } ?: playit }

    /** Opens playit's page to say yes to this phone. Wisp hears it by itself. */
    suspend fun linkPlayit() = Wisp.attempt {
        val page = Wisp.ask(ID, "link_playit").text
        if (!visitOutside(page)) throw Said("This phone has no browser to open playit.gg in.")
        readPlayit()
    }
}

/** Stays on while a server runs here, with a notification to see it by and to stop it. */
class Keeper : Service() {
    private var awake: PowerManager.WakeLock? = null
    private var wifi: WifiManager.WifiLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, id: Int): Int {
        running = true
        val note = note(this)
        if (Build.VERSION.SDK_INT >= 34) startForeground(NOTE, note, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE) else startForeground(NOTE, note)
        if (awake == null) {
            // The screen may go dark and the server keeps its pace, and its place on the Wi-Fi.
            awake = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "wisp:server").apply { setReferenceCounted(false); @SuppressLint("WakelockTimeout") acquire() }
            @Suppress("DEPRECATION")
            wifi = applicationContext.getSystemService(WifiManager::class.java)?.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "wisp:server")?.apply { setReferenceCounted(false); runCatching { acquire() } }
        }
        when {
            intent?.action == STOP -> Here.stop()
            // Android ended Wisp while a server ran, and has brought it back: the server comes back too.
            intent == null -> {
                val was = Here.interrupted
                if (was == null) stopSelf() else Wisp.scope.launch { if (!Here.again(was)) stopSelf() }
            }
        }
        return START_STICKY
    }

    override fun onDestroy() {
        running = false
        runCatching { awake?.release() }
        runCatching { wifi?.release() }
        super.onDestroy()
    }

    companion object {
        private const val NOTE = 7
        private const val STOP = "stop"
        var running = false
            private set
        private var said = ""

        fun show(context: Context, again: Boolean = false) {
            if (!running) return
            val server = Here.awake
            val now = server?.let { words(it) } ?: "off"
            if (now == said && !again) return
            said = now
            context.getSystemService(NotificationManager::class.java).notify(NOTE, note(context))
        }

        private fun words(server: JSON) = "${server["name"].text}\n${Doing(server).words(Wisp.progress[server["id"].text])}\n${server["address"].some ?: server["lanAddress"].text}"

        private fun note(context: Context): Notification {
            val server = Here.awake
            context.getSystemService(NotificationManager::class.java).createNotificationChannel(
                NotificationChannel("server", "Your server on this phone", NotificationManager.IMPORTANCE_LOW).apply { description = "Shows while a server runs on this phone."; setShowBadge(false) },
            )
            val open = Intent(context, MainActivity::class.java).apply { if (server != null) setAction(Intent.ACTION_VIEW).setData(Uri.parse("wisp://server/${Here.ID}/${server["id"].text}")) }
            val note = Notification.Builder(context, "server").setSmallIcon(R.drawable.ic_small).setColor(0xFFE2553B.toInt()).setOngoing(true).setOnlyAlertOnce(true).setShowWhen(false)
                .setCategory(Notification.CATEGORY_SERVICE)
                .setContentIntent(PendingIntent.getActivity(context, 7, open, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
            if (server == null) return note.setContentTitle("Your server is off").build()
            val doing = Doing(server)
            note.setContentTitle(server["name"].text).setContentText(doing.words(Wisp.progress[server["id"].text]))
            if (doing.on) note.setSubText(server["address"].some ?: server["lanAddress"].some)
            if (doing.state != "stopping") note.addAction(Notification.Action.Builder(null, "Stop", PendingIntent.getService(context, 8, Intent(context, Keeper::class.java).setAction(STOP), PendingIntent.FLAG_IMMUTABLE)).build())
            return note.build()
        }
    }
}

/** What's left to do for a server on this phone, one card at a time, gone once it's done. */
@Composable
fun ToDoHere(server: JSON) {
    var staysOn by remember { mutableStateOf(Here.staysOn()) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { staysOn = Here.staysOn() }
    LaunchedEffect(Wisp.connections) { Here.readPlayit() }
    if (!staysOn) Card("g-tea", "Keep it on with the screen off", "Android puts apps to sleep to save battery. Let Wisp stay on, or friends drop out when your screen goes dark.", "Let it stay on") { Here.askToStayOn() }
    else if (Here.playit["builtIn"].on && (!Here.playit["linked"].on || Here.playit["problem"].some != null) && !server["playitOff"].on && server["address"].some == null) LinkPlayit()
}

/** The one thing that needs its owner: saying yes to this phone on playit.gg. */
@Composable
fun LinkPlayit() {
    val playit = Here.playit
    var busy by remember { mutableStateOf(false) }
    val waiting = playit["linking"].some
    Card(
        "g-lantern", if (waiting == null) "Let friends in from anywhere" else "Waiting for your yes on playit.gg",
        playit["problem"].some ?: playit["linkFailed"].some
            ?: if (waiting == null) "playit.gg gives your server a free address. Sign in there once and approve this phone: Wisp does the rest, every time." else "Sign in on the page that opened and approve it. This goes away by itself when it's done.",
        if (busy) "One moment" else if (waiting == null) "Link playit.gg" else "Open the page again",
    ) { if (!busy) { busy = true; go { Here.linkPlayit(); busy = false } } }
}

@Composable
private fun Card(ghost: String, title: String, words: String, button: String, press: () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(top = 16.dp).cloth().padding(18.dp, 17.dp, 18.dp, 16.dp), Arrangement.spacedBy(12.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(13.dp), verticalAlignment = Alignment.CenterVertically) {
            Pic(ghost, Modifier.height(58.dp))
            Column(Modifier.weight(1f)) {
                Text(title, style = fig(16.5, Semi))
                Text(words, style = fig(14.5, color = Ink.soft))
            }
        }
        Press(button, modifier = Modifier.fillMaxWidth(), press = press)
    }
}

/** Asks for the notification a running server shows, when one is made or started here. */
@Composable
fun rememberNotifyAsk(): () -> Unit {
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { yes -> if (yes) Keeper.show(Wisp.context, again = true) }
    return { if (Build.VERSION.SDK_INT >= 33 && !Here.mayNotify()) runCatching { ask.launch(Manifest.permission.POST_NOTIFICATIONS) } }
}
