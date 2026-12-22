package ir.kasra.kasrang.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.isSpecified
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import ir.kasra.kasrang.core.Language
import kotlin.math.cos
import kotlin.math.sin

private const val DEG = .017453293f

// Projection onto the visible hemisphere. Precompute trigonometry once per atlas.
internal class SpherePoint(position: Offset) {
    private val radius = cos(position.y * DEG)
    private val x = radius * sin(position.x * DEG)
    private val y = sin(position.y * DEG)
    private val z = radius * cos(position.x * DEG)

    fun project(camera: Camera): Offset {
        val front = x * camera.sinYaw + z * camera.cosYaw
        if (front * camera.cosTilt + y * camera.sinTilt < 0) return Offset.Unspecified
        return camera.center + Offset(x * camera.cosYaw - z * camera.sinYaw,
            front * camera.sinTilt - y * camera.cosTilt) * camera.radius
    }
}

internal class Camera(yaw: Float, tilt: Float, val center: Offset, val radius: Float) {
    val cosYaw = cos(yaw * DEG)
    val sinYaw = sin(yaw * DEG)
    val cosTilt = cos(tilt * DEG)
    val sinTilt = sin(tilt * DEG)
}

@Composable
internal fun Globe(map: Atlas, a: Offset?, b: Offset?, tone: Color, active: Boolean) {
    val palette = LocalPalette.current
    val first = a ?: b ?: Offset(15f, 24f)
    val last = b ?: first
    var yaw by remember(a,b) { mutableFloatStateOf(first.x + ((last.x-first.x+540f)%360f-180f)/2f) }
    var tilt by remember(a,b) { mutableFloatStateOf((first.y+last.y)/2f) }
    Canvas(Modifier.fillMaxWidth().height(218.dp)
        .semantics { contentDescription = Language.tr("Rotate globe") }
        .pointerInput(a,b) {
            detectDragGestures { change, amount ->
                change.consume()
                yaw -= amount.x * 90f / size.height
                tilt = (tilt + amount.y * 90f / size.height).coerceIn(-89f,89f)
            }
        }) {
        val radius = size.minDimension * .46f
        val camera = Camera(yaw, tilt, center, radius)
        drawCircle(Brush.radialGradient(listOf(tone.copy(alpha=.26f), tone.copy(alpha=.045f)),
            center - Offset(radius*.34f,radius*.42f),radius), radius)
        drawCircle(tone.copy(alpha=.55f), radius, style=Stroke(1.dp.toPx()))
        val outline = Path()
        for (ring in map.globeRings) {
            var pen = false
            for (v in ring) {
                val point = v.project(camera)
                if (point.isSpecified) {
                    if (pen) outline.lineTo(point.x,point.y) else outline.moveTo(point.x,point.y)
                }
                pen = point.isSpecified
            }
        }
        drawPath(outline, tone.copy(alpha=.65f), style=Stroke(.7.dp.toPx()))
        val points = map.globeDots.map { it.project(camera) }.filter { it.isSpecified }
        drawPoints(points,PointMode.Points,tone.copy(alpha=.75f),1.5.dp.toPx(),StrokeCap.Round)
        val start = a?.let { SpherePoint(it).project(camera) }?.takeIf { it.isSpecified }
        val end = b?.let { SpherePoint(it).project(camera) }?.takeIf { it.isSpecified }
        if (active && start != null && end != null) {
            val mid = (start + end)/2f - Offset(0f,radius*.42f)
            val path = Path().apply {
                moveTo(start.x,start.y)
                quadraticTo(mid.x,mid.y,end.x,end.y)
            }
            drawPath(path,tone,style=Stroke(2.dp.toPx()))
        }
        fun pin(point: Offset, ink: Color) {
            drawCircle(palette.card,5.dp.toPx(),point)
            drawCircle(ink,3.5.dp.toPx(),point)
        }
        if (start != null) pin(start,palette.success)
        if (end != null) pin(end,tone)
    }
}
