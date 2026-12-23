package ir.kasra.kasrang

import android.Manifest
import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.Settings
import android.os.Build
import androidx.core.content.FileProvider
import androidx.lifecycle.lifecycleScope
import ir.kasra.kasrang.core.UpdateInfo
import ir.kasra.kasrang.core.downloadUpdate
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.CancellationException
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.core.view.WindowCompat
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.Language
import ir.kasra.kasrang.core.Parser
import ir.kasra.kasrang.core.Phase
import ir.kasra.kasrang.data.ServerConfig
import ir.kasra.kasrang.service.Notifications
import ir.kasra.kasrang.ui.*

class MainActivity : ComponentActivity() {
    private var shortcut by mutableStateOf<String?>(null)
    private var pendingImportText by mutableStateOf<String?>(null)
    private var copiedConfig by mutableStateOf<String?>(null)
    private var importingCopied by mutableStateOf(false)
    private var requestedServerId: String? = null
    private var notificationsBlocked = false

    private lateinit var appLock: AppLock

    private var progress by mutableStateOf<ir.kasra.kasrang.core.UpdateProgress?>(null)
    private val downloading get() = progress != null
    private var pendingUpdate: UpdateInfo? = null

    private val installPermission = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) {
        val info = pendingUpdate
        pendingUpdate = null
        if (info != null && packageManager.canRequestPackageInstalls()) installUpdate(info)
        else toast("Update cancelled. You can retry from About.")
    }

    private fun installUpdate(info: UpdateInfo) {
        if (downloading || pendingUpdate != null) return
        if (!packageManager.canRequestPackageInstalls()) {
            pendingUpdate = info
            runCatching {
                installPermission.launch(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:$packageName")))
            }.onFailure {
                pendingUpdate = null
                toast("Allow installs from KadooBerry in Android settings.")
            }
            return
        }
        progress = ir.kasra.kasrang.core.UpdateProgress()
        lifecycleScope.launch {
            try {
                val file = downloadUpdate(applicationContext, info) { progress = it }
                val uri = FileProvider.getUriForFile(this@MainActivity, "$packageName.updates", file)
                startActivity(Intent(Intent.ACTION_VIEW)
                    .setDataAndType(uri, "application/vnd.android.package-archive")
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                toast("Couldn’t download or verify the update. Open the release from About.")
            } finally {
                progress = null
            }
        }
    }

    private val vpnPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) { result ->
        if (result.resultCode == RESULT_OK) {
            val app = application as KasraApp
            val server = app.state.servers.firstOrNull { it.id == requestedServerId }
            if (server != null) connect(server)
        } else {
            toast("VPN permission denied")
        }
        requestedServerId = null
    }

    private val notifPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { granted ->
        if (granted) Notifications.restoreControls(this)
        autoConnect()
    }

    private fun autoConnect() {
        val state = (application as KasraApp).state
        if (state.settings.connectAutomatically && !ConnectionController.session.active) {
            state.selected()?.let(::connect)
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        outState.putString("requestedServerId", requestedServerId)
        super.onSaveInstanceState(outState)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        appLock = AppLock(this, (application as KasraApp).state.settings)
        appLock.hidePreview()
        handleImportIntent(intent)
        requestedServerId = savedInstanceState?.getString("requestedServerId")
        setContent { KasraRoot() }
        if (savedInstanceState != null) return
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            notifPermissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        } else autoConnect()
    }

    override fun onStart() {
        super.onStart()
        AppLockState.returned()
        appLock.unlock()
    }

    override fun onStop() {
        AppLockState.left()
        super.onStop()
    }

    override fun onResume() {
        super.onResume()
        if (notificationsBlocked) Notifications.restoreControls(this)
        notificationsBlocked = !Notifications.enabled(this)
    }

    override fun onPause() {
        notificationsBlocked = !Notifications.enabled(this)
        super.onPause()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleImportIntent(intent)
    }

    private fun handleImportIntent(intent: Intent?) {
        shortcut = intent?.action?.takeIf { it.startsWith("com.kadooberry.app.open.") }?.substringAfterLast('.')
        val data = intent?.dataString
        if (!data.isNullOrBlank() && data.contains("://")) {
            pendingImportText = data
        }
    }

    // Android lets only the focused app read the clipboard.
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) checkClipboard()
    }

    /** Reads each new clip once, because Android tells the user every time an app reads it. */
    private fun checkClipboard() {
        val clipboard = getSystemService(ClipboardManager::class.java) ?: return
        val about = clipboard.primaryClipDescription ?: return
        val state = (application as KasraApp).state
        if (about.timestamp == state.settings.checkedClipMs) return
        copiedConfig = null
        state.settings.checkedClipMs = about.timestamp
        if (!about.hasMimeType("text/*") || about.extras?.getBoolean("android.content.extra.IS_SENSITIVE") == true) return
        val text = runCatching { clipboard.primaryClip?.getItemAt(0)?.text?.toString() }.getOrNull() ?: return
        lifecycleScope.launch {
            val servers = state.servers.toList()
            val fresh = withContext(Dispatchers.Default) {
                Parser.isConfigLink(text) && !state.alreadyImported(text, servers)
            }
            if (fresh) copiedConfig = text
        }
    }

    private fun importCopied() {
        val text = copiedConfig ?: return
        if (importingCopied) return
        importingCopied = true
        lifecycleScope.launch {
            try {
                val (count, error) = (application as KasraApp).state.import(text, "", "")
                if (error == null) copiedConfig = null
                toast(error ?: "Imported $count server(s)")
            } finally { importingCopied = false }
        }
    }

    fun toast(msg: String) = runOnUiThread {
        if (!(application as KasraApp).privacy) Toast.makeText(this, Language.tr(msg), Toast.LENGTH_SHORT).show()
    }

    private fun connect(server: ServerConfig) {
        val state = (application as KasraApp).state
        if (state.settings.chain.isNotEmpty() && state.settings.chain.last() != server.id) {
            toast("Turn off Chain Tunnel before switching servers.")
            return
        }
        runCatching {
            val prepare = ConnectionController.connect(this, server, state.settings.mode)
            if (prepare != null) {
                requestedServerId = server.id
                vpnPermissionLauncher.launch(prepare)
            }
        }.onFailure {
            requestedServerId = null
            toast("VPN permission is unavailable on this device.")
        }
    }

    private fun toggleConnect() {
        window.decorView.performHapticFeedback(android.view.HapticFeedbackConstants.VIRTUAL_KEY)
        val current = ConnectionController.session
        when {
            current.busy -> return
            current.phase == Phase.Paused -> ConnectionController.control(this, ConnectionController.RESUME)
            current.active -> ConnectionController.control(this, ConnectionController.DISCONNECT)
            else -> (application as KasraApp).state.selected()?.let(::connect) ?: run { pendingImportText = "" }
        }
    }

    @Composable
    private fun KasraRoot() {
        val app = application as KasraApp
        val state = app.state
        var searching by rememberSaveable { mutableStateOf(false) }
        var searchTarget by rememberSaveable { mutableStateOf<String?>(null) }
        var tab by rememberSaveable { mutableStateOf(Tab.Home) }
        var detail by rememberSaveable { mutableStateOf<Detail?>(null) }
        var showImport by rememberSaveable { mutableStateOf(false) }
        val guidePrefs = getSharedPreferences("guide", MODE_PRIVATE)
        var replay by rememberSaveable { mutableStateOf(false) }
        var guide by rememberSaveable { mutableStateOf(if (guidePrefs.getBoolean("seen", false) ||
            state.servers.isNotEmpty() || shortcut != null) -1 else 0) }
        fun guideTo(index: Int) {
            guide = index
            detail = null
            if (index < 0) guidePrefs.edit().putBoolean("seen", true).apply()
            else tab = listOf(Tab.Home, Tab.Servers, Tab.Split, Tab.Home)[index]
        }
        LaunchedEffect(shortcut) {
            val target = shortcut ?: return@LaunchedEffect
            shortcut = null
            detail = null
            showImport = target == "import"
            tab = when (target) { "servers" -> Tab.Servers; "split" -> Tab.Split; else -> Tab.Home }
        }
        LaunchedEffect(ConnectionController.session.active, state.servers.isNotEmpty()) {
            if (!replay && guide >= 0 && (ConnectionController.session.active || state.servers.isNotEmpty())) {
                guide = -1
                guidePrefs.edit().putBoolean("seen", true).apply()
            }
        }
        val screens = rememberSaveableStateHolder()
        val openImport = { showImport = true }
        val goBack = { detail = null }

        BackHandler(detail != null || tab != Tab.Home) {
            if (detail != null) goBack() else tab = Tab.Home
        }
        KasraTheme(state.settings.theme) {
            val dark = LocalPalette.current.dark
            LaunchedEffect(dark) {
                val controller = WindowCompat.getInsetsController(window, window.decorView)
                controller.isAppearanceLightStatusBars = !dark
                controller.isAppearanceLightNavigationBars = !dark
            }
            CompositionLocalProvider(
                LocalLayoutDirection provides if (Language.persian) LayoutDirection.Rtl else LayoutDirection.Ltr
            ) {
                Box(Modifier.fillMaxSize().background(LocalPalette.current.background), contentAlignment = Alignment.TopCenter) {
                    Column(
                        Modifier.safeDrawingPadding().imePadding().widthIn(max = if (tab == Tab.Home) 720.dp else 920.dp).fillMaxSize(),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        if (appLock.locked) {
                            LockScreen(appLock::unlock)
                            return@Column
                        }
                        WatchBackup(state)
                        if (app.privacy) {
                            PrivateDashboard(state, ::toggleConnect) { app.changePrivacy(false) }
                            return@Column
                        }
                        if (showImport || pendingImportText != null) {
                            ImportScreen(
                                state = state, initialText = pendingImportText.orEmpty(),
                                onDismiss = { showImport = false; pendingImportText = null },
                                onMessage = ::toast,
                            )
                            return@Column
                        }
                        if (ir.kasra.kasrang.service.Peer.watch(this@MainActivity)) {
                            WatchDashboard(state, ::toggleConnect, ::connect, ::toast, openImport)
                            return@Column
                        }
                        if (searching) SearchEverywhere(state, { searching = false }) { target, query ->
                            searching = false
                            searchTarget = query
                            when (target) {
                                "Activity" -> detail = Detail.Log
                                "About" -> detail = Detail.About
                                "Import" -> openImport()
                                else -> { detail = null; tab = Tab.valueOf(target) }
                            }
                        }
                        UpdateNotice(this@MainActivity, state.settings.ultraLowUsage || ir.kasra.kasrang.core.LocalDiagnostics.savingData, progress, ::installUpdate)
                        if (guide >= 0 && detail == null) QuickGuide(guide, ::guideTo)
                        copiedConfig?.let {
                            CopiedNotice(it, importingCopied, ::importCopied) { copiedConfig = null }
                        }
                        Box(Modifier.fillMaxWidth().weight(1f)) {
                            screens.SaveableStateProvider(detail?.name ?: tab.name) {
                                when (detail) {
                                    Detail.Log -> ActivityScreen(onMessage = ::toast, onBack = goBack)
                                    Detail.About -> AboutScreen(::toast, goBack, downloading, ::installUpdate)
                                    null -> when (tab) {
                                        Tab.Home -> HomeScreen(
                                            state, onToggleConnect = ::toggleConnect, onSearch = { searching = true },
                                            onImportClick = openImport,
                                            onServers = { tab = Tab.Servers },
                                            onLog = { detail = Detail.Log },
                                        )
                                        Tab.Servers -> ServersScreen(state, openImport, ::toast, ::connect, searchTarget) { searchTarget = null }
                                        Tab.Split -> SplitScreen(state)
                                        Tab.Tests -> TestsScreen(state, ::toast)
                                        Tab.DNS -> DnsScreen(state, ::toast)
                                        Tab.Settings -> SettingsScreen(
                                            state, onMessage = ::toast,
                                            onLog = { detail = Detail.Log },
                                            onAbout = { detail = Detail.About },
                                            onGuide = { replay = true; guideTo(0) },
                                            onAppLock = { appLock.change(it, ::toast) },
                                            confirmSettings = appLock::confirmSettings,
                                            searchTarget = searchTarget, consumed = { searchTarget = null },
                                        )
                                    }
                                }
                            }
                        }
                        BottomNav(selected = tab, onSelect = { detail = null; tab = it })
                    }
                }

            }
        }
    }
}

private enum class Detail { Log, About }
