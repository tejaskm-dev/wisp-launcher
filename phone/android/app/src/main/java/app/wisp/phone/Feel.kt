package app.wisp.phone

import android.annotation.SuppressLint
import android.content.Context
import android.content.SharedPreferences
import android.media.AudioAttributes
import android.media.SoundPool
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import android.os.VibrationAttributes
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import kotlin.reflect.KProperty

/** How the app should look, sound and feel, set behind the gear. Kept on this phone only. */
object Taste {
    private lateinit var store: SharedPreferences

    private class Flag(private val key: String, private val first: Boolean) {
        private var now by mutableStateOf(first)
        fun read() { now = store.getBoolean(key, first) }
        operator fun getValue(taste: Taste, property: KProperty<*>) = now
        operator fun setValue(taste: Taste, property: KProperty<*>, value: Boolean) { now = value; store.edit { putBoolean(key, value) } }
    }

    private class Choice(private val key: String, private val first: String) {
        private var now by mutableStateOf(first)
        fun read() { now = store.getString(key, first) ?: first }
        operator fun getValue(taste: Taste, property: KProperty<*>) = now
        operator fun setValue(taste: Taste, property: KProperty<*>, value: String) { now = value; store.edit { putString(key, value) } }
    }

    private val flags = List(5) { listOf("sounds" to true, "haptics" to true, "calm" to false, "petals" to true, "signs" to true)[it].let { (key, first) -> Flag(key, first) } }
    var sounds by flags[0]
    var haptics by flags[1]
    var calm by flags[2]
    var petals by flags[3]
    var signs by flags[4]

    /** The way up to the shrine has been seen, so Wisp opens at its top. */
    private val seen = Flag("welcomed", false)
    var welcomed by seen

    /** This phone had an account of its own when the app was last open. */
    private val owns = Flag("own", false)
    var own by owns

    /** soft, normal or loud */
    private val louds = Choice("loud", "normal")
    var loud by louds

    /** The tab the app opens on, or "last". */
    private val starts = Choice("start", "home")
    var start by starts

    private val places = Choice("place", "")

    /** The computer whose servers are shown, or empty for all. */
    var place by places

    fun load(context: Context) {
        store = context.getSharedPreferences("taste", Context.MODE_PRIVATE)
        flags.forEach { it.read() }
        seen.read()
        owns.read()
        louds.read()
        places.read()
        starts.read()
    }

    val firstTab get() = (if (start == "last") store.getString("tab", "home") else start).let { id -> Tab.entries.firstOrNull { it.name.lowercase() == id } ?: Tab.Home }
    fun was(tab: Tab) = store.edit { putString("tab", tab.name.lowercase()) }
}

/** Less movement: the phone's own setting, or the one behind the gear. */
val LocalCalm = compositionLocalOf { false }

/** Everything that makes a sound, with the knock that goes with it. */
enum class Cue {
    Tap, Press, Tick, Hop, Land, Open, Close, Sheet, On, Off, Send, Chime, Bell, Drum, Done, Wrong;

    val takes get() = if (this == Tap) listOf("tap1", "tap2", "tap3") else listOf(name.lowercase())

    /** Shaped like the sound: where it knocks, it knocks. Strength, how sharp, and when. */
    internal val knocks: List<Knock>
        get() = when (this) {
            Tap -> listOf(Knock(.45f, .6f))
            Press -> listOf(Knock(.75f, .35f, 20))
            Tick -> listOf(Knock(.35f, .85f))
            Hop -> listOf(Knock(.35f, .5f))
            Land -> listOf(Knock(.8f, .2f), Knock(.25f, .5f, 70))
            Open -> listOf(Knock(.25f, .9f), Knock(.42f, .4f, 180))
            Close -> listOf(Knock(.2f, .9f), Knock(.55f, .3f, 100))
            Sheet -> listOf(Knock(.25f, .9f))
            On -> listOf(Knock(.6f, .8f), Knock(.25f, .9f, 60))
            Off -> listOf(Knock(.45f, .35f))
            Send -> listOf(Knock(.25f, .9f), Knock(.5f, .7f, 100))
            Chime -> listOf(Knock(.5f, .75f), Knock(.3f, .9f, 100))
            Bell -> listOf(Knock(1f, .3f), Knock(.5f, .2f, 90), Knock(.25f, .5f, 220))
            Drum -> listOf(Knock(1f, .1f))
            Done -> listOf(Knock(.45f, .5f), Knock(.7f, .7f, 110))
            Wrong -> listOf(Knock(.9f, .25f), Knock(.75f, .2f, 115))
        }
}

internal class Knock(val strength: Float, val sharp: Float, val at: Int = 0)

/** Plays them, on a thread of their own, so nothing on screen waits for a sound. */
object Feel {
    private lateinit var worker: Handler
    private lateinit var pool: SoundPool
    private val sounds = HashMap<String, Int>()
    private val played = HashMap<Cue, Long>()
    private var motor: Vibrator? = null

    fun load(context: Context) {
        worker = Handler(HandlerThread("feel").apply { start() }.looper)
        worker.postDelayed({
            // Quiet when the phone is on silent, and music keeps playing.
            pool = SoundPool.Builder().setMaxStreams(6).setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ASSISTANCE_SONIFICATION).setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build()).build()
            Cue.entries.flatMap { it.takes }.forEach { name -> context.assets.openFd("sounds/$name.wav").use { sounds[name] = pool.load(it, 1) } }
            motor = if (Build.VERSION.SDK_INT >= 31) context.getSystemService(VibratorManager::class.java).defaultVibrator else @Suppress("DEPRECATION") context.getSystemService(Vibrator::class.java)
        }, 350)
    }

    fun play(cue: Cue, volume: Float = 1f, after: Long = 0) {
        val now = SystemClock.uptimeMillis()
        // A server coming up is told by its bell; the sign that says the same stays quiet.
        if ((cue == Cue.Done || cue == Cue.Chime) && listOf(Cue.Bell, Cue.Drum, Cue.Wrong).any { now - (played[it] ?: 0) < 1200 }) return
        if (now - (played[cue] ?: 0) < 45) return
        played[cue] = now
        val loud = volume * when (Taste.loud) { "soft" -> .28f; "loud" -> 1f; else -> .6f }
        val sound = Taste.sounds
        val touch = Taste.haptics
        worker.postDelayed({
            if (sound) sounds[cue.takes.random()]?.let { pool.play(it, loud, loud, 1, 0, 1f) }
            if (touch) knock(cue.knocks)
        }, after)
    }

    @SuppressLint("MissingPermission")
    private fun knock(knocks: List<Knock>) {
        val motor = motor?.takeIf { it.hasVibrator() } ?: return
        val effect = runCatching { effect(motor, knocks) }.getOrNull() ?: return
        if (Build.VERSION.SDK_INT >= 33) motor.vibrate(effect, VibrationAttributes.createForUsage(VibrationAttributes.USAGE_TOUCH)) else motor.vibrate(effect)
    }

    private fun effect(motor: Vibrator, knocks: List<Knock>): VibrationEffect {
        if (Build.VERSION.SDK_INT >= 30) {
            val kinds = knocks.map {
                when {
                    it.sharp > .8f -> VibrationEffect.Composition.PRIMITIVE_TICK
                    it.sharp < .22f && Build.VERSION.SDK_INT >= 31 -> VibrationEffect.Composition.PRIMITIVE_THUD
                    else -> VibrationEffect.Composition.PRIMITIVE_CLICK
                }
            }
            if (motor.areAllPrimitivesSupported(*kinds.toIntArray())) {
                val whole = VibrationEffect.startComposition()
                var last = 0
                knocks.forEachIndexed { n, knock ->
                    whole.addPrimitive(kinds[n], knock.strength, maxOf(0, knock.at - last - if (n == 0) 0 else 15))
                    last = knock.at
                }
                return whole.compose()
            }
        }
        if (motor.hasAmplitudeControl()) {
            val times = ArrayList<Long>()
            val strengths = ArrayList<Int>()
            var end = 0L
            for (knock in knocks) {
                times += maxOf(0L, knock.at - end)
                strengths += 0
                val length = if (knock.sharp > .6f) 9L else if (knock.sharp < .22f) 26L else 15L
                times += length
                strengths += (70 + knock.strength * 185).toInt()
                end = knock.at + length
            }
            return VibrationEffect.createWaveform(times.toLongArray(), strengths.toIntArray(), -1)
        }
        if (Build.VERSION.SDK_INT >= 29) return VibrationEffect.createPredefined(if (knocks.first().strength > .7f) VibrationEffect.EFFECT_CLICK else VibrationEffect.EFFECT_TICK)
        return VibrationEffect.createOneShot(12, VibrationEffect.DEFAULT_AMPLITUDE)
    }
}
