package dev.opencode.mobile

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.webkit.WebView
import java.util.Locale

internal val Activity.bootPrefs get() = getSharedPreferences("startup", Activity.MODE_PRIVATE)

// Keep only the last unfinished startup phase. A native crash cannot run a Java catch block.
internal fun Activity.bootStage(stage: String?) {
    if (bootPrefs.getString("stage", null) == stage) return
    bootPrefs.edit().putString("stage", stage).commit()
}

private val russian get() = Locale.getDefault().language == "ru"
private fun lang(en: String, ru: String) = if (russian) ru else en

internal fun Activity.showBootIssue(stage: String, retry: () -> Unit) {
    val version = runCatching { WebView.getCurrentWebViewPackage()?.versionName }.getOrNull()
    val text = when (stage) {
        "provider" -> lang("Enable or update Android System WebView.", "Включите или обновите Android System WebView.")
        "storage" -> lang("The project could not open. Check free storage.", "Не удалось открыть проект. Проверьте свободное место.")
        "ipc" -> lang("The Rust service did not respond.", "Rust не ответил на запрос интерфейса.")
        "native", "window" -> lang("The previous native startup was interrupted.", "Предыдущий запуск нативной части прервался.")
        else -> lang("The interface did not start. Try updating Android System WebView.", "Интерфейс не загрузился. Попробуйте обновить Android System WebView.")
    }
    val software = bootPrefs.getBoolean("software", false)
    val change = if (software) lang("Hardware rendering", "Аппаратная графика") else lang("Software rendering", "Программная графика")
    AlertDialog.Builder(this)
        .setTitle("OpenCode " + BuildConfig.VERSION_NAME)
        .setMessage("$text\n\n$stage · Android ${Build.VERSION.SDK_INT}\nWebView ${version ?: "—"}")
        .setCancelable(false)
        .setPositiveButton(lang("Retry", "Повторить")) { _, _ -> retry() }
        .setNegativeButton(lang("Close", "Закрыть")) { _, _ -> bootStage(null); finish() }
        .setNeutralButton(change) { _, _ ->
            bootPrefs.edit().putBoolean("software", !software).commit()
            if (this is StartActivity) retry() else recreate()
        }.show()
}

// The launcher has no Tauri superclass. It can report a failed load even if the native
// library could not initialize or Android killed the process on the previous attempt.
class StartActivity : Activity() {
    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val unfinished = bootPrefs.getString("stage", null)
        val provider = runCatching { WebView.getCurrentWebViewPackage() }.getOrNull()
        when {
            provider == null -> showBootIssue("provider") { recreate() }
            unfinished != null -> showBootIssue(unfinished) { launchEditor() }
            else -> launchEditor()
        }
    }

    private fun launchEditor() {
        startActivity(Intent(this, MainActivity::class.java))
        finish()
    }
}
