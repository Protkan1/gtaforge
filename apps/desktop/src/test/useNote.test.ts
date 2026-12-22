import { renderHook } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import i18n from "@/i18n";
import { useNote } from "@/lib/useNote";

afterEach(async () => {
  await i18n.changeLanguage("tr");
});

it("a known issue is read in the language of the app", async () => {
  const issue = { code: "known_issue", args: ["oyunu kapatıyor", "test", "closes the game"] };
  const ped = { code: "ped_known_issue", args: ["donuyor", "freezes"] };
  await i18n.changeLanguage("tr");
  const tr = renderHook(() => useNote()).result.current;
  expect(tr("compatReason", issue)).toBe("Bilinen sorun: oyunu kapatıyor.");
  expect(tr("warning", ped)).toContain("donuyor.");
  await i18n.changeLanguage("en");
  const en = renderHook(() => useNote()).result.current;
  expect(en("compatReason", issue)).toBe("Known issue: closes the game.");
  expect(en("warning", ped)).toContain("freezes.");
});
