package com.freecuts.app.ui;

import android.webkit.JavascriptInterface;

public class PreviewBridge {
    private PreviewListener listener;

    public interface PreviewListener {
        void onPreviewLoaded(String templateId, String imageUrl);
        void onPreviewError(String templateId, String error);
    }

    public void setListener(PreviewListener listener) {
        this.listener = listener;
    }

    @JavascriptInterface
    public void loadTemplatePreview(String templateId, String previewUrl) {
        if (listener != null) {
            listener.onPreviewLoaded(templateId, previewUrl);
        }
    }

    @JavascriptInterface
    public void previewFailed(String templateId, String error) {
        if (listener != null) {
            listener.onPreviewError(templateId, error);
        }
    }
}