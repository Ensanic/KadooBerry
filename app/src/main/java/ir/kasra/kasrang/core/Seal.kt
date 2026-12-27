package ir.kasra.kasrang.core

import android.util.Base64
import ir.kasra.kasrang.BuildConfig
import org.json.JSONObject
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.PBEKeySpec
import javax.crypto.spec.SecretKeySpec

/**
 * Offline sealed `kadooberry://v1/...` config & subscription format.
 * Byte-for-byte interoperable with Desktop `windows/src/seal.rs`.
 */
object Seal {
    const val PREFIX = "kadooberry://v1/"
    private const val APP_ITERATIONS = 60_000
    private const val PASS_ITERATIONS = 150_000
    private const val MAX_PAYLOAD_BYTES = 256 * 1024
    private const val B64_FLAGS = Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP

    data class SealedContent(
        val kind: String, // "config" or "subscription"
        val provider: String,
        val name: String,
        val payload: String,
    )

    data class SealPreview(
        val mode: String, // "app" or "pass"
        val provider: String,
        val hasCreatorEnvelope: Boolean,
    )

    private fun appSealSecret(): String {
        val raw = BuildConfig.SEAL_KEY.ifBlank { "kadooberry-dev-seal-key-v1" }
        return "kb-seal-v1:$raw"
    }

    fun isSealed(input: String): Boolean = input.trim().startsWith(PREFIX)

    private fun parseEnvelope(link: String): JSONObject {
        val trimmed = link.trim()
        require(trimmed.startsWith(PREFIX)) { "Not a valid kadooberry:// link." }
        val raw = runCatching { Base64.decode(trimmed.removePrefix(PREFIX).trim(), B64_FLAGS) }
            .getOrElse { throw IllegalArgumentException("Corrupted kadooberry:// link.") }
        require(raw.size <= MAX_PAYLOAD_BYTES * 2) { "Protected link is too large." }
        val env = runCatching { JSONObject(String(raw, Charsets.UTF_8)) }
            .getOrElse { throw IllegalArgumentException("Invalid kadooberry:// envelope.") }
        val v = env.optInt("v", 0)
        val m = env.optString("m", "")
        require(v == 1 && (m == "app" || m == "pass")) { "Unsupported kadooberry:// link version." }
        return env
    }

    fun peek(link: String): SealPreview {
        val env = parseEnvelope(link)
        return SealPreview(
            mode = env.getString("m"),
            provider = env.optString("p", ""),
            hasCreatorEnvelope = env.has("cc") && !env.isNull("cc"),
        )
    }

    private fun deriveKey(secret: String, salt: ByteArray, iterations: Int): ByteArray {
        val spec = PBEKeySpec(secret.toCharArray(), salt, iterations, 256)
        return try {
            SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256").generateSecret(spec).encoded
        } finally {
            spec.clearPassword()
        }
    }

    private fun encryptBox(secret: String, iterations: Int, plain: ByteArray): Triple<String, String, String> {
        val rng = SecureRandom()
        val salt = ByteArray(16).also(rng::nextBytes)
        val nonce = ByteArray(12).also(rng::nextBytes)
        val key = deriveKey(secret, salt, iterations)
        return try {
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.ENCRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(128, nonce))
            val ct = cipher.doFinal(plain)
            Triple(
                Base64.encodeToString(salt, B64_FLAGS),
                Base64.encodeToString(nonce, B64_FLAGS),
                Base64.encodeToString(ct, B64_FLAGS),
            )
        } finally {
            key.fill(0)
        }
    }

    private fun decryptBox(secret: String, iterations: Int, saltB64: String, nonceB64: String, ctB64: String): ByteArray {
        val salt = Base64.decode(saltB64, B64_FLAGS)
        val nonce = Base64.decode(nonceB64, B64_FLAGS)
        val ct = Base64.decode(ctB64, B64_FLAGS)
        require(nonce.size == 12 && ct.size >= 16) { "Corrupted link payload." }
        val key = deriveKey(secret, salt, iterations)
        return try {
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(128, nonce))
            cipher.doFinal(ct)
        } catch (_: Exception) {
            throw IllegalArgumentException("Wrong password or invalid kadooberry:// link.")
        } finally {
            key.fill(0)
        }
    }

    fun create(
        kind: String,
        payload: String,
        name: String = "",
        provider: String = "",
        userPassword: String? = null,
        creatorPassword: String? = null,
    ): String {
        val cleanPayload = payload.trim()
        require(cleanPayload.isNotEmpty()) { "Enter a config link or subscription URL." }
        require(cleanPayload.toByteArray(Charsets.UTF_8).size <= MAX_PAYLOAD_BYTES) { "Payload is too large for a sealed link." }
        val cleanKind = if (kind == "subscription") {
            require(cleanPayload.startsWith("https://") || cleanPayload.startsWith("http://")) {
                "Subscription payload must start with https:// or http://."
            }
            "subscription"
        } else "config"
        val cleanProvider = provider.trim().take(48)
        val cleanName = name.trim().take(64)
        val plainObj = JSONObject().apply {
            put("kind", cleanKind)
            put("provider", cleanProvider)
            put("name", cleanName)
            put("payload", cleanPayload)
        }
        val plain = plainObj.toString().toByteArray(Charsets.UTF_8)
        try {
            val uPass = userPassword?.trim()?.takeIf { it.isNotEmpty() }
            val mode: String
            val secret: String
            val iterations: Int
            if (uPass != null) {
                require(uPass.length >= 4) { "User password must be at least 4 characters." }
                mode = "pass"; secret = uPass; iterations = PASS_ITERATIONS
            } else {
                mode = "app"; secret = appSealSecret(); iterations = APP_ITERATIONS
            }
            val (s, n, c) = encryptBox(secret, iterations, plain)
            val env = JSONObject().apply {
                put("v", 1)
                put("m", mode)
                if (cleanProvider.isNotEmpty()) put("p", cleanProvider)
                put("s", s)
                put("n", n)
                put("c", c)
            }
            val cPass = creatorPassword?.trim()?.takeIf { it.isNotEmpty() }
            if (cPass != null) {
                require(cPass.length >= 4) { "Creator password must be at least 4 characters." }
                val (cs, cn, cc) = encryptBox(cPass, PASS_ITERATIONS, plain)
                env.put("cs", cs); env.put("cn", cn); env.put("cc", cc)
            }
            return PREFIX + Base64.encodeToString(env.toString().toByteArray(Charsets.UTF_8), B64_FLAGS)
        } finally {
            plain.fill(0)
        }
    }

    fun open(link: String, userPassword: String? = null): SealedContent {
        val env = parseEnvelope(link)
        val mode = env.getString("m")
        val secret: String
        val iterations: Int
        if (mode == "pass") {
            val pass = userPassword?.trim()?.takeIf { it.isNotEmpty() }
                ?: throw IllegalArgumentException("PASSWORD_REQUIRED")
            secret = pass; iterations = PASS_ITERATIONS
        } else {
            secret = appSealSecret(); iterations = APP_ITERATIONS
        }
        val plain = decryptBox(secret, iterations, env.getString("s"), env.getString("n"), env.getString("c"))
        return try {
            parseContent(plain)
        } finally {
            plain.fill(0)
        }
    }

    fun inspect(link: String, creatorPassword: String): SealedContent {
        val pass = creatorPassword.trim()
        require(pass.isNotEmpty()) { "Enter the creator password." }
        val env = parseEnvelope(link)
        val plain = if (env.has("cc") && !env.isNull("cc")) {
            decryptBox(pass, PASS_ITERATIONS, env.getString("cs"), env.getString("cn"), env.getString("cc"))
        } else if (env.getString("m") == "pass") {
            decryptBox(pass, PASS_ITERATIONS, env.getString("s"), env.getString("n"), env.getString("c"))
        } else {
            throw IllegalArgumentException("This link has no creator password set.")
        }
        return try {
            parseContent(plain)
        } finally {
            plain.fill(0)
        }
    }

    private fun parseContent(plain: ByteArray): SealedContent {
        val obj = runCatching { JSONObject(String(plain, Charsets.UTF_8)) }
            .getOrElse { throw IllegalArgumentException("Corrupted sealed content.") }
        return SealedContent(
            kind = obj.optString("kind", "config"),
            provider = obj.optString("provider", ""),
            name = obj.optString("name", ""),
            payload = obj.getString("payload"),
        )
    }
}
