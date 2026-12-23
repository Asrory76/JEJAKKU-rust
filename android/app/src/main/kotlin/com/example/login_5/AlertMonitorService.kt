package com.example.login_5

import android.app.AlarmManager
import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.Color
import android.media.AudioAttributes
import android.media.RingtoneManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import org.json.JSONObject
import java.io.BufferedReader
import java.io.InputStreamReader
import java.net.HttpURLConnection
import java.net.URL
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.abs

class AlertMonitorService : Service() {

    data class VehicleSampleState(
        var prevCrashAlert: Boolean = false,
        var prevTheftAlert: Boolean = false,
        var prevOverspeed: Boolean = false,
        var prevOilAlert: Boolean = false,
        var prevShakeFlag: Boolean = false,
        var prevTelemetryAt: String? = null,
        var prevShakeAt: String? = null,
        var prevImpactG: Double? = null,
        var prevTiltDeg: Double? = null,
        var baselineG: Double = 1.05,
        var lastShakeNotifElapsedMs: Long = 0L,
        var lastMoveNotifElapsedMs: Long = 0L
    )

    companion object {
        const val MONITOR_CHANNEL_ID = "jejakku_monitor_v2"
        const val EMERGENCY_CHANNEL_ID = "jejakku_emergency_v2"
        private const val LEGACY_MONITOR_CHANNEL_ID = "jejakku_monitor_v1"
        private const val LEGACY_EMERGENCY_CHANNEL_ID = "jejakku_emergency_v1"

        const val FOREGROUND_NOTIF_ID = 1001
        const val CRASH_NOTIF_ID = 2001
        const val THEFT_NOTIF_ID = 2002
        const val OVERSPEED_NOTIF_ID = 2003
        const val OIL_NOTIF_ID = 2004
        const val SHAKE_NOTIF_BASE_ID = 2100

        const val DEFAULT_BASE_URL = "https://jejakku-rust-f221326a2a39.herokuapp.com"
        const val PREFS_NAME = "jejakku_alert_monitor_prefs"
        const val KEY_BASE_URL = "base_url"
        const val KEY_AUTH_TOKEN = "auth_token"
        const val KEY_SHAKE_ENABLED = "shake_notif_enabled"
        const val KEY_SHAKE_SENSITIVITY_G = "shake_threshold_g"
        const val KEY_SHAKE_TILT_DEG = "shake_tilt_deg"
        const val KEY_SHAKE_ZERO_TILT_DEG = "shake_zero_tilt_deg"
        const val KEY_SHAKE_BUZZER_ENABLED = "shake_buzzer_enabled"

        const val ACTION_SIMULATE_SHAKE = "com.example.login_5.ACTION_SIMULATE_SHAKE"
        const val ACTION_SIMULATE_MOVE_40M = "com.example.login_5.ACTION_SIMULATE_MOVE_40M"
        const val EXTRA_DELAY_MS = "delay_ms"
        const val EXTRA_VEHICLE_NAME = "vehicle_name"
        const val EXTRA_VEHICLE_PLATE = "vehicle_plate"
        const val EXTRA_IMPACT_G = "impact_g"
        const val EXTRA_TILT_DEG = "tilt_deg"
        const val EXTRA_DISTANCE_M = "distance_m"

        private const val POLL_INTERVAL_MS = 1500L
        private const val SHAKE_COOLDOWN_MS = 8000L
        private const val MOVE_REPEAT_COOLDOWN_MS = 25000L

        fun startServiceSafe(context: Context) {
            try {
                val intent = Intent(context, AlertMonitorService::class.java)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    context.startForegroundService(intent)
                } else {
                    context.startService(intent)
                }
            } catch (_: Exception) {
                // Abaikan jika OS membatasi background start (misal saat boot Android 15)
            }
        }

        fun scheduleSimulatedShake(
            context: Context,
            delayMs: Long = 5000L,
            vehicleName: String = "Honda Vario 160 (ESP32)",
            vehiclePlate: String = "AB 1234 XY",
            impactG: Double = 1.68,
            tiltDeg: Double = 19.5
        ) {
            try {
                val intent = Intent(context, AlertMonitorService::class.java).apply {
                    action = ACTION_SIMULATE_SHAKE
                    putExtra(EXTRA_DELAY_MS, delayMs)
                    putExtra(EXTRA_VEHICLE_NAME, vehicleName)
                    putExtra(EXTRA_VEHICLE_PLATE, vehiclePlate)
                    putExtra(EXTRA_IMPACT_G, impactG)
                    putExtra(EXTRA_TILT_DEG, tiltDeg)
                }
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    context.startForegroundService(intent)
                } else {
                    context.startService(intent)
                }
            } catch (_: Exception) {
            }
        }
        fun scheduleSimulatedMove40m(
            context: Context,
            delayMs: Long = 5000L,
            vehicleName: String = "Honda Vario 160 (ESP32)",
            vehiclePlate: String = "AB 1234 XY",
            distanceM: Double = 42.0
        ) {
            try {
                val intent = Intent(context, AlertMonitorService::class.java).apply {
                    action = ACTION_SIMULATE_MOVE_40M
                    putExtra(EXTRA_DELAY_MS, delayMs)
                    putExtra(EXTRA_VEHICLE_NAME, vehicleName)
                    putExtra(EXTRA_VEHICLE_PLATE, vehiclePlate)
                    putExtra(EXTRA_DISTANCE_M, distanceM)
                }
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    context.startForegroundService(intent)
                } else {
                    context.startService(intent)
                }
            } catch (_: Exception) {
            }
        }
    }

    private val running = AtomicBoolean(false)
    private var workerThread: Thread? = null
    private val mainHandler = Handler(Looper.getMainLooper())
    private val vehicleStates = ConcurrentHashMap<Int, VehicleSampleState>()
    private var pollWakeLock: PowerManager.WakeLock? = null

    override fun onCreate() {
        super.onCreate()
        createNotificationChannels()
        acquirePollWakeLock()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val ongoing = buildMonitorNotification()
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                startForeground(
                    FOREGROUND_NOTIF_ID,
                    ongoing,
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
                )
            } else {
                startForeground(FOREGROUND_NOTIF_ID, ongoing)
            }
        } catch (_: Exception) {
            startForeground(FOREGROUND_NOTIF_ID, ongoing)
        }

        acquirePollWakeLock()

        if (intent?.action == ACTION_SIMULATE_SHAKE) {
            handleSimulatedShakeIntent(intent)
        } else if (intent?.action == ACTION_SIMULATE_MOVE_40M) {
            handleSimulatedMoveIntent(intent)
        }

        if (running.compareAndSet(false, true)) {
            workerThread = Thread { pollLoop() }.apply {
                name = "JejakkuAlertPollThread"
                isDaemon = true
                start()
            }
        }
        return START_STICKY
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        // Pastikan pemantauan guncangan tetap hidup saat aplikasi ditutup / di-swipe keluar (di luar APK)
        try {
            val restartIntent = Intent(applicationContext, AlertMonitorService::class.java)
            val piFlags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
                PendingIntent.FLAG_ONE_SHOT or PendingIntent.FLAG_IMMUTABLE
            } else {
                PendingIntent.FLAG_ONE_SHOT
            }
            val pendingIntent = PendingIntent.getService(
                applicationContext,
                9901,
                restartIntent,
                piFlags
            )
            val am = getSystemService(Context.ALARM_SERVICE) as AlarmManager
            val triggerAt = SystemClock.elapsedRealtime() + 1500L
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
                am.setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, triggerAt, pendingIntent)
            } else {
                am.set(AlarmManager.ELAPSED_REALTIME_WAKEUP, triggerAt, pendingIntent)
            }
        } catch (_: Exception) {
        }
        super.onTaskRemoved(rootIntent)
    }

    override fun onDestroy() {
        running.set(false)
        workerThread?.interrupt()
        workerThread = null
        releasePollWakeLock()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    private fun acquirePollWakeLock() {
        try {
            if (pollWakeLock == null) {
                val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
                pollWakeLock = pm.newWakeLock(
                    PowerManager.PARTIAL_WAKE_LOCK,
                    "jejakku:BackgroundGpsShakeMonitor"
                ).apply {
                    setReferenceCounted(false)
                }
            }
            if (pollWakeLock?.isHeld == false) {
                // Tahan CPU agar tetap memantau guncangan GPS meski layar HP terkunci / mati
                pollWakeLock?.acquire(30 * 60 * 1000L)
            }
        } catch (_: Exception) {
        }
    }

    private fun releasePollWakeLock() {
        try {
            if (pollWakeLock?.isHeld == true) {
                pollWakeLock?.release()
            }
        } catch (_: Exception) {
        }
    }

    private fun wakeScreenForLockscreenAlert() {
        try {
            val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
            val km = getSystemService(Context.KEYGUARD_SERVICE) as KeyguardManager
            if (!pm.isInteractive || km.isKeyguardLocked) {
                @Suppress("DEPRECATION")
                val screenWake = pm.newWakeLock(
                    PowerManager.SCREEN_BRIGHT_WAKE_LOCK or
                        PowerManager.ACQUIRE_CAUSES_WAKEUP or
                        PowerManager.ON_AFTER_RELEASE,
                    "jejakku:LockScreenAlertWake"
                )
                screenWake.acquire(6000L)
            }
        } catch (_: Exception) {
        }
    }

    private fun handleSimulatedShakeIntent(intent: Intent) {
        val delayMs = intent.getLongExtra(EXTRA_DELAY_MS, 5000L).coerceIn(0L, 30000L)
        val name = intent.getStringExtra(EXTRA_VEHICLE_NAME) ?: "Honda Vario 160 (ESP32)"
        val plate = intent.getStringExtra(EXTRA_VEHICLE_PLATE) ?: "AB 1234 XY"
        val impactG = intent.getDoubleExtra(EXTRA_IMPACT_G, 1.68)
        val tiltDeg = intent.getDoubleExtra(EXTRA_TILT_DEG, 19.5)

        // Tahan wake lock singkat selama countdown tes agar tetap menyala walau layar langsung dikunci
        try {
            val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
            pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "jejakku:SimShakeCountdown")
                .acquire(delayMs + 3000L)
        } catch (_: Exception) {
        }

        mainHandler.postDelayed({
            val label = if (plate.isNotEmpty()) "$name ($plate)" else name
            val gStr = String.format(Locale.US, "%.2f", impactG)
            val tiltStr = String.format(Locale.US, "%.1f", tiltDeg)
            showEmergencyNotification(
                SHAKE_NOTIF_BASE_ID,
                "PERINGATAN! GUNCANGAN GPS TERDETEKSI",
                "$label mendeteksi guncangan pada GPS! Benturan: ${gStr}G | Kemiringan: ${tiltStr}°. Ketuk untuk cek lokasi kendaraan!"
            )
        }, delayMs)
    }

    private fun handleSimulatedMoveIntent(intent: Intent) {
        val delayMs = intent.getLongExtra(EXTRA_DELAY_MS, 5000L).coerceIn(0L, 30000L)
        val name = intent.getStringExtra(EXTRA_VEHICLE_NAME) ?: "Honda Vario 160 (ESP32)"
        val plate = intent.getStringExtra(EXTRA_VEHICLE_PLATE) ?: "AB 1234 XY"
        val distM = intent.getDoubleExtra(EXTRA_DISTANCE_M, 42.0).coerceAtLeast(40.0)

        try {
            val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
            pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "jejakku:SimMoveCountdown")
                .acquire(delayMs + 3000L)
        } catch (_: Exception) {
        }

        mainHandler.postDelayed({
            val label = if (plate.isNotEmpty()) "$name ($plate)" else name
            val distStr = String.format(Locale.US, "%.0f", distM)
            showEmergencyNotification(
                THEFT_NOTIF_ID,
                "ALARM AKTIF! MOTOR DIGESER ${distStr} METER",
                "$label terdeteksi bergeser $distStr meter (melewati batas 40m) & alarm GPS berbunyi! Ketuk untuk lacak lokasi kendaraan."
            )
        }, delayMs)
    }

    private fun createNotificationChannels() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager

        try {
            nm.deleteNotificationChannel(LEGACY_MONITOR_CHANNEL_ID)
            nm.deleteNotificationChannel(LEGACY_EMERGENCY_CHANNEL_ID)
        } catch (_: Exception) {
        }

        val monitorChannel = NotificationChannel(
            MONITOR_CHANNEL_ID,
            "Pemantauan Latar Belakang JEJAKKU",
            NotificationManager.IMPORTANCE_LOW
        ).apply {
            description = "Menjaga pemantauan guncangan GPS & sensor kendaraan saat di luar aplikasi"
            setShowBadge(false)
            lockscreenVisibility = Notification.VISIBILITY_SECRET
        }
        nm.createNotificationChannel(monitorChannel)

        val soundUri = RingtoneManager.getDefaultUri(RingtoneManager.TYPE_NOTIFICATION)
        val audioAttrs = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_NOTIFICATION_EVENT)
            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
            .build()

        val emergencyChannel = NotificationChannel(
            EMERGENCY_CHANNEL_ID,
            "Peringatan Guncangan & Darurat GPS",
            NotificationManager.IMPORTANCE_HIGH
        ).apply {
            description = "Notifikasi pop-up layar utama & layar kunci saat ada guncangan GPS, kecelakaan, atau anti-maling"
            enableLights(true)
            lightColor = Color.RED
            enableVibration(true)
            vibrationPattern = longArrayOf(0, 450, 180, 450, 180, 600)
            setSound(soundUri, audioAttrs)
            setBypassDnd(true)
            lockscreenVisibility = Notification.VISIBILITY_PUBLIC
        }
        nm.createNotificationChannel(emergencyChannel)
    }

    private fun buildOpenAppIntent(requestCode: Int = 0): PendingIntent {
        val openIntent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_NEW_TASK or
                Intent.FLAG_ACTIVITY_CLEAR_TOP or
                Intent.FLAG_ACTIVITY_SINGLE_TOP
            putExtra("from_alert_notification", true)
        }
        val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        } else {
            PendingIntent.FLAG_UPDATE_CURRENT
        }
        return PendingIntent.getActivity(this, requestCode, openIntent, flags)
    }

    private fun buildMonitorNotification(): Notification {
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, MONITOR_CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }
        return builder
            .setContentTitle("JEJAKKU Siaga Guncangan GPS")
            .setContentText("Memantau guncangan GPS, kecelakaan & anti-maling di luar aplikasi")
            .setSmallIcon(R.mipmap.ic_launcher)
            .setOngoing(true)
            .setVisibility(Notification.VISIBILITY_SECRET)
            .setContentIntent(buildOpenAppIntent(10))
            .build()
    }

    private fun showEmergencyNotification(notifId: Int, title: String, message: String) {
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        val openPendingIntent = buildOpenAppIntent(notifId)

        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, EMERGENCY_CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
                .setPriority(Notification.PRIORITY_MAX)
                .setDefaults(Notification.DEFAULT_ALL)
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.LOLLIPOP) {
            builder
                .setCategory(Notification.CATEGORY_ALARM)
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setColor(Color.parseColor("#DC2626"))
        }

        val actionBuilder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            Notification.Action.Builder(null, "Cek Lokasi GPS", openPendingIntent).build()
        } else {
            @Suppress("DEPRECATION")
            Notification.Action.Builder(0, "Cek Lokasi GPS", openPendingIntent).build()
        }

        val notif = builder
            .setContentTitle(title)
            .setContentText(message)
            .setStyle(Notification.BigTextStyle().bigText(message).setBigContentTitle(title))
            .setSmallIcon(R.mipmap.ic_launcher)
            .setAutoCancel(true)
            .setOnlyAlertOnce(false)
            .setShowWhen(true)
            .setWhen(System.currentTimeMillis())
            .setContentIntent(openPendingIntent)
            .addAction(actionBuilder)
            .build()

        // Reset ID sebelumnya agar selalu muncul ulang sebagai pop-up heads-up di layar utama & layar kunci
        try {
            nm.cancel(notifId)
        } catch (_: Exception) {
        }
        nm.notify(notifId, notif)

        // Bangunkan display layar kunci agar notifikasi langsung terlihat tanpa harus menyentuh HP
        wakeScreenForLockscreenAlert()
    }

    private fun pollLoop() {
        while (running.get()) {
            acquirePollWakeLock()
            try {
                checkServerAlerts()
            } catch (_: Exception) {
                // Abaikan error jaringan sementara, coba lagi siklus berikutnya
            }
            try {
                Thread.sleep(POLL_INTERVAL_MS)
            } catch (_: InterruptedException) {
                break
            }
        }
    }

    private fun resolveBaseUrl(): String {
        val prefs = getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val rawBase = (prefs.getString(KEY_BASE_URL, DEFAULT_BASE_URL) ?: DEFAULT_BASE_URL)
            .trim()
            .trimEnd('/')
        if (rawBase.isEmpty() || rawBase.contains("jejakku-demo.vercel.app", ignoreCase = true)) {
            prefs.edit().putString(KEY_BASE_URL, DEFAULT_BASE_URL).apply()
            return DEFAULT_BASE_URL
        }
        return rawBase
    }

    private fun resolveVehiclesApiUrl(): String {
        val base = resolveBaseUrl()
        return "$base/api/vehicles?_t=${System.currentTimeMillis()}"
    }

    private fun checkServerAlerts() {
        val prefs = getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val shakeEnabled = prefs.getBoolean(KEY_SHAKE_ENABLED, true)
        val shakeThresholdG =
            prefs.getFloat(KEY_SHAKE_SENSITIVITY_G, 1.28f).toDouble().coerceIn(1.10, 2.50)
        val shakeTiltDeg =
            prefs.getFloat(KEY_SHAKE_TILT_DEG, 18.0f).toDouble().coerceIn(5.0, 45.0)
        val zeroTiltOffsetDeg =
            prefs.getFloat(KEY_SHAKE_ZERO_TILT_DEG, 0.0f).toDouble().coerceIn(0.0, 90.0)
        val shakeBuzzerEnabled = prefs.getBoolean(KEY_SHAKE_BUZZER_ENABLED, true)
        val token = prefs.getString(KEY_AUTH_TOKEN, null)

        val conn = (URL(resolveVehiclesApiUrl()).openConnection() as HttpURLConnection).apply {
            requestMethod = "GET"
            useCaches = false
            connectTimeout = 5000
            readTimeout = 5000
            setRequestProperty("Accept", "application/json")
            setRequestProperty("Cache-Control", "no-cache, no-store")
            if (!token.isNullOrBlank()) {
                setRequestProperty("Authorization", "Bearer $token")
            }
        }

        try {
            if (conn.responseCode != 200) return
            val body = BufferedReader(InputStreamReader(conn.inputStream)).use { it.readText() }
            val root = JSONObject(body)
            val vehicles = root.optJSONArray("vehicles") ?: return
            if (vehicles.length() == 0) return

            for (i in 0 until vehicles.length()) {
                val v = vehicles.optJSONObject(i) ?: continue
                val vid = v.optInt("id", i + 1)
                val state = vehicleStates.getOrPut(vid) { VehicleSampleState() }

                val name = v.optString("name", "Sepeda Motor")
                val plate = v.optString("plate", "")
                val label = if (plate.isNotEmpty()) "$name ($plate)" else name
                val t = v.optJSONObject("telemetry") ?: continue
                val lastPos = v.optJSONObject("lastPosition")

                val isOnline = t.optBoolean("isOnline", false)
                val mpuOk = t.optBoolean("mpuOk", false)
                val crashAlert = t.optBoolean("crashAlert", false)
                val theftAlert = t.optBoolean("theftAlert", false)
                val overspeed = isOnline && t.optBoolean("overspeed", false)
                val oilAlert = t.optBoolean("oilAlert", false)

                val impactG = t.optDouble("impactG", 0.0)
                val tiltDeg = t.optDouble("tiltDeg", 0.0)
                val speedKmh = t.optDouble("speedKmh", 0.0)
                val lastTelemetryAt =
                    if (t.isNull("lastTelemetryAt")) null else t.optString("lastTelemetryAt", "")
                val serverShakeFlag =
                    t.optBoolean("shakeAlert", false) || t.optBoolean("vibrationAlert", false)
                val serverShakeAt =
                    if (t.isNull("lastShakeAt")) null else t.optString("lastShakeAt", "")

                // 1. Notifikasi DARURAT KECELAKAAN
                if (crashAlert && !state.prevCrashAlert) {
                    val gStr = String.format(Locale.US, "%.2f", impactG)
                    val tiltStr = String.format(Locale.US, "%.0f", tiltDeg)
                    showEmergencyNotification(
                        CRASH_NOTIF_ID + vid,
                        "DARURAT! KECELAKAAN TERDETEKSI",
                        "$label terdeteksi benturan keras/terjatuh! Benturan: ${gStr}G | Kemiringan: ${tiltStr}°. Ketuk untuk cek lokasi!"
                    )
                }
                state.prevCrashAlert = crashAlert

                // 2. Notifikasi GUNCANGAN PADA GPS (muncul di display layar kunci & layar utama saat di luar APK!)
                val isFirstObservation = state.prevTelemetryAt == null
                val isNewTelemetry =
                    !lastTelemetryAt.isNullOrEmpty() && lastTelemetryAt != state.prevTelemetryAt

                var sensorShakeDetected = false
                val effectiveTilt = abs(tiltDeg - zeroTiltOffsetDeg)
                if (isOnline && !crashAlert && (mpuOk || impactG >= 0.05)) {
                    if (impactG in 0.85..1.15 && abs(impactG - state.baselineG) < 0.08) {
                        state.baselineG = (state.baselineG * 0.85) + (impactG * 0.15)
                    }
                    val reqDeltaG = (shakeThresholdG - state.baselineG).coerceAtLeast(0.06)
                    val gTriggeredStationary =
                        impactG >= shakeThresholdG ||
                            (impactG >= 0.05 && (state.baselineG - impactG) >= reqDeltaG)
                    val tiltTriggeredStationary = effectiveTilt >= shakeTiltDeg

                    val gTriggeredMoving = impactG >= (shakeThresholdG + 0.40)
                    val tiltTriggeredMoving = effectiveTilt >= (shakeTiltDeg + 12.0)

                    sensorShakeDetected = if (speedKmh < 8.0) {
                        gTriggeredStationary || tiltTriggeredStationary
                    } else {
                        isNewTelemetry && (gTriggeredMoving || tiltTriggeredMoving)
                    }
                }

                val explicitShakeTriggered =
                    (serverShakeFlag && !state.prevShakeFlag) ||
                        (!serverShakeAt.isNullOrEmpty() &&
                            serverShakeAt != state.prevShakeAt &&
                            !isFirstObservation)

                val nowElapsed = SystemClock.elapsedRealtime()
                val cooldownReady =
                    state.lastShakeNotifElapsedMs == 0L ||
                        (nowElapsed - state.lastShakeNotifElapsedMs) >= SHAKE_COOLDOWN_MS

                // Fokus utama: munculkan notifikasi layar kunci & layar utama saat pengguna sedang di luar APK
                // (atau saat perangkat terkunci / sinyal guncangan eksplisit dari server)
                val isUserOutsideApp = !MainActivity.isInForeground || isScreenLockedOrOff()

                if (shakeEnabled && !crashAlert && (sensorShakeDetected || explicitShakeTriggered)) {
                    if (isUserOutsideApp && (cooldownReady || explicitShakeTriggered)) {
                        state.lastShakeNotifElapsedMs = nowElapsed
                        val displayG = if (impactG > 0.0) impactG else shakeThresholdG
                        val gStr = String.format(Locale.US, "%.2f", displayG)
                        val tiltStr = String.format(Locale.US, "%.1f", tiltDeg)
                        val coordInfo = if (lastPos != null && !lastPos.isNull("lat") && !lastPos.isNull("lng")) {
                            val lat = String.format(Locale.US, "%.4f", lastPos.optDouble("lat", 0.0))
                            val lng = String.format(Locale.US, "%.4f", lastPos.optDouble("lng", 0.0))
                            " Lokasi: $lat, $lng."
                        } else {
                            ""
                        }
                        showEmergencyNotification(
                            SHAKE_NOTIF_BASE_ID + vid,
                            "PERINGATAN! GUNCANGAN GPS TERDETEKSI",
                            "$label mengalami guncangan/kemiringan (${gStr}G • Miring ${tiltStr}°, batas ${String.format(Locale.US, "%.2f", shakeThresholdG)}G / ${String.format(Locale.US, "%.0f", shakeTiltDeg)}°).$coordInfo Ketuk untuk membuka peta!"
                        )
                        if (shakeBuzzerEnabled) {
                            triggerFindBikeBeepAsync(vid, token)
                        }
                    }
                }

                if (isNewTelemetry || isFirstObservation) {
                    state.prevTelemetryAt = lastTelemetryAt
                    if (impactG > 0.0) state.prevImpactG = impactG
                    state.prevTiltDeg = tiltDeg
                }
                state.prevShakeFlag = serverShakeFlag
                if (!serverShakeAt.isNullOrEmpty()) {
                    state.prevShakeAt = serverShakeAt
                }

                // 3. Notifikasi ALARM MOTOR DIGESER >= 40 METER / ANTI-MALING
                val parkingDistM = t.optDouble("parkingDistM", 0.0)
                val movedAlertActive = theftAlert || parkingDistM >= 40.0
                val moveRepeatDue =
                    state.lastMoveNotifElapsedMs == 0L ||
                        (nowElapsed - state.lastMoveNotifElapsedMs) >= MOVE_REPEAT_COOLDOWN_MS

                if (movedAlertActive && (!state.prevTheftAlert || moveRepeatDue)) {
                    state.lastMoveNotifElapsedMs = nowElapsed
                    val effectiveDist = if (parkingDistM >= 40.0) parkingDistM else 40.0
                    val distStr = String.format(Locale.US, "%.0f", effectiveDist)
                    val coordInfo = if (lastPos != null && !lastPos.isNull("lat") && !lastPos.isNull("lng")) {
                        val lat = String.format(Locale.US, "%.4f", lastPos.optDouble("lat", 0.0))
                        val lng = String.format(Locale.US, "%.4f", lastPos.optDouble("lng", 0.0))
                        " Posisi: $lat, $lng."
                    } else {
                        ""
                    }
                    showEmergencyNotification(
                        THEFT_NOTIF_ID + vid,
                        "ALARM AKTIF! MOTOR DIGESER ${distStr} METER",
                        "$label terdeteksi bergeser $distStr meter dari titik parkir (batas 40m) & alarm GPS berbunyi!$coordInfo Ketuk untuk melacak!"
                    )
                }
                if (!movedAlertActive) {
                    state.lastMoveNotifElapsedMs = 0L
                }
                state.prevTheftAlert = movedAlertActive

                // 4. Notifikasi BATAS KECEPATAN
                if (overspeed && !state.prevOverspeed) {
                    val spd = String.format(Locale.US, "%.1f", speedKmh)
                    val lim = String.format(Locale.US, "%.0f", t.optDouble("speedLimitKmh", 110.0))
                    showEmergencyNotification(
                        OVERSPEED_NOTIF_ID + vid,
                        "PERINGATAN BATAS KECEPATAN",
                        "$name melaju $spd km/jam (melewati batas $lim km/jam)."
                    )
                }
                state.prevOverspeed = overspeed

                // 5. Notifikasi SERVIS OLI 2.000 KM
                if (oilAlert && !state.prevOilAlert) {
                    val oilKm = String.format(Locale.US, "%.1f", t.optDouble("oilKm", 0.0))
                    showEmergencyNotification(
                        OIL_NOTIF_ID + vid,
                        "PENGINGAT SERVIS OLI 2.000 KM",
                        "$name telah mencapai jarak tempuh $oilKm km. Segera lakukan penggantian oli."
                    )
                }
                state.prevOilAlert = oilAlert
            }
        } finally {
            conn.disconnect()
        }
    }

    private fun triggerFindBikeBeepAsync(vehicleId: Int, token: String?) {
        Thread {
            try {
                val base = resolveBaseUrl()
                val conn = (URL("$base/api/vehicles/$vehicleId/find-bike").openConnection() as HttpURLConnection).apply {
                    requestMethod = "POST"
                    connectTimeout = 4000
                    readTimeout = 4000
                    doOutput = true
                    setRequestProperty("Content-Type", "application/json")
                    if (!token.isNullOrBlank()) {
                        setRequestProperty("Authorization", "Bearer $token")
                    }
                }
                conn.outputStream.use { it.write("{}".toByteArray()) }
                conn.responseCode
                conn.disconnect()
            } catch (_: Exception) {
            }
        }.start()
    }

    private fun isScreenLockedOrOff(): Boolean {
        val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
        val km = getSystemService(Context.KEYGUARD_SERVICE) as KeyguardManager
        return !pm.isInteractive || km.isKeyguardLocked
    }
}
