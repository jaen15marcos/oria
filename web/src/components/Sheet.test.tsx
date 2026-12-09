import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useState } from "react";
import { expect, it } from "vitest";
import { FullScreenCover, Sheet } from "./Sheet";

function Opener({ Kind }: { Kind: typeof Sheet }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Open
      </button>
      <Kind open={open} onOpenChange={setOpen} title="Edit answer">
        <p>Body</p>
      </Kind>
    </>
  );
}

const kinds = [
  ["sheet", Sheet],
  ["full-screen cover", FullScreenCover],
] as const;

function open() {
  const opener = screen.getByRole("button", { name: "Open" });
  opener.focus();
  fireEvent.click(opener);
  return opener;
}

const closed = () =>
  waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

it.each(kinds)(
  "the %s opens as a dialog named by its title, with focus inside",
  async (_, Kind) => {
    render(<Opener Kind={Kind} />);
    expect(screen.queryByRole("dialog")).toBeNull();
    open();
    const dialog = screen.getByRole("dialog", { name: "Edit answer" });
    expect(dialog.textContent).toContain("Body");
    await waitFor(() =>
      expect(dialog.contains(document.activeElement)).toBe(true),
    );
  },
);

it.each(kinds)(
  "the %s closes on Escape and returns focus to the opener",
  async (_, Kind) => {
    render(<Opener Kind={Kind} />);
    const opener = open();
    fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
    await closed();
    await waitFor(() => expect(document.activeElement).toBe(opener));
  },
);

it.each(kinds)("the %s closes on the close button", async (_, Kind) => {
  render(<Opener Kind={Kind} />);
  open();
  fireEvent.click(screen.getByRole("button", { name: "Close" }));
  await closed();
});

it("the sheet closes on the dimmed area and has a grabber; the cover has neither", async () => {
  const { unmount } = render(<Opener Kind={Sheet} />);
  open();
  expect(document.querySelector(".sheet-grabber")).not.toBeNull();
  const scrim = document.querySelector(".sheet-scrim");
  expect(scrim).not.toBeNull();
  // Radix starts listening one tick after the sheet mounts, and acts when the press completes.
  await waitFor(() => {
    fireEvent.pointerDown(scrim as Element);
    fireEvent.click(scrim as Element);
    expect(screen.queryByRole("dialog")).toBeNull();
  });
  unmount();

  render(<Opener Kind={FullScreenCover} />);
  open();
  expect(document.querySelector(".sheet-grabber")).toBeNull();
  expect(document.querySelector(".sheet-scrim")).toBeNull();
});
