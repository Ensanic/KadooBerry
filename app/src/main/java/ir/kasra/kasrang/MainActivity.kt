package ir.kasra.kasrang

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Dns
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.PowerSettingsNew
import androidx.compose.material.icons.filled.SettingsInputComponent
import androidx.compose.material.icons.filled.Terminal
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.core.view.WindowCompat
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.CoreManager
import ir.kasra.kasrang.core.LogBus
import ir.kasra.kasrang.ui.AboutScreen
import ir.kasra.kasrang.ui.HomeScreen
import ir.kasra.kasrang.ui.ImportDialog
import ir.kasra.kasrang.ui.KasraTheme
import ir.kasra.kasrang.ui.LocalLang
import ir.kasra.kasrang.ui.LocalPalette
import ir.kasra.kasrang.ui.LogScreen
import ir.kasra.kasrang.ui.ServersScreen
import ir.kasra.kasrang.ui.SettingsScreen
import ir.kasra.kasrang.ui.SplitScreen
import ir.kasra.kasrang.ui.glass
import ir.kasra.kasrang.ui.resolveLang

class MainActivity : ComponentActivity() {
    private var pendingImportText by mutableStateOf<String?>(null)
    private var autoConnectTried = false

    private val vpnPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) { result ->
        if (result.resultCode == RESULT_OK) {
            val app = application as KasraApp
            val server = app.state.selected()
            if (server != null) {
                ConnectionController.connect(this, server, app.state.settings.mode)
            }
        } else {
            toast("VPN permission denied")
        }
    }

    private val notifPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        handleImportIntent(intent)
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            notifPermissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
        val app = application as KasraApp
        if (app.state.settings.connectAutomatically && !CoreManager.running && !autoConnectTried) {
            autoConnectTried = true
            toggleConnect()
        }
        setContent { KasraRoot() }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleImportIntent(intent)
    }

    private fun handleImportIntent(intent: Intent?) {
        val data = intent?.dataString
        if (!data.isNullOrBlank() && data.contains("://")) {
            pendingImportText = data
        }
    }

    fun toast(msg: String) = Toast.makeText(this, msg, Toast.LENGTH_SHORT).show()

    private fun toggleConnect() {
        val app = application as KasraApp
        if (CoreManager.running) {
            ConnectionController.disconnect(this)
            return
        }
        val server = app.state.selected()
        if (server == null) {
            toast("Import a server first")
            pendingImportText = ""
            return
        }
        val prepare = ConnectionController.connect(this, server, app.state.settings.mode)
        if (prepare != null) vpnPermissionLauncher.launch(prepare)
    }

    @Composable
    private fun KasraRoot() {
        val app = application as KasraApp
        val state = app.state
        val lang = resolveLang(state.settings.language)
        var tab by remember { mutableIntStateOf(0) }
        var showImport by remember { mutableStateOf(false) }

        KasraTheme(state.settings.theme, state.settings.accentIndex, state.settings.glassIntensity) {
            val p = LocalPalette.current
            CompositionLocalProvider(
                LocalLang provides lang,
                LocalLayoutDirection provides
                    if (lang == "fa") LayoutDirection.Rtl else LayoutDirection.Ltr
            ) {
                Box(Modifier.fillMaxSize()) {
                  ir.kasra.kasrang.ui.AuroraBackground()
                  Box(
                    Modifier.fillMaxSize()
                        .padding(top = 36.dp)
                  ) {
                    when (tab) {
                        0 -> HomeScreen(state,
                            onToggleConnect = { toggleConnect() },
                            onImportClick = { showImport = true })
                        1 -> ServersScreen(state,
                            onImportClick = { showImport = true },
                            onMessage = { toast(it) })
                        2 -> SplitScreen(state)
                        3 -> SettingsScreen(state, onMessage = { toast(it) })
                        4 -> LogScreen(onMessage = { toast(it) })
                        else -> AboutScreen(onMessage = { toast(it) })
                    }
                    BottomNav(
                        selected = tab,
                        onSelect = { tab = it },
                        modifier = Modifier.align(Alignment.BottomCenter)
                            .padding(horizontal = 16.dp, vertical = 18.dp)
                    )
                  }
                }
                if (showImport || pendingImportText != null) {
                    ImportDialog(
                        state = state,
                        initialText = pendingImportText ?: "",
                        onDismiss = { showImport = false; pendingImportText = null },
                        onMessage = { toast(it) }
                    )
                }
            }
        }
    }
}

@Composable
private fun BottomNav(selected: Int, onSelect: (Int) -> Unit, modifier: Modifier = Modifier) {
    val p = LocalPalette.current
    val icons: List<ImageVector> = listOf(
        Icons.Filled.PowerSettingsNew,
        Icons.Filled.Dns,
        Icons.Filled.SettingsInputComponent,
        Icons.Filled.Tune,
        Icons.Filled.Terminal,
        Icons.Filled.Info,
    )
    Row(
        modifier.fillMaxWidth()
            .glass(p, RoundedCornerShape(50))
            .padding(horizontal = 10.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        icons.forEachIndexed { i, icon ->
            Box(
                Modifier.weight(1f),
                contentAlignment = Alignment.Center
            ) {
                Box(
                    Modifier.size(54.dp).clip(CircleShape)
                        .background(
                            if (selected == i) p.accent.copy(alpha = 0.22f)
                            else androidx.compose.ui.graphics.Color.Transparent
                        )
                        .clickable { onSelect(i) },
                    contentAlignment = Alignment.Center
                ) {
                    Icon(
                        icon, null,
                        tint = if (selected == i) p.accent else p.muted,
                        modifier = Modifier.size(27.dp)
                    )
                }
            }
            if (i < icons.lastIndex) Spacer(Modifier.size(2.dp))
        }
    }
}
