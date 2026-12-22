package com.freecuts.app.ui;

import android.content.Intent;
import android.os.Bundle;
import android.view.View;
import android.widget.AdapterView;
import android.widget.ArrayAdapter;
import android.widget.ListView;

import androidx.annotation.Nullable;
import androidx.appcompat.app.AppCompatActivity;

import com.freecuts.app.R;
import com.freecuts.app.model.Template;
import com.freecuts.app.network.ResourceManager;

import org.json.JSONArray;

import java.util.ArrayList;
import java.util.List;

public class TemplateSelectorActivity extends AppCompatActivity {

    private ListView templateList;
    private ResourceManager resourceManager;
    private List<Template> templates = new ArrayList<>();

    @Override
    protected void onCreate(@Nullable Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        setContentView(R.layout.activity_template_selector);

        templateList = findViewById(R.id.templateList);
        resourceManager = new ResourceManager(this);

        // Load templates from Freecuts catalog
        loadFreecutsTemplates();

        templateList.setOnItemClickListener((parent, view, position, id) -> {
            Template template = templates.get(position);
            // Return template to MainActivity
            Intent result = new Intent();
            result.putExtra("template_id", template.id);
            setResult(RESULT_OK, result);
            finish();
        });
    }

    private void loadFreecutsTemplates() {
        resourceManager.loadManifest();
        templates.clear();

        // Get templates from resource manager
        resourceManager.resourceMap.values().stream()
            .filter(info -> info.type.equals("template"))
            .forEach(info -> {
                Template template = new Template(
                    info.id, info.name, "", info.previewUrl, "", "", new String[0], new String[0], "", ""
                );
                templates.add(template);
            });

        ArrayAdapter<String> adapter = new ArrayAdapter<>(this, android.R.layout.simple_list_item_1,
            templates.stream().map(t -> t.name).toArray(String[]::new));
        templateList.setAdapter(adapter);

        if (templates.isEmpty()) {
            templateList.setVisibility(View.GONE);
            findViewById(R.id.emptyState).setVisibility(View.VISIBLE);
        }
    }
}