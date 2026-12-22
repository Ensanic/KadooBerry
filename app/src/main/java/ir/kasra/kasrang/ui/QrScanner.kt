package ir.kasra.kasrang.ui

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.Settings
import android.util.Size
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.view.CameraController
import androidx.camera.view.LifecycleCameraController
import androidx.camera.view.PreviewView
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.FlashOff
import androidx.compose.material.icons.rounded.FlashOn
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size as CanvasSize
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import ir.kasra.kasrang.core.QrCodes
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/** Scans a configuration QR code with the camera or from a saved picture. */
@Composable
fun QrScanner(onClose: () -> Unit, onCode: (String) -> Unit) {
    val p = LocalPalette.current
    val context = LocalContext.current
    val activity = context as? Activity
    val scope = rememberCoroutineScope()
    fun granted() = ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) ==
        PackageManager.PERMISSION_GRANTED
    val hasCamera = remember { context.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY) }
    var allowed by remember { mutableStateOf(granted()) }
    var problem by remember { mutableStateOf<String?>(null) }

    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allowed = it }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { image: Uri? ->
        if (image != null) scope.launch {
            val code = withContext(Dispatchers.Default) { runCatching { QrCodes.decode(context, image) }.getOrNull() }
            if (code != null) onCode(code) else problem = "No QR code found in that picture"
        }
    }
    LaunchedEffect(Unit) { if (hasCamera && !allowed) permission.launch(Manifest.permission.CAMERA) }
    // The permission can also change in Android settings.
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { allowed = granted() }
    BackHandler(onBack = onClose)

    Column(Modifier.fillMaxSize().padding(22.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Scan QR code", Modifier.weight(1f), color = p.text, style = KasraTypography.headlineMedium)
            ToolbarButton(Icons.Rounded.Close, "Close", onClick = onClose)
        }
        Spacer(Modifier.height(14.dp))
        Box(
            Modifier.fillMaxWidth().weight(1f).clip(RoundedCornerShape(24.dp)).background(p.fieldFill),
            contentAlignment = Alignment.Center,
        ) {
            if (hasCamera && allowed) CameraView(onCode) { problem = it }
            else Column(Modifier.padding(28.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Icon(Icons.Rounded.QrCodeScanner, null, tint = p.accent, modifier = Modifier.size(52.dp))
                Spacer(Modifier.height(16.dp))
                Text(
                    if (hasCamera) "Allow the camera to scan a code. Pictures stay on this phone."
                    else "This device has no camera. Choose a picture of the code instead.",
                    color = p.muted, style = KasraTypography.bodyMedium, textAlign = TextAlign.Center,
                )
                if (hasCamera) {
                    Spacer(Modifier.height(18.dp))
                    ActionButton("Allow camera", primary = true) {
                        // After a second refusal Android no longer shows its prompt.
                        if (activity?.shouldShowRequestPermissionRationale(Manifest.permission.CAMERA) == true)
                            permission.launch(Manifest.permission.CAMERA)
                        else runCatching {
                            context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                                Uri.fromParts("package", context.packageName, null)))
                        }
                    }
                }
            }
        }
        Spacer(Modifier.height(14.dp))
        Text(problem ?: if (hasCamera && allowed) "Point the camera at a server or subscription code." else "",
            Modifier.fillMaxWidth(), color = if (problem == null) p.muted else p.danger,
            style = KasraTypography.bodyMedium, textAlign = TextAlign.Center)
        Spacer(Modifier.height(14.dp))
        ActionButton("Choose a picture", Modifier.fillMaxWidth(), Icons.Rounded.Image) {
            problem = null
            picker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
        }
    }
}

@Composable
private fun CameraView(onCode: (String) -> Unit, onProblem: (String) -> Unit) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val report by rememberUpdatedState(onCode)
    var torch by remember { mutableStateOf(false) }
    var flash by remember { mutableStateOf(false) }
    val controller = remember { LifecycleCameraController(context) }
    DisposableEffect(owner) {
        val worker = Executors.newSingleThreadExecutor()
        val main = ContextCompat.getMainExecutor(context)
        val found = AtomicBoolean()
        val packages = context.packageManager
        runCatching {
            controller.cameraSelector = if (packages.hasSystemFeature(PackageManager.FEATURE_CAMERA))
                CameraSelector.DEFAULT_BACK_CAMERA else CameraSelector.DEFAULT_FRONT_CAMERA
            controller.setEnabledUseCases(CameraController.IMAGE_ANALYSIS)
            // Long links make dense codes, which the default 640 x 480 frames cannot resolve.
            controller.imageAnalysisResolutionSelector = ResolutionSelector.Builder().setResolutionStrategy(
                ResolutionStrategy(Size(1280, 720), ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER)
            ).build()
            controller.imageAnalysisBackpressureStrategy = ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST
            controller.setImageAnalysisAnalyzer(worker) { frame ->
                val code = frame.use(::read)
                if (code != null && found.compareAndSet(false, true)) main.execute { report(code) }
            }
            controller.bindToLifecycle(owner)
            controller.initializationFuture.addListener({
                flash = runCatching { controller.cameraInfo?.hasFlashUnit() }.getOrNull() == true
            }, main)
        }.onFailure { onProblem("The camera could not start. Choose a picture instead.") }
        onDispose {
            found.set(true)
            controller.clearImageAnalysisAnalyzer()
            controller.unbind()
            worker.shutdown()
        }
    }
    Box(Modifier.fillMaxSize()) {
        AndroidView(modifier = Modifier.fillMaxSize(), factory = {
            PreviewView(it).apply {
                // A texture, unlike a surface, respects the rounded corners.
                implementationMode = PreviewView.ImplementationMode.COMPATIBLE
                scaleType = PreviewView.ScaleType.FILL_CENTER
                this.controller = controller
            }
        })
        Canvas(Modifier.fillMaxSize()) {
            val side = size.minDimension * .72f
            val start = Offset((size.width - side) / 2, (size.height - side) / 2)
            val radius = CornerRadius(24.dp.toPx())
            val window = RoundRect(Rect(start, CanvasSize(side, side)), radius)
            drawPath(Path().apply {
                fillType = PathFillType.EvenOdd
                addRect(Rect(Offset.Zero, size))
                addRoundRect(window)
            }, Color.Black.copy(alpha = .45f))
            drawRoundRect(Color.White, start, CanvasSize(side, side), radius, Stroke(3.dp.toPx()))
        }
        if (flash) Box(Modifier.align(Alignment.BottomCenter).padding(16.dp)
            .background(Color.Black.copy(alpha = .5f), RoundedCornerShape(50))) {
            ToolbarButton(if (torch) Icons.Rounded.FlashOff else Icons.Rounded.FlashOn,
                if (torch) "Turn off the light" else "Turn on the light", Color.White) {
                torch = !torch
                controller.enableTorch(torch)
            }
        }
    }
}

private fun read(frame: ImageProxy): String? {
    val plane = frame.planes[0]
    val luma = ByteArray(plane.rowStride * frame.height)
    // The last row may end before its padding.
    plane.buffer.get(luma, 0, minOf(luma.size, plane.buffer.remaining()))
    return QrCodes.decode(luma, plane.rowStride, frame.width, frame.height)
}
