/**
 * Remembers whether the user is using the mouse or the keyboard and puts
 * it on <html data-input="…">. The focus ring is shown only for keyboard
 * navigation (index.css), whatever the webview's own :focus-visible
 * heuristics decide after a click.
 */
const NAV_KEYS = new Set(["Tab", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Home", "End"]);

export function trackInputMode(root: HTMLElement = document.documentElement): () => void {
  const mouse = () => {
    root.dataset.input = "mouse";
  };
  const key = (e: KeyboardEvent) => {
    if (NAV_KEYS.has(e.key)) root.dataset.input = "keyboard";
  };
  root.dataset.input = "mouse";
  window.addEventListener("pointerdown", mouse, true);
  window.addEventListener("keydown", key, true);
  return () => {
    window.removeEventListener("pointerdown", mouse, true);
    window.removeEventListener("keydown", key, true);
  };
}
