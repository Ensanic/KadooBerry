package ir.kasra.kasrang

import ir.kasra.kasrang.core.OutboundMeter
import org.junit.Assert.assertEquals
import org.junit.Test

class OutboundMeterTest {
    @Test fun countsResetOnReadAndExcludeBypassedTraffic() {
        val meter = OutboundMeter()
        meter.reset(1000)
        val first = meter.sample("direct,downlink,185;proxy,uplink,960;proxy,downlink,4096;dns-out,uplink,30;", 3000)
        assertEquals(480L, first.upBps)
        assertEquals(2048L, first.downBps)
        val next = meter.sample("proxy,downlink,50;proxy,uplink,invalid;", 3500)
        assertEquals(100L, next.downBps)
        assertEquals(4146L, next.downBytes)
        assertEquals(960L, next.upBytes)
        assertEquals(0L, meter.sample("", 4500).downBps)
        meter.reset(5000)
        assertEquals(0L, meter.sample("", 6000).downBytes)
    }
}
