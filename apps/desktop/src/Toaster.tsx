import { useEffect, useState } from "react";
import { dismissToast, subscribeToasts, type ToastMsg } from "./toast";

/** Renders the active toasts. Tapping one dismisses it. */
export function Toaster() {
  const [items, setItems] = useState<ToastMsg[]>([]);
  useEffect(() => subscribeToasts(setItems), []);
  return (
    <div className="toaster" role="status" aria-live="polite">
      {items.map((t) => (
        <button key={t.id} type="button" className="toast" onClick={() => dismissToast(t.id)}>
          {t.text}
        </button>
      ))}
    </div>
  );
}
