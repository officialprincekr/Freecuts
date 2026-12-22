package com.freecuts.app.network;

import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

public class ResourceClient {
    private static final String TAG = "ResourceClient";
    private static final int PORT = 5174;
    private static final String BASE_URL = "http://localhost:" + PORT;
    private static final String MANIFEST_PATH = "/api/manifest";
    private static final String RESOURCE_PATH = "/api/resource/{type}/{id}";

    private final ExecutorService executor = Executors.newFixedThreadPool(4);
    private final Handler mainHandler = new Handler(Looper.getMainLooper());
    private final File cacheDir;

    public ResourceClient(File cacheDir) {
        this.cacheDir = cacheDir;
        if (!cacheDir.exists()) {
            cacheDir.mkdirs();
        }
    }

    public void fetchManifest(FetchListener listener) {
        executor.execute(() -> {
            try {
                String url = BASE_URL + MANIFEST_PATH;
                HttpURLConnection conn = (HttpURLConnection) new URL(url).openConnection();
                conn.setRequestMethod("GET");
                conn.setConnectTimeout(5000);
                conn.setReadTimeout(5000);

                int responseCode = conn.getResponseCode();
                if (responseCode == 200) {
                    String response = new String(conn.getInputStream().readAllBytes());
                    mainHandler.post(() -> listener.onSuccess(response));
                } else {
                    mainHandler.post(() -> listener.onError("HTTP " + responseCode));
                }
            } catch (Exception e) {
                mainHandler.post(() -> listener.onError(e.getMessage()));
            }
        });
    }

    public void fetchResource(String type, String id, FetchListener listener) {
        executor.execute(() -> {
            try {
                String url = BASE_URL + RESOURCE_PATH.replace("{type}", type).replace("{id}", id);
                HttpURLConnection conn = (HttpURLConnection) new URL(url).openConnection();
                conn.setRequestMethod("GET");
                conn.setConnectTimeout(10000);
                conn.setReadTimeout(10000);

                int responseCode = conn.getResponseCode();
                if (responseCode == 200) {
                    File cacheFile = new File(cacheDir, type + "/" + id);
                    FileOutputStream fos = new FileOutputStream(cacheFile);
                    InputStream is = conn.getInputStream();
                    byte[] buffer = new byte[4096];
                    int bytesRead;
                    long total = 0;
                    while ((bytesRead = is.read(buffer)) != -1) {
                        fos.write(buffer, 0, bytesRead);
                        total += bytesRead;
                        if (total % 1048576 == 0) { // Progress every 1MB
                            int progress = (int) ((total / (double) conn.getContentLength()) * 100);
                            mainHandler.post(() -> listener.onProgress(progress));
                        }
                    }
                    fos.close();
                    is.close();

                    // Verify hash (simplified for demo - implement full check)
                    String expectedHash = "TODO"; // Get from manifest
                    String actualHash = calculateFileHash(cacheFile);

                    if (!expectedHash.equals(actualHash)) {
                        mainHandler.post(() -> listener.onError("Hash mismatch"));
                        return;
                    }

                    mainHandler.post(() -> listener.onSuccess(cacheFile.getAbsolutePath()));
                } else {
                    mainHandler.post(() -> listener.onError("HTTP " + responseCode));
                }
            } catch (Exception e) {
                mainHandler.post(() -> listener.onError(e.getMessage()));
            }
        });
    }

    private String calculateFileHash(File file) {
        // Implement SHA256 calculation
        return "TODO";
    }

    public interface FetchListener {
        void onSuccess(String result);
        void onError(String error);
        void onProgress(int progress);
    }
}