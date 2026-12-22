package com.freecuts.app.ui;

import android.view.LayoutInflater;
import android.view.View;
import android.view.ViewGroup;
import android.widget.ImageView;
import android.widget.TextView;

import androidx.annotation.NonNull;
import androidx.recyclerview.widget.RecyclerView;

import com.freecuts.app.R;
import com.squareup.picasso.Picasso;

import org.jetbrains.annotations.NotNull;

import java.util.List;
import java.util.function.Consumer;

public class TemplateAdapter extends RecyclerView.Adapter<TemplateAdapter.TemplateViewHolder> {

    private final List<Template> templates;
    private final Consumer<Template> onClick;

    public TemplateAdapter(List<Template> templates, Consumer<Template> onClick) {
        this.templates = templates;
        this.onClick = onClick;
    }

    @NonNull
    @Override
    public TemplateViewHolder onCreateViewHolder(@NonNull ViewGroup parent, int viewType) {
        View view = LayoutInflater.from(parent.getContext()).inflate(R.layout.item_template, parent, false);
        return new TemplateViewHolder(view);
    }

    @Override
    public void onBindViewHolder(@NonNull TemplateViewHolder holder, int position) {
        Template template = templates.get(position);
        holder.title.setText(template.name);
        holder.downloadIndicator.setVisibility(template.isDownloaded ? View.VISIBLE : View.GONE);
        holder.progressBar.setVisibility(!template.isDownloaded ? View.VISIBLE : View.GONE);

        if (template.previewUrl != null && !template.previewUrl.isEmpty()) {
            Picasso.get()
                .load(template.previewUrl)
                .placeholder(R.drawable.ic_placeholder)
                .error(R.drawable.ic_placeholder)
                .into(holder.thumbnail);
        }

        holder.itemView.setOnClickListener(v -> onClick.accept(template));
    }

    @Override
    public int getItemCount() {
        return templates.size();
    }

    public void updateData(List<Template> newTemplates) {
        templates.clear();
        templates.addAll(newTemplates);
        notifyDataSetChanged();
    }

    static class TemplateViewHolder extends RecyclerView.ViewHolder {
        final TextView title;
        final ImageView thumbnail;
        final View downloadIndicator;
        final View progressBar;

        public TemplateViewHolder(@NonNull View itemView) {
            super(itemView);
            title = itemView.findViewById(R.id.templateTitle);
            thumbnail = itemView.findViewById(R.id.templateThumbnail);
            downloadIndicator = itemView.findViewById(R.id.downloadIndicator);
            progressBar = itemView.findViewById(R.id.downloadProgress);
        }
    }
}
