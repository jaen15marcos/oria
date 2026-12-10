import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ToastProvider, useToast } from "./Toast";
import css from "./Toast.css?raw";

it("stands on the overlay surface, which no bar or card shares in dark", () => {
  expect(css).toContain("  background: var(--color-overlay);\n");
  expect(css).not.toContain("secondary-grouped-background");
});

const undo = vi.fn();

function Trigger() {
  const toast = useToast();
  return (
    <>
      <button
        type="button"
        onClick={() => toast({ message: "Application approved" })}
      >
        Approve
      </button>
      <button
        type="button"
        onClick={() =>
          toast({
            message: "Match hidden",
            action: { label: "Undo", onClick: undo },
          })
        }
      >
        Hide
      </button>
    </>
  );
}

beforeEach(() => {
  vi.useFakeTimers();
  undo.mockClear();
  render(
    <ToastProvider>
      <Trigger />
    </ToastProvider>,
  );
});
afterEach(() => vi.useRealTimers());

const show = (name: string) =>
  fireEvent.click(screen.getByRole("button", { name }));
const wait = (ms: number) => act(() => vi.advanceTimersByTime(ms));

it("announces the message in a polite live region that exists before the toast", () => {
  const region = screen.getByRole("status");
  expect(region.getAttribute("aria-live")).toBe("polite");
  expect(region.textContent).toBe("");
  show("Approve");
  expect(region.textContent).toBe("Application approved");
});

it("leaves on its own after 4 seconds", () => {
  show("Approve");
  wait(3999);
  expect(screen.queryByText("Application approved")).not.toBeNull();
  wait(1);
  expect(screen.queryByText("Application approved")).toBeNull();
});

it("stays while hovered or focused, then leaves 4 seconds after", () => {
  show("Hide");
  const toast = screen.getByText("Match hidden").parentElement as HTMLElement;
  fireEvent.mouseEnter(toast);
  wait(10_000);
  expect(screen.queryByText("Match hidden")).not.toBeNull();
  fireEvent.mouseLeave(toast);
  fireEvent.focus(screen.getByRole("button", { name: "Undo" }));
  wait(10_000);
  expect(screen.queryByText("Match hidden")).not.toBeNull();
  fireEvent.blur(screen.getByRole("button", { name: "Undo" }));
  wait(4000);
  expect(screen.queryByText("Match hidden")).toBeNull();
});

it("hover and focus hold separately: leaving one does not release the other", () => {
  show("Hide");
  const toast = screen.getByText("Match hidden").parentElement as HTMLElement;
  const action = screen.getByRole("button", { name: "Undo" });

  fireEvent.focus(action);
  fireEvent.mouseEnter(toast);
  fireEvent.mouseLeave(toast); // the focus is still on the action
  wait(10_000);
  expect(screen.queryByText("Match hidden")).not.toBeNull();

  fireEvent.mouseEnter(toast);
  fireEvent.blur(action); // the pointer is still on the toast
  wait(10_000);
  expect(screen.queryByText("Match hidden")).not.toBeNull();

  fireEvent.mouseLeave(toast);
  wait(4000);
  expect(screen.queryByText("Match hidden")).toBeNull();
});

it("a hold on one toast does not carry over to the next", () => {
  show("Hide");
  fireEvent.mouseEnter(
    screen.getByText("Match hidden").parentElement as HTMLElement,
  );
  fireEvent.focus(screen.getByRole("button", { name: "Undo" }));
  show("Approve");
  wait(4000);
  expect(screen.queryByText("Application approved")).toBeNull();
});

it("has at most one action, which runs and dismisses the toast", () => {
  show("Approve");
  expect(screen.getByRole("status").querySelectorAll("button")).toHaveLength(0);
  show("Hide");
  const actions = screen.getByRole("status").querySelectorAll("button");
  expect(actions).toHaveLength(1);
  fireEvent.click(actions[0] as Element);
  expect(undo).toHaveBeenCalledTimes(1);
  expect(screen.queryByText("Match hidden")).toBeNull();
});

it("an action may show a toast of its own", () => {
  undo.mockImplementationOnce(() => show("Approve"));
  show("Hide");
  fireEvent.click(screen.getByRole("button", { name: "Undo" }));
  expect(screen.getByRole("status").textContent).toBe("Application approved");
});

it("a new toast replaces the old one and gets its own 4 seconds", () => {
  show("Approve");
  wait(3000);
  show("Hide");
  expect(screen.queryByText("Application approved")).toBeNull();
  wait(3000);
  expect(screen.queryByText("Match hidden")).not.toBeNull();
  wait(1000);
  expect(screen.queryByText("Match hidden")).toBeNull();
});

it("useToast outside a provider says what is missing", () => {
  const quiet = vi.spyOn(console, "error").mockImplementation(() => undefined);
  expect(() => render(<Trigger />)).toThrow("ToastProvider");
  quiet.mockRestore();
});
