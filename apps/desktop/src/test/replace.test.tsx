import { fireEvent, render, screen, within } from "@testing-library/react";
import { ReplaceConflicts } from "@/components/ReplaceConflicts";
import type { ReplaceConflict } from "@/lib/api";

const conflict: ReplaceConflict = {
  model: "adder",
  category: "vehicle",
  files: ["adder.yft", "adder.ytd"],
  newParts: [{ modId: "n1", modName: "Adder B", partIndex: 0 }],
  installed: [{ modId: "a1", modName: "Adder A", partIndex: 0 }],
  answerKey: "variant:replace:adder:winner",
  keepInstalled: false,
};

describe("replace conflicts (M5a)", () => {
  it("shows both mods and stores the user's choice", () => {
    const onChoose = vi.fn();
    render(<ReplaceConflicts conflicts={[conflict]} busy={false} onChoose={onChoose} />);
    const box = screen.getByTestId("replace-conflicts");
    expect(within(box).getByText("adder")).toBeInTheDocument();
    expect(within(box).getByText(/Adder A/)).toBeInTheDocument();
    expect(within(box).getByText(/Adder B/)).toBeInTheDocument();
    expect(within(box).getByRole("button", { name: "Yeni modu kullan" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    fireEvent.click(within(box).getByRole("button", { name: "Kuruluyu koru" }));
    expect(onChoose).toHaveBeenCalledWith(conflict, "keep");
  });

  it("a conflict inside the batch has no choice (the later mod wins)", () => {
    render(
      <ReplaceConflicts
        conflicts={[{ ...conflict, installed: [] }]}
        busy={false}
        onChoose={vi.fn()}
      />,
    );
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it("shows nothing without conflicts", () => {
    const { container } = render(
      <ReplaceConflicts conflicts={[]} busy={false} onChoose={vi.fn()} />,
    );
    expect(container).toBeEmptyDOMElement();
  });
});
