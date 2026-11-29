import { QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { NAV_ITEMS } from "@/components/nav";
import { makeQueryClient } from "@/lib/queryClient";
import { routes } from "@/router";
import i18n from "@/i18n";
import { useSettings } from "@/store/settings";

function renderAt(path: string) {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  return render(
    <QueryClientProvider client={makeQueryClient()}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
}

afterEach(async () => {
  await act(() => i18n.changeLanguage("tr"));
});

describe("app shell", () => {
  it("renders every nav item in Turkish by default", () => {
    renderAt("/");
    for (const item of NAV_ITEMS) {
      expect(screen.getByRole("link", { name: i18n.t(item.key) })).toBeInTheDocument();
    }
    expect(screen.getByRole("link", { name: "Kurulum" })).toBeInTheDocument();
  });

  it.each(["/", "/installed", "/packs", "/doctor", "/settings", "/about"])(
    "shows both safety reminders on %s",
    (path) => {
      renderAt(path);
      const note = screen.getByRole("note", { name: "safety" });
      expect(note).toHaveTextContent("GTA Online");
      expect(note).toHaveTextContent("Geri Al");
    },
  );

  it("switches the UI to English", async () => {
    renderAt("/settings");
    await act(async () => {
      screen.getByRole("radio", { name: "English" }).click();
      await Promise.resolve();
    });
    expect(screen.getByRole("link", { name: "Install" })).toBeInTheDocument();
    expect(screen.getByRole("note", { name: "safety" })).toHaveTextContent("story mode only");
  });

  it("remembers the reduce-animations setting", () => {
    renderAt("/settings");
    const box = screen.getByRole("checkbox", { name: "Animasyonları azalt" });
    expect(box).not.toBeChecked();
    act(() => {
      box.click();
    });
    expect(box).toBeChecked();
    expect(useSettings.getState().reduceMotion).toBe(true);
    act(() => {
      useSettings.getState().setReduceMotion(false);
    });
  });

  it("doctor shows a friendly error outside the desktop app", async () => {
    renderAt("/doctor");
    expect(await screen.findByRole("alert")).toHaveTextContent("masaüstü uygulamasında");
  });
});
