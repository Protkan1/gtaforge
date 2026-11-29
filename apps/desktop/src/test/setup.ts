import "@testing-library/jest-dom/vitest";
import "@/i18n";

// jsdom has no IntersectionObserver (used by motion's whileInView).
class NoopObserver {
  observe() {
    return undefined;
  }
  unobserve() {
    return undefined;
  }
  disconnect() {
    return undefined;
  }
  takeRecords() {
    return [];
  }
}
if (!("IntersectionObserver" in globalThis)) {
  globalThis.IntersectionObserver = NoopObserver as unknown as typeof IntersectionObserver;
}
