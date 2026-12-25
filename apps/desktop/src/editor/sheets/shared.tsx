import { Icon } from "../../icons";
import type { ClipTemplate } from "../model";

/** Timeline selection: which track/clip is active. */
export interface Selection {
  trackId: number;
  clipId: number;
}

/** Shared sheet header: title on the left, explicit close on the right. */
export function SheetHeader({
  title,
  icon,
  onClose,
}: {
  title: string;
  icon?: string;
  onClose: () => void;
}) {
  return (
    <div className="sheet-head">
      <strong>
        {icon && <Icon name={icon} size={16} />} {title}
      </strong>
      <button type="button" className="icon-btn" aria-label="Close sheet" onClick={onClose}>
        <Icon name="close" size={16} />
      </button>
    </div>
  );
}

const CLIP_TEMPLATES_KEY = "freecuts.clipTemplates.v1";

export function loadClipTemplates(): ClipTemplate[] {
  try {
    const raw = localStorage.getItem(CLIP_TEMPLATES_KEY);
    const parsed = raw ? (JSON.parse(raw) as ClipTemplate[]) : [];
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

export function saveClipTemplates(templates: ClipTemplate[]): void {
  try {
    localStorage.setItem(CLIP_TEMPLATES_KEY, JSON.stringify(templates));
  } catch {
    // Storage is optional.
  }
}
