import { QueryClientProvider } from "@tanstack/react-query";
import { Component, type ErrorInfo, type ReactNode } from "react";
import i18n from "@/i18n";
import { createHashRouter, RouterProvider } from "react-router";
import { makeQueryClient } from "@/lib/queryClient";
import { routes } from "@/router";

const router = createHashRouter(routes);
const queryClient = makeQueryClient();

/** Never a blank window: an error outside the pages (which the router
 * catches) shows a short text and a reload button. */
export class RootBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
  override state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  override componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("GTAForge UI error", error, info.componentStack);
  }
  override render() {
    if (!this.state.failed) return this.props.children;
    return (
      <div role="alert" className="flex h-full flex-col items-center justify-center gap-3 p-6">
        <p className="text-sm text-muted-foreground">{i18n.t("app.crashed")}</p>
        <button
          type="button"
          className="rounded-md bg-primary px-4 py-2 text-sm text-primary-foreground"
          onClick={() => {
            window.location.reload();
          }}
        >
          {i18n.t("app.reload")}
        </button>
      </div>
    );
  }
}

export function App() {
  return (
    <RootBoundary>
      <QueryClientProvider client={queryClient}>
        <RouterProvider router={router} />
      </QueryClientProvider>
    </RootBoundary>
  );
}
