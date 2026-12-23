package sg.isgn.azan

import android.app.Activity
import android.app.ActivityManager
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaPlayer
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.provider.Settings
import android.util.Log
import android.webkit.JavascriptInterface
import android.webkit.WebView
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.appcompat.app.AppCompatActivity
import org.json.JSONObject
import java.io.File

/**
 * Android TV / Google TV. TVs don't show notifications or play their sounds, so
 * here an alarm at each prayer time opens the app (when allowed over other
 * apps) or plays the azan in a service. While the app itself is on screen it
 * plays the azan, see lib.rs. None of this runs on phones.
 */
object AzanTv {
    const val TAG = "AzanTv"
    private const val ACTION_AZAN = "sg.isgn.azan.TV_AZAN"
    private const val LATE_MS = 50_000L

    /** The app is on screen, so it plays the azan itself. */
    @Volatile var front = false

    class Azan(val name: String, val at: Long, val volume: Float)

    fun isTv(c: Context) = c.packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK)

    /** Marker files read by the Rust side (mobile.rs). */
    private fun mark(c: Context, name: String, on: Boolean) {
        val f = File(c.applicationInfo.dataDir, name)
        try {
            if (on) f.writeText("1") else f.delete()
        } catch (e: Exception) {
            Log.w(TAG, "marker $name", e)
        }
    }

    // ---------- called from MainActivity ----------

    fun onCreate(a: Activity) = mark(a, "tv", isTv(a))

    fun onResume(a: Activity) {
        if (!isTv(a)) return
        front = true
        mark(a, "tv-front", true)
        // Opening the app takes over from the service.
        a.stopService(Intent(a, AzanTvService::class.java))
    }

    fun onPause(a: Activity) {
        if (!isTv(a)) return
        front = false
        mark(a, "tv-front", false)
        schedule(a)
    }

    fun onWebViewCreate(a: AppCompatActivity, w: WebView) {
        if (isTv(a)) w.addJavascriptInterface(Bridge(a, w), "AzanTV")
    }

    // ---------- alarms ----------

    fun canExact(c: Context): Boolean {
        val am = c.getSystemService(Context.ALARM_SERVICE) as AlarmManager
        return Build.VERSION.SDK_INT < 31 || am.canScheduleExactAlarms()
    }

    /** Azans still switched on, soonest first, from the file the app writes. */
    private fun azans(c: Context): List<Azan> = try {
        val o = JSONObject(File(c.applicationInfo.dataDir, "widget.json").readText())
        val volume = o.optDouble("volume", 0.8).toFloat().coerceIn(0f, 1f)
        val days = o.getJSONArray("days")
        (0 until days.length()).flatMap { i ->
            val ps = days.getJSONObject(i).getJSONArray("prayers")
            (0 until ps.length()).map { ps.getJSONObject(it) }
                .filter { it.optBoolean("azan") }
                .map { Azan(it.getString("name"), it.getLong("ts") * 1000, volume) }
        }.sortedBy { it.at }
    } catch (e: Exception) {
        Log.w(TAG, "no prayer times yet", e)
        emptyList()
    }

    /** Sets the alarm for the next azan. */
    fun schedule(c: Context) {
        if (!isTv(c)) return
        val am = c.getSystemService(Context.ALARM_SERVICE) as AlarmManager
        val pi = PendingIntent.getBroadcast(
            c, 7, Intent(c, AzanTvReceiver::class.java).setAction(ACTION_AZAN),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val next = azans(c).firstOrNull { it.at > System.currentTimeMillis() + 1000 }
        if (next == null) {
            am.cancel(pi)
            return
        }
        // RTC, not RTC_WAKEUP: a TV that is off stays off.
        try {
            if (canExact(c)) am.setExactAndAllowWhileIdle(AlarmManager.RTC, next.at, pi)
            else am.setAndAllowWhileIdle(AlarmManager.RTC, next.at, pi)
        } catch (e: SecurityException) {
            am.setAndAllowWhileIdle(AlarmManager.RTC, next.at, pi)
        }
        Log.i(TAG, "next azan: ${next.name} in ${(next.at - System.currentTimeMillis()) / 1000}s, exact=${canExact(c)} at=${next.at}")
    }

    fun onAlarm(c: Context) {
        val now = System.currentTimeMillis()
        val due = azans(c).lastOrNull { it.at <= now + 1000 && now - it.at < LATE_MS }
        schedule(c)
        val on = (c.getSystemService(Context.POWER_SERVICE) as PowerManager).isInteractive
        Log.i(TAG, "alarm: due=${due?.name} front=$front on=$on overlay=${canOverlay(c)}")
        if (due == null || front || !on) return
        try {
            val i = Intent(c, AzanTvService::class.java)
                .putExtra("name", due.name).putExtra("volume", due.volume)
            if (Build.VERSION.SDK_INT >= 26) c.startForegroundService(i) else c.startService(i)
        } catch (e: Exception) {
            // Not allowed without exact alarms; opening the app may still be.
            Log.w(TAG, "service refused", e)
            if (canOverlay(c)) open(c)
        }
    }

    // ---------- opening over other apps ----------

    fun overlaySupported(c: Context) =
        Build.VERSION.SDK_INT < 29 || !(c.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager).isLowRamDevice

    fun canOverlay(c: Context) = Settings.canDrawOverlays(c)

    fun openIntent(c: Context): Intent = Intent(c, MainActivity::class.java)
        .setAction(Intent.ACTION_MAIN)
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)

    fun open(c: Context) {
        try {
            c.startActivity(openIntent(c))
        } catch (e: Exception) {
            Log.w(TAG, "could not open", e)
        }
    }

    /** What the page can call as window.AzanTV (src/tv.ts). */
    class Bridge(private val a: AppCompatActivity, private val w: WebView) {
        private var hooked = false

        @JavascriptInterface
        fun ready() = a.runOnUiThread {
            if (hooked) return@runOnUiThread
            hooked = true
            w.requestFocus()
            a.onBackPressedDispatcher.addCallback(a, object : OnBackPressedCallback(true) {
                override fun handleOnBackPressed() {
                    w.evaluateJavascript("!!(window.azanBack && window.azanBack())") {
                        if (it != "true") a.moveTaskToBack(true)
                    }
                }
            })
        }

        @JavascriptInterface fun canExact() = canExact(a)
        @JavascriptInterface fun overlaySupported() = overlaySupported(a)
        @JavascriptInterface fun canOverlay() = canOverlay(a)

        @JavascriptInterface
        fun askExact(): Boolean =
            Build.VERSION.SDK_INT >= 31 && settings(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM)

        @JavascriptInterface
        fun askOverlay(): Boolean = settings(Settings.ACTION_MANAGE_OVERLAY_PERMISSION)

        @JavascriptInterface
        fun keepOn(on: Boolean) = a.runOnUiThread { w.keepScreenOn = on }

        /** TVs differ in which settings pages they have: fall back to the app's own page. */
        private fun settings(action: String): Boolean {
            val pkg = Uri.parse("package:${a.packageName}")
            for (i in listOf(
                Intent(action, pkg), Intent(action),
                Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, pkg), Intent(Settings.ACTION_SETTINGS),
            )) {
                try {
                    a.startActivity(i)
                    return true
                } catch (e: Exception) {
                    Log.w(TAG, "no settings page for ${i.action}")
                }
            }
            return false
        }
    }
}

class AzanTvReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (!AzanTv.isTv(context)) return
        if (intent.action == "sg.isgn.azan.TV_AZAN") AzanTv.onAlarm(context) else AzanTv.schedule(context)
    }
}

/** Opens the app at prayer time, or plays the azan itself when that isn't allowed. */
class AzanTvService : Service() {
    private val handler = Handler(Looper.getMainLooper())
    private var player: MediaPlayer? = null
    private var session: MediaSession? = null
    private var focus: AudioFocusRequest? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val name = intent?.getStringExtra("name")
        if (name == null || player != null) {
            if (intent?.action == STOP || name == null) stopSelf()
            return START_NOT_STICKY
        }
        val volume = intent.getFloatExtra("volume", 0.8f)
        foreground(name)
        if (AzanTv.canOverlay(this)) {
            AzanTv.open(this)
            // onResume stops this service; if the app didn't come up, play here.
            handler.postDelayed({ if (!AzanTv.front) play(name, volume) }, 8000)
        } else {
            play(name, volume)
        }
        return START_NOT_STICKY
    }

    private fun foreground(name: String) {
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (Build.VERSION.SDK_INT >= 26) {
            nm.createNotificationChannel(NotificationChannel("azan-tv", "Azan playing", NotificationManager.IMPORTANCE_LOW))
        }
        val s = MediaSession(this, "azan").apply {
            setCallback(object : MediaSession.Callback() {
                override fun onPause() = stopSelf()
                override fun onStop() = stopSelf()
            })
            setPlaybackState(
                PlaybackState.Builder()
                    .setActions(PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_STOP)
                    .setState(PlaybackState.STATE_PLAYING, 0, 1f).build(),
            )
            isActive = true
        }
        session = s
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        val open = PendingIntent.getActivity(this, 8, AzanTv.openIntent(this), flags)
        val stop = PendingIntent.getService(this, 9, Intent(this, AzanTvService::class.java).setAction(STOP), flags)
        @Suppress("DEPRECATION")
        val b = if (Build.VERSION.SDK_INT >= 26) Notification.Builder(this, "azan-tv") else Notification.Builder(this)
        @Suppress("DEPRECATION")
        val n = b.setSmallIcon(R.mipmap.ic_launcher)
            .setContentTitle("It's time for $name")
            .setContentText("The azan is playing")
            .setContentIntent(open)
            .addAction(Notification.Action.Builder(0, "Stop azan", stop).build())
            .setStyle(Notification.MediaStyle().setMediaSession(s.sessionToken).setShowActionsInCompactView(0))
            .build()
        if (Build.VERSION.SDK_INT >= 29) startForeground(7, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
        else startForeground(7, n)
    }

    private fun play(name: String, volume: Float) {
        val attrs = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build()
        val am = getSystemService(Context.AUDIO_SERVICE) as AudioManager
        // Pauses the film or music that is playing; it carries on afterwards.
        if (Build.VERSION.SDK_INT >= 26) {
            val f = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
                .setAudioAttributes(attrs)
                .setOnAudioFocusChangeListener({ if (it == AudioManager.AUDIOFOCUS_LOSS) stopSelf() }, handler)
                .build()
            focus = f
            am.requestAudioFocus(f)
        }
        val p = MediaPlayer.create(this, R.raw.adhan, attrs, am.generateAudioSessionId())
        if (p == null) {
            Log.w(AzanTv.TAG, "azan could not play")
            return stopSelf()
        }
        player = p
        p.setVolume(volume, volume)
        p.setOnCompletionListener { stopSelf() }
        p.start()
        Log.i(AzanTv.TAG, "service playing the azan for $name")
        Toast.makeText(this, "It's time for $name. Open Azan to stop the azan.", Toast.LENGTH_LONG).show()
    }

    override fun onDestroy() {
        handler.removeCallbacksAndMessages(null)
        player?.release()
        player = null
        session?.release()
        if (Build.VERSION.SDK_INT >= 26) {
            focus?.let { (getSystemService(Context.AUDIO_SERVICE) as AudioManager).abandonAudioFocusRequest(it) }
        }
        super.onDestroy()
    }

    companion object { private const val STOP = "sg.isgn.azan.TV_STOP" }
}
