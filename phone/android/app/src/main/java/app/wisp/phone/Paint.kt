package app.wisp.phone

import android.content.res.AssetManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.Base64
import android.util.LruCache
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.roundToInt

// The colours, letters and pictures. The pictures are the same files the iPhone app has.

object Ink {
    val ink = Color(0xFF120E0C)
    val lacquer = Color(0xFF221815)
    val line = Color(0xFF4A3026)
    val cream = Color(0xFFF6E7CC)
    val soft = Color(0xFFC4AB8C)
    val ember = Color(0xFFE2553B)
    val emberSoft = Color(0xFFFF9A83)
    val amber = Color(0xFFF4B04E)
    val paper = Color(0xFFEFD4A9)
    val paperInk = Color(0xFF2A1811)
    val wood = Color(0xFF43231A)
}

object Letters {
    lateinit var pix: FontFamily
    lateinit var fig: FontFamily

    @OptIn(ExperimentalTextApi::class)
    fun load(assets: AssetManager) {
        fun font(file: String, weight: FontWeight) = Font(file, assets, weight, variationSettings = FontVariation.Settings(FontVariation.weight(weight.weight)))
        pix = FontFamily(font("PixelifySans.ttf", FontWeight.SemiBold))
        fig = FontFamily(listOf(FontWeight.Normal, FontWeight.Medium, FontWeight.SemiBold, FontWeight.Bold).map { font("Figtree.ttf", it) })
    }
}

/** Titles. */
fun pix(size: Number, color: Color = Ink.cream) = TextStyle(color, size.toFloat().sp, FontWeight.SemiBold, fontFamily = Letters.pix, lineHeight = 1.1.em)

fun fig(size: Number, weight: FontWeight = FontWeight.Normal, color: Color = Ink.cream) = TextStyle(color, size.toFloat().sp, weight, fontFamily = Letters.fig, lineHeight = 1.27.em)

val Semi = FontWeight.SemiBold
val Bold = FontWeight.Bold

/** Wisp's pictures, decoded once. */
object Art {
    private lateinit var assets: AssetManager
    private val known = ConcurrentHashMap<String, ImageBitmap>()
    private val sent = LruCache<String, ImageBitmap>(120)

    /** Reads the ones the first screens have, before they're asked for. */
    fun load(from: AssetManager) {
        assets = from
        Thread {
            listOf("night", "lit", "wood", "paper", "field", "lantern-off", "lantern-on", "g-tea", "i-server", "i-friends", "i-skin", "i-home", "dust", "ghost", "g-sleep", "i-gear", "seal", "i-chevron", "g-lantern", "g-pair", "g-wave", "field-on", "cloth", "rope", "track").forEach(::image)
        }.apply { priority = Thread.MAX_PRIORITY }.start()
    }

    fun image(name: String): ImageBitmap = known[name] ?: synchronized(name.intern()) {
        known[name] ?: read(name, Bitmap.Config.HARDWARE).asImageBitmap().also { known[name] = it }
    }

    /** One that can be painted with, for the widgets. */
    fun plain(name: String, from: AssetManager = assets) = from.open("$name.webp").use { BitmapFactory.decodeStream(it)!! }

    private fun read(name: String, config: Bitmap.Config) = assets.open("$name.webp").use { BitmapFactory.decodeStream(it, null, BitmapFactory.Options().apply { inPreferredConfig = config })!! }

    /** A picture sent along as text: a player's face, a server's icon. */
    fun inline(text: String): ImageBitmap? = sent[text] ?: bitmap(text)?.asImageBitmap()?.also { sent.put(text, it) }

    fun bitmap(text: String): Bitmap? = runCatching {
        val bytes = Base64.decode(text.substringAfter(','), Base64.DEFAULT)
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
    }.getOrNull()
}

@Composable
fun Pic(name: String, modifier: Modifier = Modifier) = Image(remember(name) { Art.image(name) }, null, modifier, contentScale = ContentScale.Fit)

/** A picture as wide as it's told, and as tall as it is. */
@Composable
fun Pic(name: String, width: Dp, modifier: Modifier = Modifier) {
    val image = remember(name) { Art.image(name) }
    Image(image, null, modifier.width(width).aspectRatio(image.width.toFloat() / image.height), contentScale = ContentScale.FillBounds)
}

/**
 * Draws a picture whose edges keep their size however big it's drawn. `cutX` and `cutY` are in the
 * picture's own dots, `edge` is how big the top and bottom ones come out.
 */
fun DrawScope.slice(image: ImageBitmap, cutX: Int, cutY: Int, edge: Float, tiled: Boolean = false, hollow: Boolean = false, at: Offset = Offset.Zero, area: Size = size, alpha: Float = 1f) {
    val scale = edge / cutY
    val wide = area.width.roundToInt()
    val tall = area.height.roundToInt()
    if (wide <= 0 || tall <= 0) return
    val left = minOf((cutX * scale).roundToInt(), wide / 2)
    val top = minOf(edge.roundToInt(), tall / 2)
    val fromX = intArrayOf(0, cutX, image.width - cutX, image.width)
    val fromY = intArrayOf(0, cutY, image.height - cutY, image.height)
    val toX = intArrayOf(0, left, wide - left, wide)
    val toY = intArrayOf(0, top, tall - top, tall)
    val x0 = at.x.roundToInt()
    val y0 = at.y.roundToInt()
    for (row in 0..2) for (column in 0..2) {
        if (hollow && row == 1 && column == 1) continue
        val from = IntOffset(fromX[column], fromY[row])
        val size = IntSize(fromX[column + 1] - from.x, fromY[row + 1] - from.y)
        val width = toX[column + 1] - toX[column]
        val height = toY[row + 1] - toY[row]
        if (width <= 0 || height <= 0) continue
        if (!tiled || (row != 1 && column != 1)) {
            drawImage(image, from, size, IntOffset(x0 + toX[column], y0 + toY[row]), IntSize(width, height), alpha)
            continue
        }
        val stepX = if (column == 1) maxOf(1, (size.width * scale).roundToInt()) else width
        val stepY = if (row == 1) maxOf(1, (size.height * scale).roundToInt()) else height
        var y = 0
        while (y < height) {
            var x = 0
            while (x < width) {
                val w = minOf(stepX, width - x)
                val h = minOf(stepY, height - y)
                drawImage(image, from, IntSize(maxOf(1, size.width * w / stepX), maxOf(1, size.height * h / stepY)), IntOffset(x0 + toX[column] + x, y0 + toY[row] + y), IntSize(w, h), alpha)
                x += stepX
            }
            y += stepY
        }
    }
}

fun Modifier.slice(name: String, cutX: Int, cutY: Int, edge: Dp, tiled: Boolean = false, hollow: Boolean = false): Modifier {
    val image = Art.image(name)
    return drawBehind { slice(image, cutX, cutY, edge.toPx(), tiled, hollow) }
}

fun Modifier.parchment(edge: Dp = 11.dp) = slice("paper", 18, 17, edge)
fun Modifier.wood(edge: Dp = 11.dp) = slice("wood", 18, 17, edge)
fun Modifier.cloth() = slice("cloth", 22, 22, 14.dp, tiled = true)
fun Modifier.field(on: Boolean = false, edge: Dp = 9.dp) = slice(if (on) "field-on" else "field", 13, 13, edge)

private val inside = Brush.verticalGradient(listOf(Color(0xFF2A1C18), Color(0xFF1F1512)))

/** A walnut edge: its middle would stretch the wood's grain over a tall list. */
fun Modifier.framed(): Modifier {
    val image = Art.image("field")
    return drawBehind {
        val in5 = 5.dp.toPx()
        drawRect(inside, Offset(in5, in5), Size(size.width - in5 * 2, size.height - in5 * 2))
        slice(image, 13, 13, 8.dp.toPx(), hollow = true)
    }
}

@Composable
fun Lantern(lit: Boolean, width: Dp = 29.dp, modifier: Modifier = Modifier) {
    val glow = animateFloatAsState(if (lit) 1f else 0f, tween(800), label = "lantern")
    Box(modifier.size(width, width * 1.44f).drawBehind {
        val whole = IntSize(size.width.roundToInt(), size.height.roundToInt())
        if (glow.value < 1f) drawImage(Art.image("lantern-off"), dstSize = whole)
        if (glow.value > 0f) drawImage(Art.image("lantern-on"), dstSize = whole, alpha = glow.value)
    })
}

/** Someone: their Minecraft face when it's known, or one of the ghosts, always the same one. */
@Composable
fun Face(name: String, face: String? = null, size: Dp = 44.dp, modifier: Modifier = Modifier) {
    val image = remember(face) { face?.let(Art::inline) }
    Box(modifier.size(size), Alignment.Center) {
        if (image != null) Image(image, null, Modifier.size(size).field(edge = size * 0.12f).padding(size * 0.1f), contentScale = ContentScale.Fit, filterQuality = FilterQuality.None)
        else Pic(ghost(name), Modifier.size(size))
    }
}

fun ghost(name: String) = listOf("ghost-tea", "ghost-teal", "ghost-red", "ghost-pink")[name.lowercase().codePoints().sum() % 4]

fun Modifier.inked() = background(Ink.ink)
