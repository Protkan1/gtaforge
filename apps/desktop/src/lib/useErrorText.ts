import { useTranslation } from "react-i18next";
import { isCommandError } from "./api";

/** Maps a command error to a localized message (by `code`), with a generic fallback. */
export function useErrorText(): (e: unknown) => string {
  const { t, i18n } = useTranslation();
  return (e) => {
    if (isCommandError(e)) {
      const key = `errors.${e.code}`;
      return i18n.exists(key)
        ? t(key, { message: e.message })
        : t("errors.generic", { message: e.message });
    }
    return t("errors.generic", { message: e instanceof Error ? e.message : String(e) });
  };
}
