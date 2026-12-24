package ir.kasra.kasrang.core

import android.content.Context
import ir.kasra.kasrang.data.ServerConfig
import org.json.JSONObject
import java.io.Closeable
import java.io.File
import java.io.IOException
import java.util.concurrent.TimeUnit

// The executable is installed by PackageManager. Its stdin stays open until teardown.
internal class Tuic private constructor(private val process:Process,val server:ServerConfig,val port:Int):Closeable {
    val alive get() = process.isAlive
    override fun close() {
        runCatching { process.outputStream.close() }
        runCatching { process.inputStream.close() }
        if (process.isAlive) {
            runCatching { process.waitFor(150, TimeUnit.MILLISECONDS) }
            if (process.isAlive) process.destroyForcibly()
        }
    }

    companion object {
        fun matches(server:ServerConfig) = server.protocol.equals("TUIC",true) ||
            runCatching { JSONObject(server.outboundJson).optString("protocol")=="tuic" }.getOrDefault(false)

        fun open(context:Context, server:ServerConfig):Tuic? {
            if (!matches(server)) return null
            val options = JSONObject(server.outboundJson).getJSONObject("settings").put("doqPort",0)
            return launch(context,server,options,false)
        }

        fun dns(context:Context,server:ServerConfig,forward:Int):Tuic =
            launch(context,server,JSONObject().put("doqPort",forward),true)

        private fun launch(context:Context,server:ServerConfig,options:JSONObject,dns:Boolean):Tuic {
            val binary = File(context.applicationInfo.nativeLibraryDir,"libkbtransport.so")
            var process: Process? = null
            try {
                process = ProcessBuilder(binary.absolutePath).redirectError(File("/dev/null")).start()
                val payload=(options.toString()+"\n").toByteArray()
                check(payload.size<65536)
                process.outputStream.apply { write(payload); flush() }
                val deadline = System.nanoTime()+TimeUnit.SECONDS.toNanos(10)
                val input=process.inputStream
                val line=StringBuilder()
                while (true) {
                    check(process.isAlive && System.nanoTime()<deadline && line.length<80)
                    if(input.available()==0){Thread.sleep(15);continue}
                    val byte=input.read()
                    if(byte==10)break
                    check(byte>=32)
                    line.append(byte.toChar())
                }
                val parts=line.toString().split(' ')
                val port=parts.first().toInt()
                check(port in 1..65535 && parts.size==2)
                if (dns) {
                    check(parts[1]=="dns")
                    return Tuic(process,server,port)
                }
                check(parts[1].matches(Regex("[a-f0-9]{64}")))
                val local=JSONObject().put("protocol","socks").put("settings",JSONObject()
                    .put("address","127.0.0.1").put("port",port).put("user","kb").put("pass",parts[1]))
                return Tuic(process,server.copy(outboundJson=local.toString()),port)
            } catch(_:Exception) {
                process?.destroyForcibly()
                throw IOException(if(dns) "DNS over QUIC unavailable." else "TUIC transport unavailable.")
            }
        }
    }
}
