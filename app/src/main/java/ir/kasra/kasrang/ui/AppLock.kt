package ir.kasra.kasrang.ui

import android.app.Activity
import android.app.KeyguardManager
import android.content.Intent
import android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_WEAK
import android.hardware.biometrics.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import android.os.SystemClock
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Fingerprint
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import ir.kasra.kasrang.core.Language
import ir.kasra.kasrang.data.Settings

/** Remembers an unlock across activity restarts, but not across a new process. */
internal object AppLockState {
    var unlocked by mutableStateOf(false)
    private var leftAt = 0L

    fun left() { leftAt = SystemClock.elapsedRealtime() }

    /** Short trips, such as to a permission screen or file picker, do not lock the app. */
    fun returned() {
        if (SystemClock.elapsedRealtime() - leftAt > GRACE_MS) unlocked = false
    }

    private const val GRACE_MS = 30_000L
}

/** Asks Android to confirm the owner. Create it while the activity is being created. */
internal class AppLock(private val activity: ComponentActivity, private val settings: Settings) {
    private var onSuccess: (() -> Unit)? = null
    private var prompt: CancellationSignal? = null
    private val screenLock = activity.registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) { result ->
        val action = onSuccess
        onSuccess = null
        if (result.resultCode == Activity.RESULT_OK) action?.invoke()
    }

    private val keyguard get() = activity.getSystemService(KeyguardManager::class.java)

    /** Without a screen lock there is nothing to ask for, and the owner must not be shut out. */
    val locked get() = settings.appLock && !AppLockState.unlocked && keyguard.isDeviceSecure

    fun unlock() {
        // While the system's own screen is open, coming back must not open it again.
        if (locked && onSuccess == null) confirm("Unlock KadooBerry") { AppLockState.unlocked = true }
    }

    /** Changing the setting takes the same confirmation as opening the app. */
    fun change(enabled: Boolean, onMessage: (String) -> Unit) {
        if (!keyguard.isDeviceSecure) {
            if (enabled) onMessage("Set up a screen lock in Android settings first") else apply(false)
            return
        }
        confirm(if (enabled) "Turn on App lock" else "Turn off App lock") { apply(enabled) }
    }

    private fun apply(enabled: Boolean) {
        AppLockState.unlocked = true
        settings.updateAppLock(enabled)
        hidePreview()
    }

    /** Keep servers out of the recent apps screen. */
    fun hidePreview() {
        if (Build.VERSION.SDK_INT >= 33) activity.setRecentsScreenshotEnabled(!settings.appLock)
        if (settings.appLock) activity.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        else activity.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
    }

    fun confirmSettings(action: () -> Unit) {
        if (!keyguard.isDeviceSecure) {
            android.widget.Toast.makeText(activity, Language.tr("Set up a screen lock in Android settings first"),
                android.widget.Toast.LENGTH_SHORT).show()
            return
        }
        if (onSuccess == null) confirm("Unlock settings", action)
    }

    private fun confirm(title: String, action: () -> Unit) {
        if (Build.VERSION.SDK_INT < 30) {
            // Older versions offer the fingerprint on the screen lock itself.
            @Suppress("DEPRECATION")
            val intent: Intent = keyguard.createConfirmDeviceCredentialIntent(Language.tr(title), null) ?: return
            onSuccess = action
            screenLock.launch(intent)
            return
        }
        prompt?.cancel()
        val signal = CancellationSignal().also { prompt = it }
        BiometricPrompt.Builder(activity).setTitle(Language.tr(title))
            .setAllowedAuthenticators(BIOMETRIC_WEAK or DEVICE_CREDENTIAL)
            .build().authenticate(signal, activity.mainExecutor,
            object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) = action()
            })
    }
}

@Composable
internal fun LockScreen(onUnlock: () -> Unit) {
    val p = LocalPalette.current
    Column(
        Modifier.fillMaxSize().padding(32.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        BrandMark()
        Spacer(Modifier.height(20.dp))
        Text("KadooBerry is locked", color = p.text, style = KasraTypography.headlineMedium, textAlign = TextAlign.Center)
        Spacer(Modifier.height(8.dp))
        Text("Your VPN connection is not affected.", color = p.muted,
            style = KasraTypography.bodyMedium, textAlign = TextAlign.Center)
        Spacer(Modifier.height(24.dp))
        ActionButton("Unlock", icon = Icons.Outlined.Fingerprint, primary = true, onClick = onUnlock)
    }
}
