package ir.kasra.kasrang.core

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.LuminanceSource
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.RGBLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer

/** Reads QR codes on the device. Nothing is sent anywhere. */
object QrCodes {
    private val hints = mapOf(
        DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
        DecodeHintType.TRY_HARDER to true,
        // Dark themes often show light codes on a dark background.
        DecodeHintType.ALSO_INVERTED to true,
    )

    private fun decode(source: LuminanceSource): String? = try {
        MultiFormatReader().decode(BinaryBitmap(HybridBinarizer(source)), hints).text?.takeIf { it.isNotBlank() }
    } catch (_: ReaderException) { null }

    /** [luma] is the Y plane of a camera frame, [stride] bytes per row. */
    fun decode(luma: ByteArray, stride: Int, width: Int, height: Int): String? =
        decode(PlanarYUVLuminanceSource(luma, stride, height, 0, 0, width, height, false))

    fun decode(bitmap: Bitmap): String? {
        val pixels = IntArray(bitmap.width * bitmap.height)
        bitmap.getPixels(pixels, 0, bitmap.width, 0, 0, bitmap.width, bitmap.height)
        return decode(RGBLuminanceSource(bitmap.width, bitmap.height, pixels))
    }

    fun decode(context: Context, image: Uri): String? {
        fun read(options: BitmapFactory.Options) =
            context.contentResolver.openInputStream(image)?.use { BitmapFactory.decodeStream(it, null, options) }
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        read(size)
        var sample = 1
        while (maxOf(size.outWidth, size.outHeight) / sample > 2400) sample *= 2
        return read(BitmapFactory.Options().apply { inSampleSize = sample })?.let(::decode)
    }
}
