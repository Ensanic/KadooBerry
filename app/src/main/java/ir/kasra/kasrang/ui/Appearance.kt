package ir.kasra.kasrang.ui

import android.content.Context
import android.os.Build
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import org.json.JSONObject

internal class Appearance(context: Context) {
    private val prefs = context.getSharedPreferences("appearance",0)
    val tokens = context.assets.open("i18n/tokens.json").bufferedReader().use { JSONObject(it.readText()) }
    val accents = tokens.getJSONObject("accents")
    var accent by mutableStateOf(prefs.getString("accent","Berry") ?: "Berry")
        private set
    var hue by mutableIntStateOf(prefs.getInt("hue",260))
        private set
    var scale by mutableIntStateOf(prefs.getInt("scale",100))
        private set
    var logo by mutableIntStateOf(prefs.getInt("logo",0).coerceIn(0,2))
        private set
    fun changeLogo(index: Int) {
        logo = index
        prefs.edit().putInt("logo", index).apply()
    }
    var simple by mutableStateOf(prefs.getBoolean("simple",false))
        private set
    fun save(color:String = accent, angle:Int = hue, size:Int = scale, basic:Boolean = simple) {
        accent = color
        hue = angle
        scale = size
        simple = basic
        prefs.edit().putString("accent",color).putInt("hue",angle).putInt("scale",size).putBoolean("simple",basic).apply()
    }
    @Composable fun ink(dark:Boolean): Color {
        if (accent == "Material You" && Build.VERSION.SDK_INT >= 31) {
            val c=LocalContext.current
            return if (dark) androidx.compose.material3.dynamicDarkColorScheme(c).primary
                else androidx.compose.material3.dynamicLightColorScheme(c).primary
        }
        if (accent=="Custom") return Color.hsl(hue.toFloat(),.65f,if (dark) .78f else .30f)
        val pair=accents.optJSONArray(accent) ?: accents.getJSONArray("Berry")
        return Color(android.graphics.Color.parseColor(pair.getString(if(dark) 1 else 0)))
    }
}
internal val LocalAppearance = staticCompositionLocalOf<Appearance> { error("Missing appearance") }

@Composable internal fun StyleOptions() {
    val style=LocalAppearance.current
    var dialog by remember { mutableStateOf(false) }
    Spacer(Modifier.height(8.dp))
    Box(Modifier.padding(horizontal = 4.dp)) { LinkRow("Color & text size", showDivider = false) {dialog=true} }
    if (dialog) ToolDialog("Color & text size", {dialog=false}) {
        val choices = style.accents.keys().asSequence().toList() + listOfNotNull("Custom",
            if (Build.VERSION.SDK_INT >= 31) "Material You" else null)
        LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            items(choices) { name -> Chip(name, style.accent==name) { style.save(name) } }
        }
        if (style.accent=="Custom") {
            var hue by remember { mutableFloatStateOf(style.hue.toFloat()) }
            androidx.compose.material3.Slider(hue, { hue=it }, valueRange=0f..359f,
                onValueChangeFinished = { style.save(angle=hue.toInt()) })
        }
        Hint("Text size")
        val values=style.tokens.getJSONArray("textScale")
        val sizes=List(values.length()){values.getInt(it)}
        SegmentedControl(sizes.map{"$it%"},sizes.indexOf(style.scale).coerceAtLeast(0)) {style.save(size=sizes[it])}
        val context = LocalContext.current
        var launcher by remember { mutableIntStateOf(currentLauncher(context)) }
        Hint("Launcher icon")
        SegmentedControl(listOf("Automatic", "K", "ک"), launcher) { index ->
            runCatching { switchLauncher(context, index) }
                .onFailure { android.widget.Toast.makeText(context, ir.kasra.kasrang.core.Language.tr("Device unavailable"), android.widget.Toast.LENGTH_SHORT).show() }
            launcher = currentLauncher(context)
        }
        Hint("In-app logo")
        SegmentedControl(listOf("Automatic", "K", "ک"),style.logo) { style.changeLogo(it) }
        ToggleRow("Simple mode","Keep Home, Servers and Settings in navigation.",style.simple) { style.save(basic=it) }
        ActionButton("Reset to default") {
            if (launcher != 0) runCatching { switchLauncher(context, 0) }
            launcher = currentLauncher(context)
            style.changeLogo(0)
            style.save("Berry",260,100,false)
        }
    }
}

private fun launcherComponents(context: Context) = listOf("Automatic", "Latin", "Persian").map {
    android.content.ComponentName(context, "ir.kasra.kasrang.Launcher$it")
}

private fun currentLauncher(context: Context): Int {
    val pm = context.packageManager
    return launcherComponents(context).indexOfFirst {
        pm.getComponentEnabledSetting(it) == android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_ENABLED
    }.coerceAtLeast(0)
}

private fun switchLauncher(context: Context, index: Int) {
    val pm = context.packageManager
    val components = launcherComponents(context)
    // Keep an entry point available even if a vendor launcher takes time to refresh.
    pm.setComponentEnabledSetting(components[index], android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_ENABLED,
        android.content.pm.PackageManager.DONT_KILL_APP)
    components.forEachIndexed { i, component ->
        if (index != i) pm.setComponentEnabledSetting(component, android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_DISABLED,
            android.content.pm.PackageManager.DONT_KILL_APP)
    }
}
