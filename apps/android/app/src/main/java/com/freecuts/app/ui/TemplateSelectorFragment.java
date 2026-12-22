package com.freecuts.app.ui;

import android.os.Bundle;
import android.view.LayoutInflater;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Toast;

import androidx.annotation.NonNull;
import androidx.annotation.Nullable;
import androidx.fragment.app.Fragment;
import androidx.recyclerview.widget.GridLayoutManager;
import androidx.recyclerview.widget.RecyclerView;

import com.freecuts.app.R;
import com.freecuts.app.databinding.FragmentTemplateSelectorBinding;
import com.freecuts.app.network.ResourceManager;

import org.json.JSONArray;

import java.util.ArrayList;
import java.util.List;

public class TemplateSelectorFragment extends Fragment {

    private FragmentTemplateSelectorBinding binding;
    private TemplateAdapter adapter;
    private ResourceManager resourceManager;
    private List<Template> templates = new ArrayList<>();

    public static TemplateSelectorFragment newInstance() {
        return new TemplateSelectorFragment();
    }

    @Override
    public void onCreate(@Nullable Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        if (getActivity() != null) {
            resourceManager = new ResourceManager(getActivity());
        }
    }

    @Override
    public View onCreateView(@NonNull LayoutInflater inflater, ViewGroup container, Bundle savedInstanceState) {
        binding = FragmentTemplateSelectorBinding.inflate(inflater, container, false);
        return binding.getRoot();
    }

    @Override
    public void onViewCreated(@NonNull View view, @Nullable Bundle savedInstanceState) {
        super.onViewCreated(view, savedInstanceState);

        adapter = new TemplateAdapter(templates, this::onTemplateClick);
        binding.templateList.setAdapter(adapter);
        binding.templateList.setLayoutManager(new GridLayoutManager(requireContext(), 2));

        // Load templates from resource manager
        loadTemplates();

        binding.templateList.addOnScrollListener(new RecyclerView.OnScrollListener() {
            @Override
            public void onScrolled(@NonNull RecyclerView recyclerView, int dx, int dy) {
                super.onScrolled(recyclerView, dx, dy);
                // Load more templates if needed
                if (recyclerView.canScrollVertically(1)) {
                    // User is scrolling down, load next page
                    loadMoreTemplates();
                }
            }
        });
    }

    private void loadTemplates() {
        binding.loading.visibility = View.VISIBLE;
        binding.emptyState.visibility = View.GONE;

        resourceManager.loadManifest();
        templates.clear();

        // Get templates from resource manager
        resourceManager.resourceMap.values().stream()
            .filter(info -> info.type.equals("template"))
            .forEach(info -> {
                Template template = new Template(
                    info.id,
                    info.name,
                    info.previewUrl,
                    info.cacheFile.exists()
                );
                templates.add(template);
            });

        adapter.notifyDataSetChanged();
        binding.loading.visibility = View.GONE;

        if (templates.isEmpty()) {
            binding.emptyState.visibility = View.VISIBLE;
        }
    }

    private void loadMoreTemplates() {
        // Implement pagination if needed
    }

    private void onTemplateClick(Template template) {
        if (!template.isDownloaded) {
            // Download template first
            binding.loading.visibility = View.VISIBLE;
            resourceManager.downloadResource(template.id, new ResourceManager.FetchListener() {
                @Override
                public void onSuccess(String result) {
                    template.isDownloaded = true;
                    template.filePath = result;
                    adapter.notifyItemChanged(templates.indexOf(template));
                    binding.loading.visibility = View.GONE;
                    // Show preview
                    showTemplatePreview(template);
                }

                @Override
                public void onError(String error) {
                    binding.loading.visibility = View.GONE;
                    Toast.makeText(requireContext(), "Download failed: " + error, Toast.LENGTH_SHORT).show();
                }

                @Override
                public void onProgress(int progress) {
                    // Update download progress
                }
            });
        } else {
            // Template already downloaded, show preview
            showTemplatePreview(template);
        }
    }

    private void showTemplatePreview(Template template) {
        // Send template info to WebView via JavaScript interface
        String templateJson = "{\"id\": \"" + template.id + "\", \"name\": \"" + template.name + "\", \"previewUrl\": \"" + template.previewUrl + "\"}";
        binding.templateWebView.evaluateJavascript(
            "if(window.showTemplatePreview)window.showTemplatePreview(" + templateJson + ");",
            null
        );
    }

    public void refreshTemplates() {
        loadTemplates();
    }

    @Override
    public void onDestroyView() {
        super.onDestroyView();
        binding = null;
    }
}
