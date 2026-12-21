package ir.kasra.kasrang.core

import android.content.res.AssetManager
import org.json.JSONArray
import java.net.InetAddress

data class Country(val code: String, val name: String, val prefixes: Int)

object IpRules {
    fun countries(assets: AssetManager): List<Country> {
        val records = assets.open("countries.json").bufferedReader().use { JSONArray(it.readText()) }
        return List(records.length()) { index ->
            val entry = records.getJSONObject(index)
            Country(entry.getString("code"), entry.getString("name"), entry.getInt("prefixes"))
        }
    }

    /** Parse literals only. Never resolve a user-entered hostname during validation. */
    fun network(input: String): String? {
        val text = input.trim()
        val address = text.substringBefore('/')
        if (':' in address) {
            if (address.length !in 2..39 || address.any { it !in "0123456789abcdefABCDEF:" }) return null
        } else {
            val parts = address.split('.')
            if (parts.size != 4 || parts.any {
                it.length !in 1..3 || it.any { c -> c !in '0'..'9' } ||
                    it.toInt() !in 0..255 || it.toInt().toString() != it
            }) return null
        }
        val bytes = runCatching { InetAddress.getByName(address).address }.getOrNull() ?: return null
        if (':' in address && bytes.size != 16) return null
        val bits = bytes.size * 8
        val suffix = text.substringAfter('/', bits.toString())
        if (suffix.any { it !in '0'..'9' }) return null
        val prefix = suffix.toIntOrNull()?.takeIf { it in 0..bits } ?: return null
        for (i in bytes.indices) {
            val kept = (prefix - i * 8).coerceIn(0, 8)
            bytes[i] = (bytes[i].toInt() and (255 shl (8 - kept))).toByte()
        }
        return "${InetAddress.getByAddress(bytes).hostAddress}/$prefix"
    }
}
