// Tiny toast store: any module can call toast("...") and the <Toaster />
// mounted in main.tsx shows it briefly. No dependencies, no context tree.

export interface ToastMsg {
  id: number;
  text: string;
}

type Listener = (toasts: ToastMsg[]) => void;

let toasts: ToastMsg[] = [];
let nextId = 1;
const listeners = new Set<Listener>();

function emit(): void {
  for (const listener of listeners) listener(toasts);
}

/** Shows a short message. Repeated calls stack, newest at the bottom. */
export function toast(text: string): void {
  const id = nextId++;
  toasts = [...toasts, { id, text }];
  emit();
  setTimeout(() => dismissToast(id), 2600);
}

export function dismissToast(id: number): void {
  toasts = toasts.filter((t) => t.id !== id);
  emit();
}

export function subscribeToasts(listener: Listener): () => void {
  listeners.add(listener);
  listener(toasts);
  return () => {
    listeners.delete(listener);
  };
}
