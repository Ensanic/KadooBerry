package ir.kasra.kasrang.service

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import androidx.compose.ui.graphics.asAndroidPath
import ir.kasra.kasrang.core.TrafficPoint
import ir.kasra.kasrang.ui.loadAtlas

internal object WidgetArt {
    private var cached: Bitmap? = null
    private var marker: String? = null

    @Synchronized
    fun map(context: Context, country: String?): Bitmap {
        cached?.takeIf { marker == country }?.let { return it }
        val atlas = loadAtlas(context.assets)
        val bitmap = Bitmap.createBitmap(450, 186, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        canvas.translate(225f, 110f)
        canvas.scale(1.22f,1.22f)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        for ((code,path) in atlas.borders) {
            paint.color = if (code == country) 0xFFCCB1FF.toInt() else 0xFF594680.toInt()
            canvas.drawPath(path.asAndroidPath(),paint)
        }
        paint.color = 0xFF9C80CD.toInt()
        for (point in atlas.dots) canvas.drawCircle(point.x,-point.y,.58f,paint)
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = .8f
        paint.color = 0xFF17171F.toInt()
        for (path in atlas.borders.values) canvas.drawPath(path.asAndroidPath(),paint)
        atlas.markers[country]?.let {
            paint.style = Paint.Style.FILL
            canvas.drawCircle(it.x,-it.y,5f,paint)
            paint.color = 0xFFFFFFFF.toInt()
            canvas.drawCircle(it.x,-it.y,3f,paint)
        }
        marker = country
        cached = bitmap
        return bitmap
    }

    fun traffic(points: List<TrafficPoint>): Bitmap {
        val bitmap = Bitmap.createBitmap(480,72,Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 3f
            strokeJoin = Paint.Join.ROUND
        }
        val peak = maxOf(1L,points.maxOfOrNull { maxOf(it.downBps,it.upBps) } ?: 0L)
        val end = points.lastOrNull()?.tsMs ?: return bitmap
        fun line(color: Int, rate: (TrafficPoint) -> Long) {
            paint.color = color
            val path = Path()
            points.forEachIndexed { index, point ->
                val x = 478f - (end - point.tsMs) * 476f / 60_000
                val y = 68f - rate(point) * 64f / peak
                if (index == 0) path.moveTo(x,y) else path.lineTo(x,y)
                if (index == points.lastIndex) canvas.drawCircle(x,y,2f,paint)
            }
            canvas.drawPath(path,paint)
        }
        line(0xFFB69BFF.toInt()) { it.upBps }
        line(0xFF5FE0BF.toInt()) { it.downBps }
        return bitmap
    }
}
