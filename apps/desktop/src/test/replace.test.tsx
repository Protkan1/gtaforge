import { QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { ReplaceConflicts } from "@/components/ReplaceConflicts";
import { ReplacedFiles } from "@/components/ReplacedFiles";
import type { ReplaceConflict, ReplacedModel } from "@/lib/api";
import { makeQueryClient } from "@/lib/queryClient";

const api = vi.hoisted(() => ({
  modsReplaced: vi.fn(),
  modsReplaceWinner: vi.fn(),
}));

vi.mock("@/lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/api")>();
  return { ...actual, api };
});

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

describe("replaced game files in the Garage (M5a)", () => {
  const models: ReplacedModel[] = [
    {
      model: "adder",
      category: "vehicle",
      parts: [
        {
          modId: "a1",
          modName: "Adder A",
          partIndex: 0,
          category: "vehicle",
          model: "adder",
          folder: "lml/gtaforge_rep_adder",
          targets: ["adder.yft"],
          priority: 1,
        },
        {
          modId: "b1",
          modName: "Adder B",
          partIndex: 0,
          category: "vehicle",
          model: "adder",
          folder: "lml/gtaforge_rep_adder_",
          targets: ["adder.yft"],
          priority: 2,
        },
      ],
    },
  ];

  it("marks the last one as used and makes another the winner", async () => {
    api.modsReplaced.mockResolvedValue(models);
    api.modsReplaceWinner.mockResolvedValue(null);
    render(
      <QueryClientProvider client={makeQueryClient()}>
        <ReplacedFiles />
      </QueryClientProvider>,
    );
    const section = await screen.findByTestId("replaced-files");
    const [, winner, other] = within(section).getAllByRole("listitem");
    if (!winner || !other) throw new Error("rows missing");
    expect(winner).toHaveTextContent("Adder B");
    expect(winner).toHaveTextContent("Oyunda kullanılıyor");
    fireEvent.click(within(other).getByRole("button", { name: "Oyunda bunu kullan" }));
    await waitFor(() => {
      expect(api.modsReplaceWinner).toHaveBeenCalledWith("a1", 0);
    });
    expect(await screen.findByRole("status")).toHaveTextContent("Adder A");
  });

  it("is hidden when nothing is replaced", async () => {
    api.modsReplaced.mockResolvedValue([]);
    render(
      <QueryClientProvider client={makeQueryClient()}>
        <ReplacedFiles />
      </QueryClientProvider>,
    );
    await waitFor(() => {
      expect(api.modsReplaced).toHaveBeenCalled();
    });
    expect(screen.queryByTestId("replaced-files")).not.toBeInTheDocument();
  });
});
