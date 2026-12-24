package ir.kasra.kasrang

import ir.kasra.kasrang.core.Dns
import ir.kasra.kasrang.core.IpRules
import ir.kasra.kasrang.core.XrayConfig
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.DnsServer
import ir.kasra.kasrang.data.Settings
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class IpRulesTest {
    @Test fun transfersValidatedDestinationsWithoutCredentials() {
        val app = RuntimeEnvironment.getApplication()
        val s = Settings(app)
        val example = """{"version":1,"countries":["DE"],"networks":["192.0.2.89/24"],"direct":["Docs.Example.org"],"blocked":["ads.example.org"]}"""
        val preset = ir.kasra.kasrang.core.RoutePreset.parse(example, setOf("DE"))
        s.applyPreset(preset)
        assertEquals(preset, ir.kasra.kasrang.core.RoutePreset.from(Settings(app)))
        assertTrue(preset.direct.contains("docs.example.org"))
        assertTrue(preset.networks.contains("192.0.2.0/24"))
        val config = JSONObject(XrayConfig.build(testServer("Server"), s, ConnMode.TUN))
        val rules = config.getJSONObject("routing").getJSONArray("rules")
        assertEquals("block", rules.getJSONObject(2).getString("outboundTag"))
        assertEquals("direct", rules.getJSONObject(3).getString("outboundTag"))
        assertTrue(config.getJSONArray("inbounds").getJSONObject(0).getJSONObject("sniffing").getBoolean("routeOnly"))
        for (invalid in listOf("localhost", "*.net", "0.0.0.0", "https://example.com", ".abc", "x-.net")) {
            assertNull(ir.kasra.kasrang.core.RoutePreset.domain(invalid))
        }
        assertThrows(IllegalArgumentException::class.java) {
            ir.kasra.kasrang.core.RoutePreset.parse(example, setOf("FR"))
        }
    }

    @Test fun literalsAndNetworkMasks() {
        assertEquals("192.0.2.0/24", IpRules.network("192.0.2.79/24"))
        assertEquals("192.0.2.79/32", IpRules.network("192.0.2.79"))
        assertEquals(IpRules.network("2001:db8::/32"), IpRules.network("2001:db8:1::9/32"))
        for (invalid in listOf("localhost", "1.2.3", "300.0.0.1", "127.0.0.1/33", "::/129", "1.2.3.4/0/8")) {
            assertNull(invalid, IpRules.network(invalid))
        }
    }

    @Test fun nestedOutboundsAreFlattenedOnlyForTheCore() {
        val raw = """{"protocol":"vless","settings":{"vnext":[{"address":"example.org","port":443,"users":[{"id":"test","flow":"vision"}]}]}}"""
        val proxy = XrayConfig.runtimeOutbound(raw)
        val settings = proxy.getJSONObject("settings")
        assertFalse(settings.has("vnext"))
        assertEquals(443, settings.getInt("port"))
        assertEquals("test",settings.getString("id"))
        assertEquals("vision",settings.getString("flow"))
        assertEquals(proxy.toString(), XrayConfig.runtimeOutbound(proxy.toString()).toString())
    }

    @Test fun dnsCompatibilityAndStorage() {
        val app = RuntimeEnvironment.getApplication()
        for ((address, inside) in listOf("1.1.1.1" to true, "192.168.1.1" to false, "10.202.10.202" to false,
            "100.64.0.1" to false, "100.128.0.1" to true, "fd00::53" to false, "2606:4700:4700::1111" to true)) {
            assertEquals(address, inside, Dns.vpnBlock(address, true) == null)
        }
        assertNotNull(Dns.vpnBlock("2606:4700:4700::1111", false))
        for (bad in listOf("", "dns.google", "0.0.0.0", "127.0.0.1", "224.0.0.1", "1.1.1.1/32")) assertNull(bad, Dns.address(bad))

        val s = Settings(app)
        val mine = DnsServer.of(" Mine ", "8.8.8.8", "8.8.4.4")
        s.updateDnsServers(listOf(mine))
        s.updateDns("8.8.8.8")
        assertEquals(listOf(mine), Settings(app).dnsServers)
        val servers = JSONObject(XrayConfig.build(testServer("Server"), s, ConnMode.TUN))
            .getJSONObject("dns").getJSONArray("servers")
        assertEquals("8.8.4.4", servers.getString(1))
        s.updateVpnDoh(true)
        val secure = JSONObject(XrayConfig.build(testServer("Server"), s, ConnMode.TUN))
            .getJSONObject("dns").getJSONArray("servers")
        assertEquals(2, secure.length())
        assertEquals("https://8.8.8.8/dns-query", secure.getString(0))
        assertEquals("https://8.8.4.4/dns-query", secure.getString(1))
        s.updateVpnDoh(false)
        val only = JSONObject(Dns.config(mine))
        assertEquals("8.8.4.4", only.getJSONArray("outbounds").getJSONObject(2)
            .getJSONObject("settings").getString("rewriteAddress"))

        val reply = Dns.query(7).also { it[2] = 0x81.toByte(); it[7] = 1 }
        assertTrue(Dns.answered(7, reply))
        assertFalse(Dns.answered(8, reply))
        assertFalse(Dns.answered(7, Dns.query(7)))
    }

    @Test fun catalogAndDirectRulesAreLocalAndPersistent() {
        val app = RuntimeEnvironment.getApplication()
        val countries = IpRules.countries(app.assets)
        assertEquals(250, countries.size)
        assertEquals(56159, countries.single { it.code == "DE" }.prefixes)
        val version = app.assets.open("geoip.version").bufferedReader().use { it.readText().trim() }
        val digest = java.security.MessageDigest.getInstance("SHA-256")
        var size = 0L
        app.assets.open("geoip.dat").use { input ->
            val buffer = ByteArray(65536)
            while (true) {
                val n = input.read(buffer)
                if (n < 0) break
                digest.update(buffer, 0, n)
                size += n
            }
        }
        assertEquals(version.substringAfter(' '), digest.digest().joinToString("") { "%02x".format(it) })
        assertEquals(version.substringBefore(' ').toLong(), size)
        val settings = Settings(app)
        settings.updateDirectCountries(setOf("DE"))
        settings.updateDirectNetworks(setOf("192.0.2.0/24", "2001:db8::/32"))
        for (mode in ConnMode.entries) {
            val config = JSONObject(XrayConfig.build(testServer("Offline"), Settings(app), mode))
            val routing = config.getJSONObject("routing")
            assertEquals("IPOnDemand", routing.getString("domainStrategy"))
            val values = routing.getJSONArray("rules")
            val rules = List(values.length()) { values.getJSONObject(it) }
            val index = rules.indexOfFirst { it.optJSONArray("ip")?.toString()?.contains("geoip:de") == true }
            assertTrue(index >= 0)
            assertEquals("direct", rules[index].getString("outboundTag"))
            assertTrue(rules[index].getJSONArray("ip").toString().contains("192.0.2.0"))
            assertTrue(rules[index].getJSONArray("ip").toString().contains("2001:db8"))
            assertTrue(index < rules.indexOfFirst { it.optInt("port") == 443 })
            assertEquals("proxy", rules.last().getString("outboundTag"))
        }
        val test = XrayConfig.build(testServer("Offline"), settings, ConnMode.TUN, forPing = true)
        assertFalse(test.contains("geoip:de"))
    }

    @Test fun proxyListenersArePrivateByDefaultAndLanIsOptInPerMode() {
        val app = RuntimeEnvironment.getApplication()
        val settings = Settings(app)
        assertNull(settings.proxyAddress(ConnMode.TUN))
        assertEquals("127.0.0.1", settings.proxyAddress(ConnMode.LOCAL_PROXY))
        val flags = listOf(false, true)
        for (tun in flags) for (shareTun in flags) for (shareLocal in flags) {
            settings.updateProxyAccess(tun, shareTun, shareLocal)
            assertEquals(tun && shareTun, Settings(app).tunLan)
            for (mode in ConnMode.entries) {
                val config = JSONObject(XrayConfig.build(testServer("Home"), settings, mode))
                val inbounds = config.getJSONArray("inbounds")
                val byTag = (0 until inbounds.length()).associate {
                    val obj = inbounds.getJSONObject(it)
                    obj.getString("tag") to obj
                }
                if (mode == ConnMode.TUN) {
                    val tunSettings = requireNotNull(byTag["tun"]).getJSONObject("settings")
                    assertEquals("kasrang0", tunSettings.getString("name"))
                    assertFalse(tunSettings.has("autoSystemRoutingTable"))
                    assertFalse(tunSettings.has("gateway"))
                    assertFalse(tunSettings.has("dns"))
                } else {
                    assertNull(byTag["tun"])
                }
                if (mode == ConnMode.TUN && !tun) {
                    assertEquals(setOf("tun"), byTag.keys)
                    continue
                }
                val shared = if (mode == ConnMode.TUN) shareTun else shareLocal
                val address = if (shared) "0.0.0.0" else "127.0.0.1"
                val socks = requireNotNull(byTag["socks-in"])
                val http = requireNotNull(byTag["http-in"])
                assertEquals(address, socks.getString("listen"))
                assertEquals(settings.proxyPort, socks.getInt("port"))
                assertEquals(address, http.getString("listen"))
                assertEquals(settings.proxyPort + 1, http.getInt("port"))
            }
        }
        val pingConfig = JSONObject(XrayConfig.build(testServer("Home"), settings, ConnMode.TUN, forPing = true))
        val pingInbound = pingConfig.getJSONArray("inbounds").getJSONObject(0)
        assertEquals("127.0.0.1", pingInbound.getString("listen"))
    }

    @Test fun sectionTogglesAndSeparateAppLists() {
        val app = RuntimeEnvironment.getApplication()
        val s = Settings(app)
        s.updateDirectCountries(setOf("DE"))
        s.updateDirectNetworks(setOf("192.0.2.0/24"))
        s.applyPreset(ir.kasra.kasrang.core.RoutePreset(setOf("DE"), setOf("192.0.2.0/24"), setOf("example.com"), setOf("ads.example.com")))
        s.updateIpRulesEnabled(false)
        s.updateDomainRulesEnabled(false)
        val cfg = XrayConfig.build(testServer("Home"), s, ConnMode.TUN)
        assertFalse(cfg.contains("geoip:de"))
        assertFalse(cfg.contains("192.0.2.0/24"))
        assertFalse(cfg.contains("domain:example.com"))
        assertFalse(cfg.contains("domain:ads.example.com"))
        s.updateBypassApps(setOf("com.bypass.app"))
        s.updateOnlyApps(setOf("com.only.app"))
        assertEquals(setOf("com.bypass.app"), s.bypassApps)
        assertEquals(setOf("com.only.app"), s.onlyApps)
        s.updateSplitMode(ir.kasra.kasrang.data.SplitMode.SKIP_LISTED)
        assertEquals(setOf("com.bypass.app"), s.splitApps)
        s.updateSplitMode(ir.kasra.kasrang.data.SplitMode.ONLY_LISTED)
        assertEquals(setOf("com.only.app"), s.splitApps)
    }

    @Test fun ultraLowUsageAdBlockAndServerTools() {
        val app = RuntimeEnvironment.getApplication()
        val s = Settings(app)
        val srv = testServer("Alpha").copy(
            outboundJson = """{"protocol":"socks","settings":{"servers":[{"address":"example.invalid","port":1080}]}}""",
        )

        // Ad blocking adds geosite:category-ads-all when enabled
        s.updateBlockAds(true)
        val adCfg = XrayConfig.build(srv, s, ConnMode.TUN)
        assertTrue(adCfg.contains("geosite:category-ads-all"))
        assertTrue(adCfg.contains("\"stats\""))

        // Ultra Low Usage disables stats in Xray config and blocks traffic polling
        s.updateUltraLowUsage(true)
        val lowCfg = XrayConfig.build(srv, s, ConnMode.TUN)
        assertFalse(lowCfg.contains("\"stats\""))
        val traffic = ir.kasra.kasrang.core.CoreManager.queryTraffic(s)
        assertFalse(traffic.enabled)
        assertTrue(traffic.ultraLowUsage)

        // Server edit, duplicate, share link export, and LAN info
        val edited = ir.kasra.kasrang.core.ServerTools.editServer(
            srv,
            ir.kasra.kasrang.core.ServerEdit(
                id = srv.id, name = "Renamed", notes = "Home node",
                address = "198.51.100.10", port = 8443,
            ),
        )
        assertEquals("Renamed", edited.name)
        assertEquals("Home node", edited.notes)
        assertEquals("198.51.100.10", edited.address)
        assertEquals(8443, edited.port)
        val link = ir.kasra.kasrang.core.ServerTools.exportShareLink(edited)
        assertTrue(link.contains("198.51.100.10:8443"))
        val copy = ir.kasra.kasrang.core.ServerTools.duplicateServer(edited)
        assertNotEquals(edited.id, copy.id)
        assertTrue(copy.name.endsWith("(Copy)"))
        val lan = ir.kasra.kasrang.core.ServerTools.lanInfo(10808)
        assertEquals(10808, lan.socksPort)
        assertEquals(10809, lan.httpPort)
        assertTrue(ir.kasra.kasrang.core.ServerTools.isNewer("1.2.5", "1.2.4"))
        assertFalse(ir.kasra.kasrang.core.ServerTools.isNewer("1.2.4", "1.2.4"))
    }

    @Test fun profilesBudgetsSimulatorHealthTimelineAndPortableBackup() = kotlinx.coroutines.runBlocking {
        val app = RuntimeEnvironment.getApplication()
        val state = ir.kasra.kasrang.core.AppState(app)
        val s = state.settings
        s.updateEncryptServers(false)
        s.applyPreset(ir.kasra.kasrang.core.RoutePreset(setOf("DE"), setOf("198.51.100.0/24"), setOf("example.org"), setOf("ads.test")))

        // Route simulator
        assertEquals("block", ir.kasra.kasrang.core.RouteSimulator.simulate("sub.ads.test", s).action)
        assertEquals("direct", ir.kasra.kasrang.core.RouteSimulator.simulate("example.org", s).action)
        assertEquals("direct", ir.kasra.kasrang.core.RouteSimulator.simulate("198.51.100.5", s).action)
        assertEquals("direct", ir.kasra.kasrang.core.RouteSimulator.simulate("192.168.1.5", s).action)
        assertEquals("proxy", ir.kasra.kasrang.core.RouteSimulator.simulate("8.8.8.8", s).action)

        // Data budgets (80% warn, 100% limit)
        val budget = state.features.setBudget("srv-1", 100, true)
        assertEquals(100L * 1024L * 1024L, budget.limitBytes)
        assertEquals(ir.kasra.kasrang.core.BudgetEvent.NONE, state.features.recordBudgetDelta("srv-1", 50L * 1024L * 1024L))
        assertEquals(ir.kasra.kasrang.core.BudgetEvent.WARN_80, state.features.recordBudgetDelta("srv-1", 35L * 1024L * 1024L))
        assertEquals(ir.kasra.kasrang.core.BudgetEvent.LIMIT_100, state.features.recordBudgetDelta("srv-1", 20L * 1024L * 1024L))

        // Connection profiles
        state.applyConnectionProfile("preset-low-data")
        assertTrue(state.settings.ultraLowUsage)
        assertTrue(state.settings.blockAds)

        // Health + timeline + traffic history
        state.features.recordPing("srv-1", 40L)
        state.features.recordPing("srv-1", 60L)
        state.features.recordConnect("srv-1", true)
        val srv = testServer("Alpha").copy(
            id = "srv-1",
            outboundJson = """{"protocol":"socks","settings":{"servers":[{"address":"example.invalid","port":1080}]}}""",
        )
        state.servers.add(srv)
        val health = state.features.serverHealth(listOf(srv)).single()
        assertEquals(50L, health.avgMs)
        assertEquals(20L, health.jitterMs)
        assertEquals(100, health.successRate)
        state.features.timeline.record("connected", "srv-1", "Alpha", "ok")
        assertEquals(1, state.features.timeline.list().size)

        // Encrypted portable backup round-trip & wrong-password rejection
        state.select(srv)
        s.updateDirectCountries(setOf("DE"))
        state.features.saveProfile(ir.kasra.kasrang.core.ConnectionProfile.fromCurrent("Example", "custom", s))
        state.subscriptions.add(ir.kasra.kasrang.data.Subscription("test", "https://example.org/sub"))
        val backup = state.exportPortableBackup("pass1234")
        val invalid = ir.kasra.kasrang.core.PortableBackup.decrypt("pass1234", backup)
        invalid.getJSONObject("preferences").getJSONObject("rules").put("blockAds", "invalid")
        val malformed = ir.kasra.kasrang.core.PortableBackup.seal("pass1234", invalid)
        state.servers.clear()
        s.updateDirectCountries(setOf("JP"))
        assertTrue(runCatching { state.importPortableBackup("pass1234", malformed) }.isFailure)
        assertTrue(state.servers.isEmpty())
        assertEquals(setOf("JP"), s.directCountries)
        val fixture = java.io.File("build/test-backups/android.json")
        fixture.parentFile?.mkdirs()
        fixture.writeText(backup)
        assertTrue(backup.contains("kasrang-backup"))
        assertThrows(IllegalArgumentException::class.java) {
            ir.kasra.kasrang.core.PortableBackup.decrypt("wrongpass", backup)
        }
        state.servers.clear()
        state.features.restore(emptyList(), emptyMap())
        state.importPortableBackup("pass1234", backup)
        assertTrue(state.subscriptions.single { it.name == "test" }.refreshDue(System.currentTimeMillis(), 24))
        assertEquals(setOf("DE"), state.features.customProfiles().single().directCountries)
        assertEquals(105L * 1024 * 1024, state.features.budgets()["srv-1"]?.usedBytes)
        assertTrue(state.features.budgets().getValue("srv-1").reached100)
        System.getenv("KASRANG_WINDOWS_FIXTURE")?.let { path ->
            state.importPortableBackup("pass1234", java.io.File(path).readText())
            assertEquals("srv-1", state.selected()?.id)
            assertEquals("Windows round trip", state.features.customProfiles().single().name)
            assertEquals(setOf("DE"), state.features.customProfiles().single().directCountries)
            assertEquals(105L * 1024 * 1024, state.features.budgets()["srv-1"]?.usedBytes)
        }
        assertEquals(1, state.servers.size)
        assertEquals("Alpha", state.servers[0].name)
    }

    @Test fun updateProviderUsesTheInstalledAppId() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val authority = app.packageName + ".updates"
        assertEquals("com.kadooberry.app", app.packageName)
        @Suppress("DEPRECATION")
        val provider = requireNotNull(app.packageManager.resolveContentProvider(
            authority, android.content.pm.PackageManager.GET_META_DATA,
        ))
        assertEquals(authority, provider.authority)
        assertEquals(app.packageName, provider.packageName)
        assertFalse(provider.exported)
        assertTrue(provider.grantUriPermissions)
        assertEquals(ir.kasra.kasrang.R.xml.update_paths,
            provider.metaData.getInt("android.support.FILE_PROVIDER_PATHS"))
    }

    @Test fun scheduleAcceptsLocalClockValues() {
        val planner = ir.kasra.kasrang.core.Automation
        assertTrue(planner.valid("00:00"))
        assertTrue(planner.valid("23:59"))
        assertFalse(planner.valid("24:01"))
        assertFalse(planner.valid("03:5"))
    }

    @Test fun betaAndProgress() {
        val tools = ir.kasra.kasrang.core.ServerTools
        assertFalse(tools.isNewer("2.1.0", "3.0.0-beta.1"))
        assertTrue(tools.isNewer("3.0.0", "3.0.0-beta.1"))
        assertEquals(25, ir.kasra.kasrang.core.UpdateProgress(1, 4).percent)
        assertEquals(null, ir.kasra.kasrang.core.UpdateProgress(1, 0).percent)
    }

    @Test fun manualBetaRequiresVerifiedAssetAndNeverDowngrades() {
        val tools = ir.kasra.kasrang.core.ServerTools
        val apk = org.json.JSONObject().put("name", tools.APK).put("digest", "sha256:" + "b".repeat(64))
        fun release(n: Int) = org.json.JSONObject().put("tag_name","v3.0.0-beta.$n")
            .put("prerelease",true).put("assets",org.json.JSONArray().put(apk))
        val list = org.json.JSONArray().put(release(2)).put(release(10)).put(release(12).put("draft",true))
            .put(release(14).put("prerelease",false)).put(release(15).put("assets",org.json.JSONArray()))
        assertEquals("3.0.0-beta.10",tools.parseBetas(list, "3.0.0-beta.2").latestVersion)
        assertTrue(tools.parseBetas(list, "3.0.0-beta.2").updateAvailable)
        assertFalse(tools.parseBetas(list, "3.0.0").updateAvailable)
        assertTrue(runCatching { tools.parseRelease(release(10), "2.1.0") }.isFailure)
    }

    @Test fun updateChoosesVerifiedAbiOrUniversalAndMatchingDelta() {
        val tools = ir.kasra.kasrang.core.ServerTools
        val arm = tools.preferredApk(listOf("arm64-v8a", "armeabi-v7a"))
        assertEquals("KadooBerry-Android-arm64-v8a.apk", arm)
        assertEquals(tools.APK, tools.preferredApk(listOf("riscv64")))
        val files = org.json.JSONArray()
        fun add(name: String, digit: String) {
            files.put(org.json.JSONObject().put("name", name).put("digest", "sha256:" + digit.repeat(64)))
        }
        val release = org.json.JSONObject().put("tag_name", "v3.0.1").put("assets", files)
        fun checkAsset() = tools.parseRelease(release, "3.0.0", preferred = arm)
        add(tools.APK, "a")
        add(arm, "x")
        assertEquals(tools.APK, checkAsset().apkName)
        add(arm, "b")
        add("$arm.from-v3.0.0.kdp.gz", "c")
        val info = checkAsset()
        assertEquals(arm, info.apkName)
        assertEquals("b".repeat(64), info.apkDigest)
        assertEquals("c".repeat(64), info.deltaDigest)
        assertEquals(null, tools.parseRelease(release, "3.0.0", preferred = "KadooBerry-WearOS.apk").apkDigest)
    }

    @Test fun updateOnlyUsesStableOfficialApk() {
        val digest = "a".repeat(64)
        val root = org.json.JSONObject().put("tag_name", "v1.10.0").put("html_url", "https://example.org")
        val tools = ir.kasra.kasrang.core.ServerTools
        assertEquals(null, tools.parseRelease(root, "1.9.0").apkDigest)
        val assets = org.json.JSONArray().put(org.json.JSONObject()
            .put("name", "KadooBerry-Android.apk").put("digest", "sha256:$digest"))
        root.put("assets", assets)
        assertEquals(null, tools.parseRelease(root, "1.9.0").apkDigest)
        assets.put(org.json.JSONObject()
            .put("name", "KadooBerry-Android-Universal.apk").put("digest", "sha256:$digest"))
        val info = tools.parseRelease(root, "1.9.0")
        assertTrue(info.updateAvailable)
        assertEquals(digest, info.apkDigest)
        assertEquals("https://github.com/Kasra-Borjloo/KadooBerry/releases/tag/v1.10.0", info.releaseUrl)
        assertFalse(tools.parseRelease(root, "1.10.0").updateAvailable)
        assertTrue(runCatching { tools.parseRelease(root.put("prerelease", true), "1.0.0") }.isFailure)
    }
}
