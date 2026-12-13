import { render, screen } from "@testing-library/react";
import { RootBoundary } from "@/App";

function Broken(): never {
  throw new Error("boom");
}

describe("RootBoundary", () => {
  it("shows a reload button instead of a blank window", () => {
    const spy = vi.spyOn(console, "error").mockImplementation(() => undefined);
    render(
      <RootBoundary>
        <Broken />
      </RootBoundary>,
    );
    expect(screen.getByRole("alert")).toHaveTextContent("Kurulumların etkilenmedi");
    expect(screen.getByRole("button", { name: "Yeniden yükle" })).toBeInTheDocument();
    spy.mockRestore();
  });
});
