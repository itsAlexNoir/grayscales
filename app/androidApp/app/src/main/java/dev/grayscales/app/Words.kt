package dev.grayscales.app

import android.app.Application
import android.content.res.Resources
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics

private lateinit var words: Resources

/** Sets up [tr] before any screen exists. */
class App : Application() {
    override fun onCreate() {
        super.onCreate()
        words = resources
    }
}

/** A string resource in the device's language, usable anywhere. */
fun tr(id: Int, vararg values: Any): String =
    if (values.isEmpty()) words.getString(id) else words.getString(id, *values)

/** Names a control for screen readers. */
fun Modifier.said(name: String) = semantics { contentDescription = name }
