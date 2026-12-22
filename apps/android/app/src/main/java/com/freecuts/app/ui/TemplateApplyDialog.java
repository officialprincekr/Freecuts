package com.freecuts.app.ui;

import android.app.Dialog;
import android.content.Context;
import android.os.Bundle;
import android.view.View;
import android.widget.AdapterView;
import android.widget.ArrayAdapter;
import android.widget.ListView;

import androidx.annotation.NonNull;

import com.freecuts.app.R;
import com.freecuts.app.model.Template;

import java.util.List;

public class TemplateApplyDialog extends Dialog {

    private final Template template;
    private final List<String> mediaItems;
    private final ApplyListener listener;
    private String selectedMediaId = "";

    public interface ApplyListener {
        void onApply(Template template, String mediaId);
        void onCancel();
    }

    public TemplateApplyDialog(@NonNull Context context, Template template, List<String> mediaItems, ApplyListener listener) {
        super(context);
        this.template = template;
        this.mediaItems = mediaItems;
        this.listener = listener;
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        setContentView(R.layout.dialog_template_apply);

        setTitle(template.name);

        ListView mediaList = findViewById(R.id.mediaList);
        ArrayAdapter<String> adapter = new ArrayAdapter<>(getContext(), android.R.layout.simple_list_item_1, mediaItems);
        mediaList.setAdapter(adapter);

        mediaList.setOnItemClickListener((parent, view, position, id) -> {
            selectedMediaId = mediaItems.get(position);
            findViewById(R.id.btnApply).setEnabled(true);
        });

        findViewById(R.id.btnApply).setOnClickListener(v -> {
            if (!selectedMediaId.isEmpty()) {
                dismiss();
                listener.onApply(template, selectedMediaId);
            }
        });

        findViewById(R.id.btnCancel).setOnClickListener(v -> {
            dismiss();
            listener.onApply(null, null);
        });
    }
}