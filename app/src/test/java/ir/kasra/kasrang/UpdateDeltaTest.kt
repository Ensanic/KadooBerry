package ir.kasra.kasrang

import ir.kasra.kasrang.core.applyDelta
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.DataOutputStream
import java.nio.file.Files
import java.security.MessageDigest
import java.util.zip.GZIPOutputStream

class UpdateDeltaTest {
    @Test
    fun rebuildsDeltaAndRejectsWrongBase() = runBlocking {
        val folder = Files.createTempDirectory("update-delta").toFile()
        try {
            val base = folder.resolve("base")
            val patch = folder.resolve("patch")
            val target = folder.resolve("target")
            base.writeText("old")
            DataOutputStream(GZIPOutputStream(patch.outputStream())).use { out ->
                out.writeBytes("KDP1")
                out.write(MessageDigest.getInstance("SHA-256").digest("old".toByteArray()))
                listOf(4L, 3L, 1L, 0L).forEach(out::writeLong)
                out.write(byteArrayOf(-1, -7, 19, 33))
            }
            applyDelta(base, patch, target)
            assertArrayEquals("new!".toByteArray(), target.readBytes())
            base.writeText("bad")
            assertTrue(runCatching { applyDelta(base, patch, target) }.isFailure)
        } finally {
            folder.deleteRecursively()
        }
    }
}
