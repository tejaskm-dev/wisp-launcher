package app.wisp.phone

import android.content.Context
import android.os.Build
import android.provider.Settings
import androidx.compose.runtime.Immutable
import java.util.Date
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.suspendCancellableCoroutine
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener

/**
 * What the engine speaks. Fields are read by name (`server["name"].text`), and a missing one is just
 * empty: a computer on another version of Wisp shouldn't stop a screen from showing.
 */
@Immutable
class JSON private constructor(private val value: Any?) {
    operator fun get(key: String): JSON = (value as? Map<*, *>)?.get(key) as? JSON ?: Null

    val text get() = value as? String ?: ""

    /** The text, unless there's none. */
    val some get() = text.ifEmpty { null }
    val double get() = value as? Double ?: 0.0
    val int get() = double.toInt()
    val long get() = double.toLong()
    val on get() = value == true

    @Suppress("UNCHECKED_CAST")
    val all get() = value as? List<JSON> ?: emptyList()
    val texts get() = all.map { it.text }
    val exists get() = value != null

    /** A time in milliseconds. */
    val date get() = (value as? Double)?.let { Date(it.toLong()) }

    @Suppress("UNCHECKED_CAST")
    val fields get() = value as? Map<String, JSON> ?: emptyMap()

    fun with(vararg changes: Pair<String, Any?>) = JSON(fields + changes.associate { it.first to of(it.second) })

    override fun equals(other: Any?) = other is JSON && value == other.value
    override fun hashCode() = value.hashCode()
    override fun toString() = plain()?.toString() ?: "null"

    private fun plain(): Any? = when (value) {
        null -> JSONObject.NULL
        is Map<*, *> -> JSONObject().also { out -> fields.forEach { (key, one) -> out.put(key, one.plain()) } }
        is List<*> -> JSONArray().also { out -> all.forEach { out.put(it.plain()) } }
        is Double -> if (value == Math.rint(value) && Math.abs(value) < 1e15) value.toLong() else value
        else -> value
    }

    /** Ready to send. Text needs its quotes. */
    val sent get() = if (value is String) JSONObject.quote(value) else toString()

    companion object {
        val Null = JSON(null)

        fun of(any: Any?): JSON = when (any) {
            null, JSONObject.NULL -> Null
            is JSON -> any
            is String, is Boolean -> JSON(any)
            is Number -> JSON(any.toDouble())
            is JSONObject -> JSON(any.keys().asSequence().associateWith { of(any.get(it)) })
            is JSONArray -> JSON((0 until any.length()).map { of(any.get(it)) })
            is Map<*, *> -> JSON(any.entries.associate { it.key.toString() to of(it.value) })
            is Iterable<*> -> JSON(any.map(::of))
            else -> Null
        }

        fun parse(text: String): JSON = runCatching { of(JSONTokener(text).nextValue()) }.getOrDefault(Null)
    }
}

/** `json("name" to "Maple", "on" to true)` */
fun json(vararg fields: Pair<String, Any?>) = JSON.of(fields.toMap())

/** Why something didn't work, in words made to be shown. */
class Said(message: String) : Exception(message)

/** The Rust engine: asked by name, answers later, and tells what happens. */
object Engine {
    private val waiting = ConcurrentHashMap<Long, CancellableContinuation<JSON>>()
    private val last = AtomicLong()
    @Volatile private var hears: (JSON) -> Unit = {}

    @JvmStatic private external fun begin(context: Context, config: String): Boolean
    @JvmStatic private external fun ask(id: Long, method: String, params: String)

    fun start(context: Context, hears: (JSON) -> Unit): Boolean {
        this.hears = hears
        val name = runCatching { Settings.Global.getString(context.contentResolver, Settings.Global.DEVICE_NAME) }.getOrNull() ?: Build.MODEL
        val maker = Build.MANUFACTURER.replaceFirstChar { it.uppercase() }
        val model = if (Build.MODEL.startsWith(maker, ignoreCase = true)) Build.MODEL else "$maker ${Build.MODEL}"
        return runCatching {
            System.loadLibrary("wisp_phone")
            begin(context.applicationContext, json("dir" to context.filesDir.path, "name" to name, "model" to model, "host" to Here.place(context.applicationContext)).sent)
        }.getOrDefault(false)
    }

    suspend fun call(method: String, params: JSON = json()): JSON = suspendCancellableCoroutine { waits ->
        val id = last.incrementAndGet()
        waiting[id] = waits
        waits.invokeOnCancellation { waiting.remove(id) }
        ask(id, method, params.sent)
    }

    // From the engine's own threads.
    @JvmStatic fun told(text: String) = hears(JSON.parse(text))
    @JvmStatic fun answered(id: Long, ok: Boolean, text: String) {
        val one = waiting.remove(id) ?: return
        val answer = JSON.parse(text)
        if (ok) one.resume(answer) else one.resumeWithException(Said(answer.text))
    }
}
