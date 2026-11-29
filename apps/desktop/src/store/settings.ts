import { create } from "zustand";
import { persist } from "zustand/middleware";
import { DEFAULT_LANGUAGE, type Language } from "@/i18n";

interface SettingsState {
  language: Language;
  setLanguage: (language: Language) => void;
  /** "Animasyonları azalt": all transitions become instant. */
  reduceMotion: boolean;
  setReduceMotion: (on: boolean) => void;
}

export const useSettings = create<SettingsState>()(
  persist(
    (set) => ({
      language: DEFAULT_LANGUAGE,
      setLanguage: (language) => {
        set({ language });
      },
      reduceMotion: false,
      setReduceMotion: (reduceMotion) => {
        set({ reduceMotion });
      },
    }),
    { name: "gtaforge.settings", version: 1 },
  ),
);
