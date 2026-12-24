package ir.kasra.kasrang.ui

import android.content.res.AssetManager
import androidx.compose.animation.core.*
import androidx.compose.foundation.clickable
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.center
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import ir.kasra.kasrang.core.Language
import ir.kasra.kasrang.core.Phase
import ir.kasra.kasrang.core.PublicIp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.DataInputStream
import java.math.BigInteger
import java.nio.ByteBuffer
import java.util.zip.Inflater
import java.util.zip.InflaterInputStream
import kotlin.math.abs

internal data class Place(val code: String, val city: String = "", val point: Offset? = null)

/** Finds the city of an address offline. scripts/atlas_format.py describes the files, which the desktop reads too. */
internal fun lookupPlace(assets: AssetManager, ip: PublicIp): Place? {
    val fallback = ip.country?.let { Place(it) }
    return runCatching {
        val address = BigInteger(1, ip.address.address)
        val family = if (ip.address.address.size == 4) 4 else 6
        val index = assets.open("cities.idx").use { it.readBytes() }
        fun start(entry: Int) = BigInteger(1, index.copyOfRange(entry * 21 + 1, entry * 21 + 17))
        var low = 0
        var high = index.size / 21
        while (low < high) {
            val mid = (low + high) / 2
            val other = index[mid * 21].toInt()
            if (other < family || other == family && start(mid) <= address) low = mid + 1 else high = mid
        }
        val entry = low - 1
        if (entry < 0 || index[entry * 21].toInt() != family) return fallback
        // Only inflate the page with this address and one page of city names.
        fun page(name: String, offset: Int): DataInputStream {
            val stream = assets.open(name, AssetManager.ACCESS_RANDOM)
            try {
                check(stream.skip(offset.toLong()) == offset.toLong())
                return DataInputStream(InflaterInputStream(stream, Inflater(), 8192).buffered(16384))
            } catch (e: Exception) {
                stream.close()
                throw e
            }
        }
        /** Reads one value of a table stored as all high bytes, then all low bytes. */
        fun DataInputStream.split(count: Int, row: Int): Int {
            val table = ByteArray(count * 2).also(::readFully)
            return (table[row].toInt() and 255 shl 8) or (table[count + row].toInt() and 255)
        }
        val id = page("cities.bin", ByteBuffer.wrap(index).getInt(entry * 21 + 17)).use { input ->
            val count = input.readUnsignedShort()
            val zeros = ByteArray(count - 1).also(input::readFully)
            var from = start(entry)
            var row = 0
            for (gap in zeros.indices) {
                var value = BigInteger.ZERO
                var shift = 0
                do {
                    val byte = input.readUnsignedByte()
                    value = value.or(BigInteger.valueOf((byte and 127).toLong()).shiftLeft(shift))
                    shift += 7
                } while (byte > 127)
                from += value.shiftLeft(zeros[gap].toInt())
                if (from <= address) row = gap + 1
            }
            var last = 0
            val ids = IntArray(input.readUnsignedShort()) {
                var shift = 0
                do {
                    val byte = input.readUnsignedByte()
                    last += (byte and 127) shl shift
                    shift += 7
                } while (byte > 127)
                last
            }
            ids[input.split(count, row)]
        }
        val names = assets.open("places.idx").use { ByteBuffer.wrap(it.readBytes()).getInt(id / 1024 * 4) }
        page("places.bin", names).use { input ->
            val count = input.readUnsignedShort()
            val row = id % 1024
            val x = (input.split(count, row) - 18000) / 100f
            val y = (input.split(count, row) - 9000) / 100f
            val line = input.bufferedReader().lineSequence().elementAt(row)
            val code = line.take(2)
            if (code == "ZZ" || ip.country != null && code != ip.country) fallback
            else Place(code, line.drop(2), Offset(x, y))
        }
    }.getOrDefault(fallback)
}

internal class Atlas(json: JSONObject) {
    private fun JSONArray.point() = Offset(getDouble(0).toFloat(), getDouble(1).toFloat())
    val dots = json.getJSONArray("dots").run { List(length()) { getJSONArray(it).point() } }
    val globeDots = dots.map(::SpherePoint)
    val globeRings = mutableListOf<List<SpherePoint>>()
    val borders = json.getJSONObject("borders").run {
        keys().asSequence().associateWith { code ->
            val rings = getJSONArray(code)
            Path().apply {
                fillType = PathFillType.EvenOdd
                for (i in 0 until rings.length()) {
                    val ring = rings.getJSONArray(i)
                    val vertices = ArrayList<SpherePoint>(ring.length())
                    globeRings.add(vertices)
                    for (j in 0 until ring.length()) {
                        val point = ring.getJSONArray(j).point()
                        vertices.add(SpherePoint(point))
                        if (j == 0) moveTo(point.x, -point.y) else lineTo(point.x, -point.y)
                    }
                    close()
                }
            }
        }
    }
    val markers = json.getJSONObject("markers").run { keys().asSequence().associateWith { getJSONArray(it).point() } }
}

@Volatile private var cachedAtlas: Atlas? = null

@Synchronized
internal fun loadAtlas(assets: AssetManager): Atlas = cachedAtlas ?: assets.open("atlas.json")
    .bufferedReader().use { Atlas(JSONObject(it.readText())) }.also { cachedAtlas = it }

@Composable
internal fun WorldMap(phase: Phase, target: String?, low: Boolean) {
    val assets = LocalContext.current.assets
    val atlas by produceState(cachedAtlas) {
        if (value == null) {
            value = withContext(Dispatchers.IO) {
                loadAtlas(assets)
            }

        }
    }
    val map = atlas ?: return Spacer(Modifier.height(189.dp))
    val p = LocalPalette.current
    val live = phase == Phase.Connected
    val pending = phase == Phase.Connecting || phase == Phase.Switching || phase == Phase.Reconnecting
    val home = Address.home
    val exit = when {
        live || phase == Phase.Paused || phase == Phase.Reconnecting -> Address.exit
        else -> null
    }
    val destination = exit ?: target?.let { Place(it) }
    val reveal = Address.revealed && !pending
    fun position(place: Place?) = (if (reveal) place?.point else null) ?: map.markers[place?.code]
    val a = position(home)
    val b = position(destination)
    val tone = when (phase) {
        Phase.Paused -> p.warning
        Phase.Blocked, Phase.Failed -> p.danger
        else -> p.accent
    }
    val prefs = LocalContext.current.getSharedPreferences("dashboard", 0)
    var globe by remember { mutableStateOf(prefs.getBoolean("globe", false)) }
    Box(Modifier.fillMaxWidth()) {
        if (globe) Globe(map, a, b, tone, live || pending || phase == Phase.Paused)
        else FlatMap(map, home, destination, a, b, phase, low, tone)
        androidx.compose.material3.TextButton(
            modifier = Modifier.align(Alignment.TopEnd).padding(end = 4.dp),
            onClick = {
                globe = !globe
                prefs.edit().putBoolean("globe", globe).apply()
            }
        ) { Text(if (globe) "2D" else "3D", color = p.accent, translate = false,
            modifier = Modifier.background(p.card, Corners.control).padding(horizontal = 9.dp, vertical = 5.dp)) }
    }
    if (home == null && destination == null) return
    val names = countryNames()
    Row(Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        listOf(home, destination).forEachIndexed { index, place ->
            if (place != null) {
                Spacer(Modifier.size(6.dp).background(if (index == 0) p.success else tone, CircleShape))
                Flag(place.code, Modifier.size(21.dp))
            }
            val label = if (place == null) "—" else {
                val country = Language.country(place.code, names[place.code] ?: place.code)
                if (reveal && place.city.isNotBlank()) "≈ ${place.city} · $country"
                else if (index == 1 && exit == null) "$country · ${Language.tr("Server")}" else country
            }
            Text(label, color = p.text, style = KasraTypography.labelMedium, translate = false,
                maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            if (index == 0) Text(if (Language.persian) "←" else "→", color = p.muted)
        }
    }
}

@Composable
private fun FlatMap(map: Atlas, home: Place?, destination: Place?, a: Offset?, b: Offset?,
                    phase: Phase, low: Boolean, tone: Color) {
    val p = LocalPalette.current
    val live = phase == Phase.Connected
    val pending = phase == Phase.Connecting || phase == Phase.Switching || phase == Phase.Reconnecting
    var detail by remember(home, destination) { mutableStateOf(false) }
    val zoom = if (detail && a != null && b != null)
        minOf(3.6f, 260f / maxOf(1f, abs(a.x-b.x)), 85f / maxOf(1f, abs(a.y-b.y))) else if (live || pending || phase == Phase.Paused) 1f else .96f
    val center = if (zoom > 1f && a != null && b != null) (a+b)/2f else Offset(0f, 14f)
    val duration = if (low) 0 else 650
    val z = animateFloatAsState(zoom, tween(duration), label = "Map scale")
    val focus = androidx.compose.animation.core.animateValueAsState(
        center, Offset.VectorConverter, tween(duration), label = "Map center")
    val motion = if (!low && (live || pending) && b != null && a != null &&
        android.animation.ValueAnimator.areAnimatorsEnabled()) {
        rememberInfiniteTransition(label = "Route").animateFloat(0f, 1f,
            infiniteRepeatable(tween(if (pending) 1350 else 3000, easing = LinearEasing)), label = "Signal")
    } else null
    Box(Modifier.fillMaxWidth().height(148.dp).clipToBounds()
        .clickable(enabled = a != null && b != null, onClickLabel = Language.tr("Zoom route")) { detail = !detail }
    ) {
        Spacer(Modifier.matchParentSize().graphicsLayer().drawWithCache {
            val scale = minOf(size.width / 366, size.height / 150) * z.value
            fun project(pt: Offset) = size.center + Offset(pt.x - focus.value.x, focus.value.y - pt.y) * scale
            val dots = map.dots.map { project(it) }
            val origin = project(Offset.Zero)
            val edge = Stroke(.85.dp.toPx()/scale, join = StrokeJoin.Round)
            onDrawBehind {
                withTransform({
                    translate(origin.x, origin.y)
                    scale(scale, scale, Offset.Zero)
                }) {
                    map.borders.entries.forEachIndexed { i, (code, shape) ->
                        val fill = when (code) {
                            home?.code -> p.success.copy(alpha = .86f)
                            destination?.code -> tone.copy(alpha = .86f)
                            else -> tone.copy(alpha = .19f + i%4*.07f)
                        }
                        drawPath(shape, fill)
                    }
                }
                drawPoints(dots, PointMode.Points, tone.copy(alpha = if (live) .46f else .32f),
                    scale.coerceIn(.8.dp.toPx(), 2.6.dp.toPx()), StrokeCap.Round)
                withTransform({
                    translate(origin.x, origin.y)
                    scale(scale, scale, Offset.Zero)
                }) {
                    for (shape in map.borders.values) drawPath(shape, p.card, style = edge)
                }
            }
        })
        Canvas(Modifier.matchParentSize().graphicsLayer()) {
            val scale = minOf(size.width / 366, size.height / 150) * z.value
            fun project(pt: Offset) = size.center + Offset(pt.x - focus.value.x, focus.value.y - pt.y) * scale
            val start = a?.let { project(it) }
            val end = b?.let { project(it) }
            val t = motion?.value ?: 1f
            if (start != null && end != null && (live || pending || phase == Phase.Paused)) {
                val mid = (start + end)/2f - Offset(0f, minOf(size.height*.37f, maxOf(17.dp.toPx(), (end-start).getDistance()*.52f)))
                val k = if (pending && phase != Phase.Reconnecting) t else 1f
                fun point(f: Float) = start*((1-f)*(1-f)) + mid*(2*f*(1-f)) + end*(f*f)
                val control = start + (mid-start)*k
                val tip = point(k)
                val path = Path().apply {
                    moveTo(start.x, start.y)
                    quadraticTo(control.x, control.y, tip.x, tip.y)
                }
                val dash = if (phase == Phase.Reconnecting) PathEffect.dashPathEffect(floatArrayOf(14f,10f), -t*48) else null
                drawPath(path, tone, style = Stroke(1.7.dp.toPx(), pathEffect = dash))
                if (motion != null) drawCircle(p.text, 2.5.dp.toPx(), point(t))
            }
            if (start != null) {
                drawCircle(p.success, 4.dp.toPx(), start)
                drawCircle(Color.White, 2.4.dp.toPx(), start)
            }
            if (end != null) {
                if (motion != null) drawCircle(tone.copy(alpha=.45f*(1-t)), (6+12*t).dp.toPx(), end)
                drawCircle(p.card, 4.5.dp.toPx(), end)
                drawCircle(tone, 3.dp.toPx(), end)
            }
        }
    }
}
