package ir.kasra.kasrang.data

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.util.AtomicFile
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Persists servers + subscriptions as JSON. When encryption is on, the file is
 * AES-256-GCM encrypted with a key that never leaves the Android Keystore,
 * so server addresses/passwords are not readable as plain text.
 */
class Store(private val context: Context) {
    private val plainFile = File(context.filesDir, "servers.json")
    private val encFile = File(context.filesDir, "servers.enc")

    fun load(): Pair<List<ServerConfig>, List<Subscription>> {
        val text = when {
            encFile.exists() -> runCatching { decrypt(AtomicFile(encFile).readFully()) }.getOrNull()
            plainFile.exists() -> AtomicFile(plainFile).readFully().decodeToString()
            else -> null
        } ?: return emptyList<ServerConfig>() to emptyList()
        return runCatching {
            val root = JSONObject(text)
            val servers = mutableListOf<ServerConfig>()
            val sa = root.optJSONArray("servers") ?: JSONArray()
            for (i in 0 until sa.length()) servers += ServerConfig.fromJson(sa.getJSONObject(i))
            val subs = mutableListOf<Subscription>()
            val ua = root.optJSONArray("subscriptions") ?: JSONArray()
            for (i in 0 until ua.length()) subs += Subscription.fromJson(ua.getJSONObject(i))
            servers to subs
        }.getOrDefault(emptyList<ServerConfig>() to emptyList())
    }

    fun save(servers: List<ServerConfig>, subs: List<Subscription>, encrypt: Boolean) {
        val root = JSONObject().apply {
            put("servers", JSONArray().also { a -> servers.forEach { a.put(it.toJson()) } })
            put("subscriptions", JSONArray().also { a -> subs.forEach { a.put(it.toJson()) } })
        }
        val text = root.toString()
        if (encrypt) {
            write(encFile, encrypt(text))
            if (plainFile.exists()) plainFile.delete()
        } else {
            write(plainFile, text.encodeToByteArray())
            if (encFile.exists()) encFile.delete()
        }
    }

    private fun write(file: File, bytes: ByteArray) {
        val atomic = AtomicFile(file)
        val output = atomic.startWrite()
        try {
            output.write(bytes)
            atomic.finishWrite(output)
        } catch (error: Exception) {
            atomic.failWrite(output)
            throw error
        }
    }

    @Suppress("DEPRECATION")
    fun hardwareBacked(): Boolean? = runCatching {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        val existing = ks.getKey(ALIAS, null) as? SecretKey ?: return null
        val factory = javax.crypto.SecretKeyFactory.getInstance(existing.algorithm, "AndroidKeyStore")
        val info = factory.getKeySpec(existing, android.security.keystore.KeyInfo::class.java)
            as android.security.keystore.KeyInfo
        if (android.os.Build.VERSION.SDK_INT >= 31) {
            info.securityLevel == KeyProperties.SECURITY_LEVEL_STRONGBOX ||
                info.securityLevel == KeyProperties.SECURITY_LEVEL_TRUSTED_ENVIRONMENT
        } else info.isInsideSecureHardware
    }.getOrNull()

    private fun key(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getEntry(ALIAS, null) as? KeyStore.SecretKeyEntry)?.let { return it.secretKey }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build()
        )
        return gen.generateKey()
    }

    private fun encrypt(plain: String): ByteArray {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val iv = cipher.iv
        val body = cipher.doFinal(plain.toByteArray(Charsets.UTF_8))
        // format: base64(iv):base64(body)
        return (Base64.encodeToString(iv, Base64.NO_WRAP) + ":" +
            Base64.encodeToString(body, Base64.NO_WRAP)).toByteArray()
    }

    private fun decrypt(data: ByteArray): String {
        val parts = String(data).split(":", limit = 2)
        val iv = Base64.decode(parts[0], Base64.NO_WRAP)
        val body = Base64.decode(parts[1], Base64.NO_WRAP)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, iv))
        return String(cipher.doFinal(body), Charsets.UTF_8)
    }

    companion object { private const val ALIAS = "kasrang_servers_key" }
}
