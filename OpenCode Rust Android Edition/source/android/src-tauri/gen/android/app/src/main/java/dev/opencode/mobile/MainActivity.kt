package dev.opencode.mobile

import android.net.Uri
import android.os.Bundle
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.view.WindowManager
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.Keep
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.documentfile.provider.DocumentFile
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.security.KeyStore
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import org.json.JSONObject

class MainActivity : TauriActivity() {
    private var pending: CompletableFuture<Uri?>? = null
    private val folders = registerForActivityResult(ActivityResultContracts.OpenDocumentTree()) {
        pending?.complete(it)
        pending = null
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        bootStage("native")
        super.onCreate(savedInstanceState)
        if (bootPrefs.getString("stage", "") == "native") bootStage("window")
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        val root = findViewById<android.view.View>(android.R.id.content)
        ViewCompat.setOnApplyWindowInsetsListener(root) { v, insets ->
            val pad = insets.getInsets(WindowInsetsCompat.Type.systemBars() or
                WindowInsetsCompat.Type.ime() or WindowInsetsCompat.Type.displayCutout())
            v.setPadding(pad.left, pad.top, pad.right, pad.bottom)
            WindowInsetsCompat.CONSUMED
        }
        ViewCompat.requestApplyInsets(root)
    }

    override fun onWebViewCreate(webView: android.webkit.WebView) {
        super.onWebViewCreate(webView)
        bootStage("webview")
        if (bootPrefs.getBoolean("software", false)) {
            webView.setLayerType(android.view.View.LAYER_TYPE_SOFTWARE, null)
        }
        awaitWorkspace(webView, 0)
    }

    // Observe a fixed list of launch states. Never send page contents to Android logs.
    private fun awaitWorkspace(view: android.webkit.WebView, attempt: Int) {
        view.postDelayed({
            if (isFinishing || isDestroyed) return@postDelayed
            view.evaluateJavascript(
                "document.documentElement && document.documentElement.getAttribute('data-boot')"
            ) { state ->
                if (isFinishing || isDestroyed) return@evaluateJavascript
                when (state?.trim('"')) {
                    "ready" -> {
                        bootStage(null)
                        return@evaluateJavascript
                    }
                    "storage" -> bootStage("storage")
                    "ipc" -> bootStage("ipc")
                }
                if (attempt < 18) {
                    awaitWorkspace(view, attempt + 1)
                } else {
                    val stage = bootPrefs.getString("stage", "webview") ?: "webview"
                    showBootIssue(stage) { awaitWorkspace(view, 0) }
                }
            }
        }, if (attempt == 0) 700L else 1500L)
    }

    // Called only from a Rust worker attached to the VM. Never exposed to JavaScript.
    @Keep
    fun nativeRequest(operation: String, raw: String): String {
        val args = JSONObject(raw)
        return when (operation) {
            "store", "load" -> secret(args.getString("slot"), args.optString("value"), operation == "store")
            "certificates" -> {
                val roots = KeyStore.getInstance("AndroidCAStore").apply { load(null) }
                val file = File(cacheDir, "git-roots.pem")
                file.bufferedWriter().use { out ->
                    for (alias in roots.aliases()) {
                        val cert = roots.getCertificate(alias) ?: continue
                        out.write("-----BEGIN CERTIFICATE-----\n")
                        out.write(Base64.encodeToString(cert.encoded, Base64.DEFAULT))
                        out.write("-----END CERTIFICATE-----\n")
                    }
                }
                file.path
            }
            "import", "export" -> {
                val result = CompletableFuture<Uri?>()
                runOnUiThread {
                    if (pending != null) result.complete(null) else {
                        pending = result
                        folders.launch(null)
                    }
                }
                val uri = result.get(5, TimeUnit.MINUTES) ?: return "cancel"
                val tree = requireNotNull(DocumentFile.fromTreeUri(this, uri))
                val root = File(args.getString("path"))
                val transfer = Transfer()
                if (operation == "import") transfer.unpack(tree, root, 0)
                else {
                    require(tree.findFile(root.name) == null)
                    transfer.pack(root, requireNotNull(tree.createDirectory(root.name)), 0)
                }
                "ok"
            }
            else -> error("Unknown request")
        }
    }

    @Synchronized
    private fun secret(slot: String, value: String, save: Boolean): String {
        val prefs = getSharedPreferences("credentials", MODE_PRIVATE)
        val alias = "opencode-mobile-v1"
        val keys = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        val key = keys.getKey(alias, null) as? SecretKey ?: KeyGenerator
            .getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
                init(KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or
                    KeyProperties.PURPOSE_DECRYPT).setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).setKeySize(256).build())
            }.generateKey()
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        if (save) {
            cipher.init(Cipher.ENCRYPT_MODE, key)
            cipher.updateAAD(slot.toByteArray())
            val data = cipher.iv + cipher.doFinal(value.toByteArray())
            check(prefs.edit().putString(slot, Base64.encodeToString(data, Base64.NO_WRAP)).commit())
            return "ok"
        }
        val data = Base64.decode(prefs.getString(slot, null) ?: return "{}", Base64.NO_WRAP)
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, data, 0, 12))
        cipher.updateAAD(slot.toByteArray())
        return String(cipher.doFinal(data, 12, data.size - 12), Charsets.UTF_8)
    }

    private inner class Transfer {
        var remaining = 128L * 1024 * 1024
        var entries = 12000

        fun copy(input: InputStream, output: OutputStream) {
            val buffer = ByteArray(32768)
            while (true) {
                val count = input.read(buffer)
                if (count < 0) return
                remaining -= count
                require(remaining >= 0)
                output.write(buffer, 0, count)
            }
        }

        fun unpack(src: DocumentFile, dst: File, depth: Int) {
            require(depth <= 48)
            for (item in src.listFiles()) {
                require(--entries >= 0)
                val name = requireNotNull(item.name)
                if (name == ".git") continue
                require(name.isNotEmpty() && name != "." && name != ".." &&
                    '/' !in name && '\\' !in name && '\u0000' !in name)
                val file = File(dst, name)
                if (item.isDirectory) {
                    check(file.mkdir())
                    unpack(item, file, depth + 1)
                } else {
                    check(file.createNewFile())
                    requireNotNull(contentResolver.openInputStream(item.uri)).use { input ->
                        file.outputStream().use { copy(input, it) }
                    }
                }
            }
        }

        fun pack(src: File, dst: DocumentFile, depth: Int) {
            require(depth <= 48)
            for (file in requireNotNull(src.listFiles())) {
                require(--entries >= 0)
                if (file.name == ".git" || file.canonicalFile != file.absoluteFile) continue
                if (file.isDirectory) {
                    pack(file, requireNotNull(dst.createDirectory(file.name)), depth + 1)
                } else if (file.isFile) {
                    val doc = requireNotNull(dst.createFile("application/octet-stream", file.name))
                    requireNotNull(contentResolver.openOutputStream(doc.uri)).use { output ->
                        file.inputStream().use { copy(it, output) }
                    }
                }
            }
        }
    }
}
