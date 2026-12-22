package com.freecuts.app.network;

import android.content.Context;
import android.net.Uri;
import android.util.Log;

import com.freecuts.app.BuildConfig;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.File;
import java.io.FileInputStream;
import java.security.MessageDigest;
import java.util.HashMap;
import java.util.Map;

public class ResourceManager {
    private static final String TAG = "ResourceManager";
    private static final String MANIFEST_FILE = "manifest.json";
    private static final String CACHE_DIR_NAME = "resource_cache";

    private final Context context;
    private final File cacheDir;
    private Map<String, ResourceInfo> resourceMap = new HashMap<>();
    private long lastManifestCheck = 0;
    private static final long MANIFEST_CHECK_INTERVAL = 60000; // 1 minute

    public static class ResourceInfo {
        public final String id;
        public final String type;
        public final String name;
        public final String url;
        public final String expectedHash;
        public final String previewUrl;
        public final File cacheFile;

        public ResourceInfo(String id, String type, String name, String url, String expectedHash, String previewUrl, File cacheDir) {
            this.id = id;
            this.type = type;
            this.name = name;
            this.url = url;
            this.expectedHash = expectedHash;
            this.previewUrl = previewUrl;
            this.cacheFile = new File(cacheDir, type + "/" + id);
        }
    }

    public ResourceManager(Context context) {
        this.context = context;
        this.cacheDir = new File(context.getFilesDir(), CACHE_DIR_NAME);
        if (!cacheDir.exists()) {
            cacheDir.mkdirs();
        }
    }

    public void loadManifest() {
        long now = System.currentTimeMillis();
        if (now - lastManifestCheck < MANIFEST_CHECK_INTERVAL && !resourceMap.isEmpty()) {
            return; // Don't reload too frequently
        }
        lastManifestCheck = now;

        try {
            File manifestFile = new File(cacheDir, MANIFEST_FILE);
            if (!manifestFile.exists()) {
                // Download fresh manifest
                ResourceClient client = new ResourceClient(cacheDir);
                client.fetchManifest(new ResourceClient.FetchListener() {
                    @Override
                    public void onSuccess(String manifestJson) {
                        parseAndSaveManifest(manifestJson);
                    }
                    @Override
                    public void onError(String error) {
                        Log.e(TAG, "Manifest fetch failed: " + error);
                    }
                    @Override
                    public void onProgress(int progress) {}
                });
                return;
            }

            // Parse existing manifest
            FileInputStream fis = new FileInputStream(manifestFile);
            byte[] data = fis.readAllBytes();
            fis.close();
            String manifestJson = new String(data);
            parseAndSaveManifest(manifestJson);
        } catch (Exception e) {
            Log.e(TAG, "Manifest load error: " + e.getMessage());
        }
    }

    private void parseAndSaveManifest(String manifestJson) {
        try {
            JSONObject manifest = new JSONObject(manifestJson);
            JSONArray resources = manifest.getJSONArray("resources");
            resourceMap.clear();

            for (int i = 0; i < resources.length(); i++) {
                JSONObject res = resources.getJSONObject(i);
                String id = res.getString("id");
                String type = res.getString("type");
                String name = res.getString("name");
                String url = res.getString("url");
                String expectedHash = res.optString("expectedHash", "");
                String previewUrl = res.optString("previewUrl", "");
                ResourceInfo info = new ResourceInfo(id, type, name, url, expectedHash, previewUrl, cacheDir);
                resourceMap.put(id, info);
                // Save manifest to cache
                File manifestFile = new File(cacheDir, MANIFEST_FILE);
                if (!manifestFile.exists() || !manifestFile.canWrite()) {
                    manifestFile.createNewFile();
                }
                FileOutputStream fos = new FileOutputStream(manifestFile);
                fos.write(manifestJson.getBytes());
                fos.close();
            }
        } catch (Exception e) {
            Log.e(TAG, "Manifest parse error: " + e.getMessage());
        }
    }

    public ResourceInfo getResource(String id) {
        return resourceMap.get(id);
    }

    public boolean isResourceCached(String id) {
        ResourceInfo info = resourceMap.get(id);
        return info != null && info.cacheFile.exists();
    }

    public String getPreviewUrl(String id) {
        ResourceInfo info = resourceMap.get(id);
        return info != null ? info.previewUrl : null;
    }

    public String calculateFileHash(File file) {
        try {
            MessageDigest digest = MessageDigest.getInstance("SHA-256");
            FileInputStream fis = new FileInputStream(file);
            byte[] buffer = new byte[8192];
            int bytesRead;
            while ((bytesRead = fis.read(buffer)) != -1) {
                digest.update(buffer, 0, bytesRead);
            }
            fis.close();
            byte[] hashBytes = digest.digest();
            StringBuilder hex = new StringBuilder();
            for (byte b : hashBytes) {
                String hexByte = Integer.toHexString(0xff & b);
                if (hexByte.length() == 1) hexByte = "0" + hexByte;
                hex.append(hexByte);
            }
            return hex.toString();
        } catch (Exception e) {
            Log.e(TAG, "Hash calculation error: " + e.getMessage());
            return "";
        }
    }

    public void downloadResource(String id, ResourceClient.FetchListener listener) {
        ResourceInfo info = resourceMap.get(id);
        if (info == null) {
            listener.onError("Resource not found");
            return;
        }
        ResourceClient client = new ResourceClient(cacheDir);
        client.fetchResource(info.type, id, new ResourceClient.FetchListener() {
            @Override
            public void onSuccess(String result) {
                // Verify hash
                File file = new File(result);
                String actualHash = calculateFileHash(file);
                if (!info.expectedHash.equals(actualHash)) {
                    listener.onError("Hash mismatch");
                    file.delete();
                    return;
                }
                listener.onSuccess(result);
            }
            @Override
            public void onError(String error) {
                listener.onError(error);
            }
            @Override
            public void onProgress(int progress) {
                listener.onProgress(progress);
            }
        });
    }
}