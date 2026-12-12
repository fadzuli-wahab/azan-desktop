package sg.isgn.azan

import android.app.AlarmManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.SystemClock
import android.view.View
import android.widget.RemoteViews
import org.json.JSONObject
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** One prayer time read from widget.json (written by the app, see mobile.rs). */
data class Prayer(val key: String, val name: String, val ts: Long)

/**
 * Home-screen widgets. The app writes the next 7 days of prayer times to
 * widget.json; the widgets count down to the next prayer with a Chronometer
 * (ticks by itself) and refresh at each prayer time with an alarm.
 */
abstract class AzanWidget : AppWidgetProvider() {
    abstract val layout: Int

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        refreshAll(context)
    }

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        when (intent.action) {
            ACTION_REFRESH, Intent.ACTION_TIME_CHANGED, Intent.ACTION_TIMEZONE_CHANGED,
            Intent.ACTION_DATE_CHANGED, Intent.ACTION_BOOT_COMPLETED -> refreshAll(context)
        }
    }

    companion object {
        const val ACTION_REFRESH = "sg.isgn.azan.WIDGET_REFRESH"
        private val kinds = listOf(
            AzanWidgetSmall::class.java to R.layout.widget_small,
            AzanWidgetList::class.java to R.layout.widget_list,
            AzanWidgetLarge::class.java to R.layout.widget_large,
        )

        private fun dataFile(context: Context): File? {
            val base = context.applicationInfo.dataDir
            return listOf(
                File(base, "widget.json"),
                File(base, "sg.isgn.azan/widget.json"),
                File(context.filesDir, "widget.json"),
            ).firstOrNull { it.exists() }
        }

        private class Data(val city: String, val use24h: Boolean, val days: List<List<Prayer>>)

        private fun load(context: Context): Data? = try {
            val f = dataFile(context) ?: return null
            val o = JSONObject(f.readText())
            val days = o.getJSONArray("days")
            Data(
                o.optString("city", ""),
                o.optBoolean("use_24h", false),
                (0 until days.length()).map { i ->
                    val ps = days.getJSONObject(i).getJSONArray("prayers")
                    (0 until ps.length()).map { j ->
                        val p = ps.getJSONObject(j)
                        Prayer(p.getString("key"), p.getString("name"), p.getLong("ts"))
                    }
                },
            )
        } catch (e: Exception) {
            null
        }

        private fun fmt(ts: Long, use24h: Boolean): String =
            SimpleDateFormat(if (use24h) "HH:mm" else "h:mm", Locale.US).format(Date(ts * 1000))

        private fun fmtFull(ts: Long, use24h: Boolean): String =
            SimpleDateFormat(if (use24h) "HH:mm" else "h:mm a", Locale.US).format(Date(ts * 1000))

        /** Redraws every Azan widget and sets the alarm for the next change. */
        fun refreshAll(context: Context) {
            val manager = AppWidgetManager.getInstance(context)
            val data = load(context)
            val nowSec = System.currentTimeMillis() / 1000
            // The day that holds the next prayer (sunrise is shown but not counted down to).
            val day = data?.days?.firstOrNull { d -> d.any { it.key != "sunrise" && it.ts > nowSec } }
            val next = day?.firstOrNull { it.key != "sunrise" && it.ts > nowSec }
            val open = PendingIntent.getActivity(
                context, 0,
                Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            for ((cls, layout) in kinds) {
                val ids = manager.getAppWidgetIds(ComponentName(context, cls))
                if (ids.isEmpty()) continue
                val v = RemoteViews(context.packageName, layout)
                v.setOnClickPendingIntent(R.id.w_root, open)
                if (data == null || day == null || next == null) {
                    v.setTextViewText(R.id.w_label, "AZAN")
                    v.setViewVisibility(R.id.w_count, View.GONE)
                    v.setViewVisibility(R.id.w_empty, View.VISIBLE)
                } else {
                    v.setViewVisibility(R.id.w_count, View.VISIBLE)
                    v.setViewVisibility(R.id.w_empty, View.GONE)
                    val left = next.ts * 1000 - System.currentTimeMillis()
                    v.setChronometer(R.id.w_count, SystemClock.elapsedRealtime() + left, null, true)
                    if (Build.VERSION.SDK_INT >= 24) v.setChronometerCountDown(R.id.w_count, true)
                    when (layout) {
                        R.layout.widget_small -> {
                            v.setTextViewText(R.id.w_label, "NEXT · ${next.name.uppercase()}")
                            v.setTextViewText(R.id.w_at, "at ${fmtFull(next.ts, data.use24h)}")
                        }
                        R.layout.widget_list -> {
                            v.setTextViewText(R.id.w_label, "${next.name.uppercase()} IN")
                            fillList(v, day.filter { it.key != "sunrise" }, next, data.use24h)
                        }
                        else -> {
                            v.setTextViewText(R.id.w_name, next.name)
                            v.setTextViewText(R.id.w_at, fmtFull(next.ts, data.use24h))
                            fillCells(v, day, next, nowSec, data.use24h)
                            val date = SimpleDateFormat("EEE d MMM", Locale.US).format(Date(next.ts * 1000))
                            v.setTextViewText(R.id.w_date, date)
                            v.setTextViewText(R.id.w_city, data.city)
                        }
                    }
                }
                manager.updateAppWidget(ids, v)
            }
            scheduleNext(context, next?.ts)
        }

        private val rows = intArrayOf(R.id.r0, R.id.r1, R.id.r2, R.id.r3, R.id.r4)
        private val rowNames = intArrayOf(R.id.r0n, R.id.r1n, R.id.r2n, R.id.r3n, R.id.r4n)
        private val rowTimes = intArrayOf(R.id.r0t, R.id.r1t, R.id.r2t, R.id.r3t, R.id.r4t)

        private fun fillList(v: RemoteViews, prayers: List<Prayer>, next: Prayer, use24h: Boolean) {
            for (i in rows.indices) {
                val p = prayers.getOrNull(i)
                if (p == null) { v.setViewVisibility(rows[i], View.GONE); continue }
                v.setViewVisibility(rows[i], View.VISIBLE)
                v.setTextViewText(rowNames[i], p.name)
                v.setTextViewText(rowTimes[i], fmt(p.ts, use24h))
                val color = when {
                    p == next -> 0xFF4B3BC6.toInt()
                    p.ts < next.ts -> 0x801B1638.toInt()
                    else -> 0xFF1B1638.toInt()
                }
                v.setTextColor(rowNames[i], color)
                v.setTextColor(rowTimes[i], color)
            }
        }

        private val cells = intArrayOf(R.id.c0, R.id.c1, R.id.c2, R.id.c3, R.id.c4, R.id.c5)
        private val cellNames = intArrayOf(R.id.c0n, R.id.c1n, R.id.c2n, R.id.c3n, R.id.c4n, R.id.c5n)
        private val cellTimes = intArrayOf(R.id.c0t, R.id.c1t, R.id.c2t, R.id.c3t, R.id.c4t, R.id.c5t)

        private fun fillCells(v: RemoteViews, prayers: List<Prayer>, next: Prayer, nowSec: Long, use24h: Boolean) {
            for (i in cells.indices) {
                val p = prayers.getOrNull(i)
                if (p == null) { v.setViewVisibility(cells[i], View.GONE); continue }
                v.setViewVisibility(cells[i], View.VISIBLE)
                v.setTextViewText(cellNames[i], p.name)
                v.setTextViewText(cellTimes[i], fmt(p.ts, use24h))
                val isNext = p == next
                v.setInt(cells[i], "setBackgroundResource", if (isNext) R.drawable.widget_cell_next else R.drawable.widget_cell)
                val text = when {
                    isNext -> 0xFFFFFFFF.toInt()
                    p.ts <= nowSec -> 0x801B1638.toInt()
                    else -> 0xFF1B1638.toInt()
                }
                v.setTextColor(cellNames[i], if (isNext) text else if (p.ts <= nowSec) text else 0xFF4A4569.toInt())
                v.setTextColor(cellTimes[i], text)
            }
        }

        /** Wakes the widgets at the next prayer (or in an hour if there is no data yet). */
        private fun scheduleNext(context: Context, nextTs: Long?) {
            val am = context.getSystemService(Context.ALARM_SERVICE) as AlarmManager
            val pi = PendingIntent.getBroadcast(
                context, 1,
                Intent(context, AzanWidgetSmall::class.java).setAction(ACTION_REFRESH),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            val at = if (nextTs != null) nextTs * 1000 + 1000 else System.currentTimeMillis() + 3600_000
            try {
                if (Build.VERSION.SDK_INT < 31 || am.canScheduleExactAlarms()) {
                    am.setExactAndAllowWhileIdle(AlarmManager.RTC, at, pi)
                } else {
                    am.setAndAllowWhileIdle(AlarmManager.RTC, at, pi)
                }
            } catch (e: SecurityException) {
                am.set(AlarmManager.RTC, at, pi)
            }
        }
    }
}

class AzanWidgetSmall : AzanWidget() { override val layout = R.layout.widget_small }
class AzanWidgetList : AzanWidget() { override val layout = R.layout.widget_list }
class AzanWidgetLarge : AzanWidget() { override val layout = R.layout.widget_large }
