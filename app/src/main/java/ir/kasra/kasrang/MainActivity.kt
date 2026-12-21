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
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.Column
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
import ir.kasra.kasrang.ui.LocalPalette
import ir.kasra.kasrang.ui.LogScreen
import ir.kasra.kasrang.ui.ServersScreen
import ir.kasra.kasrang.ui.SettingsScreen
import ir.kasra.kasrang.ui.SplitScreen
import ir.kasra.kasrang.ui.glass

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
        var tab by remember { mutableIntStateOf(0) }
        var showImport by remember { mutableStateOf(false) }

        KasraTheme(state.settings.theme, state.settings.accentIndex, state.settings.glassIntensity) {
            val p = LocalPalette.current
            androidx.compose.runtime.SideEffect {
                val controller = WindowCompat.getInsetsController(window, window.decorView)
                controller.isAppearanceLightStatusBars = !p.dark
                controller.isAppearanceLightNavigationBars = !p.dark
            }
            CompositionLocalProvider(
                LocalLayoutDirection provides LayoutDirection.Ltr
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
    val items: List<Pair<ImageVector, String>> = listOf(
        Icons.Filled.PowerSettingsNew to "Home",
        Icons.Filled.Dns to "Servers",
        Icons.Filled.SettingsInputComponent to "Split",
        Icons.Filled.Tune to "Settings",
        Icons.Filled.Terminal to "Log",
        Icons.Filled.Info to "About",
    )
    androidx.compose.foundation.layout.BoxWithConstraints(
        modifier.fillMaxWidth()
            .glass(p, RoundedCornerShape(50))
            .padding(6.dp)
    ) {
        val segW = maxWidth / items.size
        val thumbX by androidx.compose.animation.core.animateDpAsState(
            segW * selected,
            androidx.compose.animation.core.spring(
                dampingRatio = 0.82f, stiffness = 380f,
            ),
            label = "navThumb",
        )
        Box(
            Modifier.offset(x = thumbX)
                .size(width = segW, height = 56.dp)
                .glass(p, RoundedCornerShape(50), tint = p.accent)
                .background(p.accent.copy(alpha = 0.20f), RoundedCornerShape(50))
                .border(1.dp, p.accent.copy(alpha = 0.55f), RoundedCornerShape(50))
        )
        Row(Modifier.fillMaxWidth()) {
            items.forEachIndexed { i, (icon, label) ->
                val active = selected == i
                val tint by androidx.compose.animation.animateColorAsState(
                    if (active) p.accent else p.muted, label = "navTint",
                )
                Column(
                    Modifier.weight(1f).height(56.dp)
                        .clip(RoundedCornerShape(50))
                        .clickable(
                            androidx.compose.runtime.remember {
                                androidx.compose.foundation.interaction.MutableInteractionSource()
                            },
                            indication = null,
                        ) { onSelect(i) },
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = androidx.compose.foundation.layout.Arrangement.Center,
                ) {
                    Icon(icon, label, tint = tint, modifier = Modifier.size(23.dp))
                    Spacer(Modifier.size(3.dp))
                    androidx.compose.material3.Text(
                        label, color = tint, fontSize = 10.sp,
                        fontWeight = if (active) androidx.compose.ui.text.font.FontWeight.Bold
                        else androidx.compose.ui.text.font.FontWeight.Medium,
                        maxLines = 1,
                    )
                }
            }
        }
    }
}
