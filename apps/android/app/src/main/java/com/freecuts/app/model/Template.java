package com.freecuts.app.model;

public class Template {
    public final String id;
    public final String name;
    public final String description;
    public final String previewUrl;
    public final String fileUrl;
    public final String expectedHash;
    public final String[] tags;
    public final String[] effects;
    public final String duration;
    public final String resolution;
    public final boolean isDownloaded;
    public String filePath;

    public Template(String id, String name, String description, String previewUrl, String fileUrl, String expectedHash, String[] tags, String[] effects, String duration, String resolution) {
        this.id = id;
        this.name = name;
        this.description = description;
        this.previewUrl = previewUrl;
        this.fileUrl = fileUrl;
        this.expectedHash = expectedHash;
        this.tags = tags;
        this.effects = effects;
        this.duration = duration;
        this.resolution = resolution;
        this.isDownloaded = false;
    }

    public Template(String id, String name, String previewUrl, String filePath) {
        this.id = id;
        this.name = name;
        this.description = "";
        this.previewUrl = previewUrl;
        this.fileUrl = "";
        this.expectedHash = "";
        this.tags = new String[0];
        this.effects = new String[0];
        this.duration = "";
        this.resolution = "";
        this.isDownloaded = true;
        this.filePath = filePath;
    }
}