import { trackInputMode } from "@/lib/focusMode";

describe("trackInputMode", () => {
  it("switches between mouse and keyboard", () => {
    const stop = trackInputMode();
    const html = document.documentElement;
    expect(html.dataset.input).toBe("mouse");
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Tab" }));
    expect(html.dataset.input).toBe("keyboard");
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "a" }));
    expect(html.dataset.input).toBe("keyboard");
    window.dispatchEvent(new Event("pointerdown"));
    expect(html.dataset.input).toBe("mouse");
    stop();
  });
});
