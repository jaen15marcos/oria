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

it("rises from the bottom on a phone; from tablet width a sheet fades in place, a cover still rises", () => {
  const root = document.documentElement;
  const entering = () => {
    open();
    const style = screen.getByRole("dialog").style;
    return { opacity: style.opacity, transform: style.transform };
  };
  const { unmount } = render(<Opener Kind={Sheet} />);
  expect(entering()).toEqual({
    opacity: "1",
    transform: "translateY(100%)",
  });
  unmount();

  root.style.setProperty("--sheet-form", "1");
  root.style.setProperty("--scale-enter", "0.96");
  try {
    const wide = render(<Opener Kind={Sheet} />);
    const faded = entering();
    expect(Number(faded.opacity)).toBeLessThan(0.1);
    expect(faded.transform).toBe("scale(0.96)");
    wide.unmount();
    render(<Opener Kind={FullScreenCover} />);
    expect(entering().transform).toBe("translateY(100%)");
  } finally {
    root.style.removeProperty("--sheet-form");
    root.style.removeProperty("--scale-enter");
  }
});

// The server's content security policy (crates/http/src/headers.rs) allows inline <style>
// elements for one reason: the scroll lock below, which comes with each overlay's
// Dialog.Overlay (the sheet's dimmed scrim, the cover's colourless backdrop). When this fails
// because the library no longer adds a style element, take 'unsafe-inline' out of
// style-src-elem there.
it.each(kinds)(
  "the open %s locks the page's scroll with a style element added at run time",
  async (_, Kind) => {
    render(<Opener Kind={Kind} />);
    const locks = () =>
      [...document.querySelectorAll("style")].filter((style) =>
        style.textContent.includes("overflow: hidden"),
      );
    expect(locks()).toHaveLength(0);
    open();
    await waitFor(() => expect(locks()).toHaveLength(1));
    fireEvent.keyDown(document.activeElement ?? document.body, {
      key: "Escape",
    });
    await closed();
    await waitFor(() => expect(locks()).toHaveLength(0));
  },
);
