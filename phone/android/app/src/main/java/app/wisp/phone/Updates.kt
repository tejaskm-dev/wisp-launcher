package app.wisp.phone

import android.annotation.SuppressLint
import android.app.PendingIntent
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.ConnectivityManager
import android.os.Build
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.core.content.IntentCompat
import androidx.core.content.edit
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Wisp updating itself. A newer one comes down by itself on Wi-Fi, and goes in a little after you
 * leave the app, so the next time you open it, it's new. Where Android wants to be asked first,
 * Home has a card for it.
 */
@SuppressLint("StaticFieldLeak")
object Updates {
    enum class Stage { None, Found, Getting, Ready, GoingIn }

    var stage by mutableStateOf(Stage.None)
        private set

    /** This build updates itself at all: one made by hand doesn't. */
    var on by mutableStateOf(false)
        private set
    var version by mutableStateOf("")
        private set
    var looking by mutableStateOf(false)
        private set
    var problem by mutableStateOf<String?>(null)
        private set
    var done by mutableLongStateOf(0)
    var size by mutableLongStateOf(0)
        private set

    /** The owner has let Wisp put updates in: Android asks for that once. */
    var allowed by mutableStateOf(false)
        private set

    /** Android won't let it in without a tap: always before Android 12, and until it's allowed. */
    var needsTap by mutableStateOf(true)
        private set

    private lateinit var context: Context
    private val kept by lazy { context.getSharedPreferences("updates", Context.MODE_PRIVATE) }
    private var number = 0L
    private var file: File? = null
    private var looked = 0L
    private var asked = false

    /** Android's own number for the attempt that counts. */
    private var session = 0

    /** It was asked for, and Android sent its owner to the settings to allow it first. */
    private var waits = false
    private var isNew = false

    /** 0.3.4+43 is build 43 of 0.3.4. */
    fun named(version: String) = version.split("+").let { if (it.size == 2) "${it[0]}, build ${it[1]}" else version }

    fun start(app: Context) {
        context = app
        number = app.packageManager.getPackageInfo(app.packageName, 0).let { if (Build.VERSION.SDK_INT >= 28) it.longVersionCode else @Suppress("DEPRECATION") it.versionCode.toLong() }
        isNew = kept.getLong("number", number) < number
        // What Android asked for last time was about the build before this one.
        if (isNew || !kept.contains("number")) kept.edit { putLong("number", number); remove("tap") }
        ask()
        val jobs = app.getSystemService(JobScheduler::class.java)
        if (jobs.getPendingJob(UpdateJob.DAILY) == null) jobs.schedule(JobInfo.Builder(UpdateJob.DAILY, ComponentName(app, UpdateJob::class.java)).setPeriodic(12 * 60 * 60_000L).setRequiredNetworkType(JobInfo.NETWORK_TYPE_UNMETERED).build())
    }

    /** Where Android stands on it now. */
    private fun ask() {
        allowed = context.packageManager.canRequestPackageInstalls()
        needsTap = Build.VERSION.SDK_INT < 31 || !allowed || kept.getBoolean("tap", false)
    }

    fun appeared() {
        ask()
        // Back from Android's settings, where it was just allowed: the update that asked goes in.
        if (waits && allowed && stage == Stage.Ready) Wisp.scope.launch { goIn(true) }
        if (isNew) {
            isNew = false
            Wisp.say("Wisp is new: ${named(context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty())}")
        }
        Wisp.scope.launch { look() }
    }

    fun left() {
        // Not under a server that's running here: it goes in once that's off.
        if (stage == Stage.Ready && !needsTap && Here.awake == null) context.getSystemService(JobScheduler::class.java).schedule(JobInfo.Builder(UpdateJob.SOON, ComponentName(context, UpdateJob::class.java)).setMinimumLatency(45_000).setOverrideDeadline(5 * 60_000).build())
    }

    /** Looks for a newer Wisp, and brings it down unless that would cost mobile data. */
    suspend fun look(asked: Boolean = false) {
        val now = System.currentTimeMillis()
        if (looking || stage == Stage.Getting || stage == Stage.GoingIn || (!asked && now - looked < 30 * 60_000)) return
        looking = true
        problem = null
        val here = try {
            val answer = Engine.call("update", json("have" to number))
            looked = now
            on = answer["on"].on
            val newer = answer["newer"]
            version = newer["version"].text
            size = newer["size"].long
            stage = if (newer.exists) Stage.Found else Stage.None
            answer["here"].on
        } catch (said: Said) {
            problem = said.message
            false
        } finally {
            looking = false
        }
        if (stage == Stage.Found && (here || !context.getSystemService(ConnectivityManager::class.java).isActiveNetworkMetered)) get()
    }

    suspend fun get() {
        if (stage != Stage.Found) return
        stage = Stage.Getting
        done = 0
        problem = null
        stage = try {
            file = File(Engine.call("update_fetch")["file"].text)
            Stage.Ready
        } catch (said: Said) {
            problem = said.message
            Stage.Found
        }
    }

    /** Hands it to Android. Wisp closes when it goes in. */
    suspend fun goIn(asked: Boolean) {
        val app = file?.takeIf { stage == Stage.Ready && it.exists() } ?: return
        stage = Stage.GoingIn
        this.asked = asked
        waits = false
        problem = null
        try {
            // Wisp closes for this, so a server on this phone saves its world first.
            if (Here.awake != null) Engine.call("stop_hosting")
            withContext(Dispatchers.IO) {
                val installer = context.packageManager.packageInstaller
                installer.mySessions.forEach { runCatching { installer.abandonSession(it.sessionId) } }
                val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
                    setAppPackageName(context.packageName)
                    setSize(app.length())
                    if (Build.VERSION.SDK_INT >= 31) setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
                }
                val id = installer.createSession(params)
                session = id
                installer.openSession(id).use { session ->
                    session.openWrite("wisp", 0, app.length()).use { out ->
                        app.inputStream().use { it.copyTo(out) }
                        session.fsync(out)
                    }
                    val answer = Intent(context, Updated::class.java).setAction("app.wisp.phone.UPDATE")
                    session.commit(PendingIntent.getBroadcast(context, id, answer, PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0).intentSender)
                }
            }
        } catch (failed: Exception) {
            stage = Stage.Ready
            problem = "Android couldn't take the newest Wisp. ${failed.message.orEmpty()}".trim()
        }
    }

    /** What Android made of it. When it went in, this Wisp is gone already. */
    fun answered(answer: Intent) {
        val status = answer.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
        if (status == PackageInstaller.STATUS_SUCCESS || answer.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, session) != session) return
        stage = if (file?.exists() == true) Stage.Ready else Stage.Found
        when (status) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                waits = asked && !allowed
                val question = IntentCompat.getParcelableExtra(answer, Intent.EXTRA_INTENT, Intent::class.java)
                if (asked && Wisp.shown && question != null) runCatching { context.startActivity(question.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) } else tap()
            }
            PackageInstaller.STATUS_FAILURE_ABORTED -> tap()
            PackageInstaller.STATUS_FAILURE_CONFLICT, PackageInstaller.STATUS_FAILURE_INCOMPATIBLE -> {
                tap()
                problem = "This Wisp can't be updated in place. Remove it, then install the newest one."
            }
            PackageInstaller.STATUS_FAILURE_STORAGE -> problem = "There's no room on this phone for the newest Wisp."
            else -> {
                tap()
                problem = "Android couldn't take the newest Wisp."
            }
        }
    }

    private fun tap() {
        // Before it's allowed, that's all Android was asking about.
        if (allowed) kept.edit { putBoolean("tap", true) }
        ask()
    }
}

/** Android's answer to an update, and the first thing that runs in the new Wisp. */
class Updated : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == Intent.ACTION_MY_PACKAGE_REPLACED) {
            Faces.work.execute { Faces.drawAll(context.applicationContext) }
            Looker.later(context)
        } else Updates.answered(intent)
    }
}

/** Looks twice a day, and puts a downloaded update in once nobody's using Wisp. */
@SuppressLint("SpecifyJobSchedulerIdRange")
class UpdateJob : JobService() {
    private var job: Job? = null

    override fun onStartJob(params: JobParameters): Boolean {
        job = Wisp.scope.launch {
            withTimeoutOrNull(8 * 60_000) {
                Updates.look()
                val idle = !Wisp.shown && Here.awake == null && Wisp.everyServer.none { Doing(it.second).busy && Wisp.here(it.first) }
                if (idle && !Updates.needsTap && Updates.stage == Updates.Stage.Ready) {
                    Updates.goIn(false)
                    // It ends here when it goes in; this is for when it doesn't.
                    delay(60_000)
                }
            }
            jobFinished(params, false)
        }
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean {
        job?.cancel()
        return false
    }

    companion object {
        const val SOON = 2
        const val DAILY = 3
    }
}

private fun megabytes(bytes: Long) = "${maxOf(1, (bytes + 500_000) / 1_000_000)} MB"

/** On Home, only when there's something to press: the rest happens by itself. */
@Composable
fun UpdateCard() {
    val stage = Updates.stage
    val waits = (stage == Updates.Stage.Ready || stage == Updates.Stage.GoingIn) && Updates.needsTap
    if (stage != Updates.Stage.Found && !waits) return
    if (stage == Updates.Stage.Found && Updates.problem != null) return
    Column(Modifier.fillMaxWidth().padding(top = 16.dp).cloth().padding(18.dp, 17.dp, 18.dp, 16.dp), Arrangement.spacedBy(12.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(13.dp), verticalAlignment = Alignment.CenterVertically) {
            Pic("g-wave", Modifier.height(58.dp))
            Column(Modifier.weight(1f)) {
                Text("There's a newer Wisp", style = fig(16.5, Semi))
                Text(when {
                    !waits -> "It's ${megabytes(Updates.size)}. It comes by itself on Wi-Fi."
                    !Updates.allowed -> "Android asks if Wisp may install it. Allow that once, and the next ones go in by themselves."
                    Here.awake != null -> "Your server on this phone stops for it, and Wisp closes. Open it again after."
                    else -> "Android asks you to confirm. Wisp closes when it's in, so open it again after."
                }, style = fig(14.5, color = Ink.soft))
            }
        }
        Press(if (waits) "Update" else "Get it now", modifier = Modifier.fillMaxWidth(), enabled = stage != Updates.Stage.GoingIn) { Wisp.scope.launch { if (waits) Updates.goIn(true) else Updates.get() } }
    }
}

/** In the app's settings: which Wisp this is, and how it stands with a newer one. */
@Composable
fun VersionLine(version: String) {
    val stage = Updates.stage
    val sub = Updates.problem ?: when {
        !Updates.on && !Updates.looking -> "${Updates.named(version)}. Made by hand, so it doesn't update itself."
        Updates.looking -> "Looking for a newer one"
        stage == Updates.Stage.Found -> "${Updates.named(Updates.version)} is out"
        stage == Updates.Stage.Getting -> "Getting ${Updates.named(Updates.version)}: ${Updates.done / 1_000_000} of ${megabytes(Updates.size)}"
        stage == Updates.Stage.Ready -> "${Updates.named(Updates.version)} is ready" + if (Updates.needsTap) "" else ". It goes in when you leave Wisp"
        stage == Updates.Stage.GoingIn -> "Going in. Wisp closes for a moment"
        else -> "${Updates.named(version)}, the newest"
    }
    Line("Version", sub, bad = Updates.problem != null, lines = 4) {
        if (Updates.on || Updates.problem != null) when (stage) {
            Updates.Stage.None -> Press("Check", Kind.Wood, small = true, enabled = !Updates.looking) { Wisp.scope.launch { Updates.look(asked = true) } }
            Updates.Stage.Found -> Press("Get it", Kind.Wood, small = true, enabled = !Updates.looking) { Wisp.scope.launch { Updates.get() } }
            Updates.Stage.Ready -> Press("Update", small = true) { Wisp.scope.launch { Updates.goIn(true) } }
            else -> {}
        }
    }
}
