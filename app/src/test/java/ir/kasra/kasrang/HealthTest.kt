package ir.kasra.kasrang

import ir.kasra.kasrang.core.Health
import org.junit.Assert.*
import org.junit.Test

class HealthTest {
    @Test fun aServerCountsAsLostOnlyAfterItWorked() {
        val fresh = Health(0)
        repeat(5) { assertFalse(fresh.result(it * 1_000L, false)) }
        val health = Health(0)
        assertFalse(health.due(4_000, 0, 0))
        assertTrue(health.due(5_000, 0, 0))
        assertFalse(health.result(5_100, true))
        assertFalse(health.result(6_000, false))
        assertFalse(health.due(9_000, 0, 0))
        assertTrue(health.due(10_000, 0, 0))
        assertFalse(health.result(10_000, false))
        assertTrue(health.result(14_000, false))
    }

    @Test fun incomingDataPutsChecksOffAndUnansweredDataBringsThemForward() {
        val health = Health(0, proven = true)
        assertFalse(health.due(5_000, 10, 10))
        assertFalse(health.due(20_000, 10, 10))
        assertFalse(health.due(21_000, 20, 10))
        assertTrue(health.due(31_000, 30, 10))
    }

    @Test fun anIdlePhoneIsLeftAloneWhileItsScreenIsOff() {
        val health = Health(0, proven = true)
        assertFalse(health.due(100_000, 0, 0, inUse = false))
        assertTrue(health.due(101_000, 0, 0, inUse = true))
    }

    @Test fun pausesGrowUpToAMinute() {
        val pauses = (0..8).map(Health::retryDelay)
        assertEquals(pauses.sorted(), pauses)
        assertEquals(60_000L, pauses.last())
    }
}
