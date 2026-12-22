package ir.kasra.kasrang.core

/**
 * Notices a server that stopped answering while the core keeps running.
 * Times are in milliseconds from any steady clock.
 */
internal class Health(now: Long, proven: Boolean = false) {
    /** The test address worked once. Until then, a failure may only mean that it is blocked. */
    var proven = proven
        private set
    private var failures = 0
    private var next = now + FIRST_CHECK
    private var up = 0L
    private var down = 0L

    /** Call with the session's total traffic. An idle phone with its screen off is left alone. */
    fun due(now: Long, up: Long, down: Long, inUse: Boolean = true): Boolean {
        val sent = up > this.up
        val received = down > this.down
        this.up = up
        this.down = down
        if (proven && received) {
            // Incoming data already shows that the server answers.
            failures = 0
            next = now + IDLE_CHECK
        } else if (proven && sent) next = minOf(next, now + SILENCE)
        if (now < next || !(inUse || sent || failures > 0)) return false
        // Keep the next one away until this result is in.
        next = now + IDLE_CHECK
        return true
    }

    /** The phone moved to another network. */
    fun checkSoon(now: Long) { next = now }

    /** Returns true when the connection has to be considered lost. */
    fun result(now: Long, ok: Boolean): Boolean {
        if (ok) {
            proven = true
            failures = 0
        } else if (proven) {
            failures++
            next = now + RETRY_CHECK
        }
        return failures >= FAILURES
    }

    companion object {
        private const val FIRST_CHECK = 5_000L
        private const val IDLE_CHECK = 60_000L
        private const val RETRY_CHECK = 4_000L
        private const val SILENCE = 10_000L
        private const val FAILURES = 3

        /** The pause before each attempt to reconnect, counted from 0. */
        fun retryDelay(attempt: Int): Long =
            listOf(1_000L, 2_000L, 5_000L, 10_000L, 20_000L, 30_000L).getOrElse(attempt) { 60_000L }
    }
}
