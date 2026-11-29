import { create } from "zustand";

export interface Toast {
  id: number;
  text: string;
}

interface ToastState {
  toasts: Toast[];
  show: (text: string) => void;
  dismiss: (id: number) => void;
}

let next = 1;

/** Short-lived notices ("Kopyalandı …"). */
export const useToasts = create<ToastState>()((set, get) => ({
  toasts: [],
  show: (text) => {
    const id = next++;
    set({ toasts: [...get().toasts.slice(-2), { id, text }] });
    setTimeout(() => {
      get().dismiss(id);
    }, 3200);
  },
  dismiss: (id) => {
    set({ toasts: get().toasts.filter((t) => t.id !== id) });
  },
}));
