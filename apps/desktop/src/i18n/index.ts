import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import en from "./locales/en.json";
import tr from "./locales/tr.json";

export const LANGUAGES = ["tr", "en"] as const;
export type Language = (typeof LANGUAGES)[number];
export const DEFAULT_LANGUAGE: Language = "tr";

export const resources = {
  tr: { translation: tr },
  en: { translation: en },
} as const;

function storedLanguage(): Language {
  try {
    const raw = localStorage.getItem("gtaforge.settings");
    const lang: unknown = raw
      ? (JSON.parse(raw) as { state?: { language?: unknown } }).state?.language
      : undefined;
    return LANGUAGES.includes(lang as Language) ? (lang as Language) : DEFAULT_LANGUAGE;
  } catch {
    return DEFAULT_LANGUAGE;
  }
}

void i18n.use(initReactI18next).init({
  resources,
  lng: storedLanguage(),
  fallbackLng: DEFAULT_LANGUAGE,
  supportedLngs: LANGUAGES,
  interpolation: { escapeValue: false }, // React already escapes
  returnNull: false,
});

i18n.on("languageChanged", (lng) => {
  document.documentElement.lang = lng;
});

export default i18n;
