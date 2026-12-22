package com.freecuts.app.service;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.Service;
import android.content.Intent;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;
import androidx.core.app.NotificationCompat;

import com.freecuts.app.R;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

public class RenderService extends Service {
    private static final String TAG = "RenderService";
    private static final int NOTIFICATION_ID = 1001;
    private ExecutorService executor = Executors.newSingleThreadExecutor();
    private volatile boolean isRunning = false;
    private PowerManager.WakeLock wakeLock;

    @Override
    public void onCreate() {
        super.onCreate();
        // Keep CPU awake during render
        PowerManager powerManager = (PowerManager) getSystemService(Context.POWER_SERVICE);
        wakeLock = powerManager.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "RenderService:wakeLock");
        wakeLock.acquire();

        // Show notification
        NotificationManager nm = (NotificationManager) getSystemService(Context.NOTIFICATION_SERVICE);
        NotificationChannel channel = new NotificationChannel(
            "render_channel", "Render Service", NotificationManager.IMPORTANCE_LOW);
        nm.createNotificationChannel(channel);
        Notification notification = new NotificationCompat.Builder(this, "render_channel")
            .setContentTitle("Rendering video...")
            .setContentText("Please wait")
            .setSmallIcon(R.drawable.ic_render)
            .setOngoing(true)
            .build();
        startForeground(NOTIFICATION_ID, notification);
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        if (intent == null) return START_NOT_STICKY;

        String action = intent.getStringExtra("action");
        if (action == null) return START_NOT_STICKY;

        isRunning = true;

        switch (action) {
            case "render":
                String projectId = intent.getStringExtra("projectId");
                String outputPath = intent.getStringExtra("outputPath");
                executor.execute(() -> renderProject(projectId, outputPath));
                break;
            case "export":
                String format = intent.getStringExtra("format");
                String resolution = intent.getStringExtra("resolution");
                executor.execute(() -> exportProject(format, resolution));
                break;
        }

        return START_NOT_STICKY;
    }

    private void renderProject(String projectId, String outputPath) {
        try {
            // Call Freecuts CLI via JNI or process
            // For demo: simulate render
            Thread.sleep(3000);
            // In real implementation: call freecuts render command
            // String[] cmd = {"freecuts", "render", "--input", projectId, "--output", outputPath};
            // Runtime.getRuntime().exec(cmd);

            // Notify completion
            sendBroadcast(new Intent("render_complete")
                .putExtra("outputPath", outputPath));
        } catch (Exception e) {
            e.printStackTrace();
        } finally {
            isRunning = false;
            stopSelf();
        }
    }

    private void exportProject(String format, String resolution) {
        try {
            Thread.sleep(2000);
            // Export logic here
            sendBroadcast(new Intent("export_complete")
                .putExtra("format", format)
                .putExtra("resolution", resolution));
        } catch (Exception e) {
            e.printStackTrace();
        } finally {
            isRunning = false;
            stopSelf();
        }
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    @Override
    public void onDestroy() {
        super.onDestroy();
        if (wakeLock != null && wakeLock.isHeld()) {
            wakeLock.release();
        }
        executor.shutdownNow();
    }
}