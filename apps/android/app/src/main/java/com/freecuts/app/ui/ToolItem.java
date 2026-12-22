package com.freecuts.app.ui;

public class ToolItem {
    public final String id;
    public final String label;
    public final String description;
    public final int iconRes;

    public ToolItem(String id, String label, String description, int iconRes) {
        this.id = id;
        this.label = label;
        this.description = description;
        this.iconRes = iconRes;
    }
}