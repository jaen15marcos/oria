import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { ToastProvider } from "./components/Toast";
import { Gallery } from "./Gallery";

beforeEach(() => {
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      observe() {}
      disconnect() {}
    },
  );
  render(
    <ToastProvider>
      <Gallery />
    </ToastProvider>,
  );
});

const click = (name: string) =>
  fireEvent.click(screen.getByRole("button", { name }));

it("shows every first component of spec 10.3 under a heading with its name", () => {
  const names = screen
    .getAllByRole("heading", { level: 2 })
    .map((heading) => heading.textContent);
  for (const name of [
    "Navigation bar",
    "Tab bar and sidebar",
    "Grouped list",
    "Sheet and full-screen cover",
    "Segmented control",
    "Buttons",
    "Text field",
    "Searchable picker",
    "Question card",
    "Progress ring",
    "Toast",
    "Skeleton",
    "Empty state",
  ]) {
    expect(names).toContain(name);
  }
  // Each is really on the page, not only named.
  expect(
    screen.getByRole("heading", { level: 1, name: "Components" }),
  ).toBeTruthy();
  expect(screen.getByRole("navigation", { name: "Gallery" })).toBeTruthy();
  expect(screen.getByRole("list", { name: "Applications" })).toBeTruthy();
  expect(screen.getAllByRole("radiogroup").length).toBeGreaterThanOrEqual(3);
  // One primary action on the page, and the page keeps its own title.
  expect(
    screen
      .getAllByRole("button")
      .filter((button) => button.className.includes("button-primary"))
      .map((button) => button.textContent),
  ).toEqual(["Continue"]);
  expect(document.querySelector("title")).toBeNull();
  // Each example is a section under an h2; what a component titles inside it is an h3.
  expect(
    screen
      .getAllByRole("heading", { level: 3 })
      .map((heading) => heading.textContent),
  ).toEqual([
    "Step 1 of 10Where are you in your search?",
    "Applications",
    "Settings",
    "No applications yet",
  ]);
  expect(screen.getByLabelText("Application email")).toBeTruthy();
  expect(screen.getByRole("combobox", { name: "Role" })).toBeTruthy();
  expect(screen.getByRole("heading", { name: /Step 1 of 10/ })).toBeTruthy();
  expect(
    screen.getByRole("progressbar", { name: "Applications approved today" }),
  ).toBeTruthy();
  expect(
    screen.getByRole("status", { name: "Loading applications" }),
  ).toBeTruthy();
  expect(
    screen.getByRole("heading", { name: "No applications yet" }),
  ).toBeTruthy();
});

it("the Appearance control forces a theme on the document, or follows the system", () => {
  const root = document.documentElement;
  const choose = (name: string) =>
    fireEvent.click(screen.getByRole("radio", { name }));
  expect(screen.getByRole("radiogroup", { name: "Appearance" })).toBeTruthy();
  expect(root.dataset.theme).toBeUndefined();
  choose("Dark");
  expect(root.dataset.theme).toBe("dark");
  choose("Light");
  expect(root.dataset.theme).toBe("light");
  choose("Automatic");
  expect(root.hasAttribute("data-theme")).toBe(false);
});

it("the examples respond", async () => {
  const toasts = () =>
    screen
      .getAllByRole("status")
      .find((region) => region.className === "toast-region");

  click("Save");
  expect(toasts()?.textContent).toBe("Saved");
  click("Show closed roles");
  expect(toasts()?.textContent).toBe("Showing closed roles");
  click("See matches");
  expect(toasts()?.textContent).toBe("No matches in the gallery");
  click("Show a toast");
  expect(toasts()?.textContent).toBe("Application approved");
  click("Show a toast with an action");
  click("Undo");
  expect(toasts()?.textContent).toBe("Match restored");

  fireEvent.click(screen.getByRole("radio", { name: "Monthly" }));
  expect(
    screen.getByRole("radio", { name: "Monthly" }).getAttribute("aria-checked"),
  ).toBe("true");
  fireEvent.click(screen.getByRole("radio", { name: "Employer" }));
  expect(
    screen
      .getByRole("radio", { name: "Employer" })
      .getAttribute("aria-checked"),
  ).toBe("true");

  const email = screen.getByLabelText("Application email");
  fireEvent.change(email, { target: { value: "sam" } });
  fireEvent.blur(email);
  expect(screen.getByText(/Enter an email address/)).toBeTruthy();
  fireEvent.change(screen.getByLabelText("Phone"), {
    target: { value: "604 555 0100" },
  });
  expect(screen.getByText("Enter all ten digits")).toBeTruthy();

  const role = screen.getByRole("combobox", { name: "Role" });
  fireEvent.change(role, { target: { value: "plumber" } });
  click("Join the waitlist");
  expect(toasts()?.textContent).toBe("You are on the waitlist");
  fireEvent.change(role, { target: { value: "account" } });
  fireEvent.mouseDown(screen.getByRole("option", { name: "Accountant" }));
  expect((role as HTMLInputElement).value).toBe("Accountant");

  fireEvent.click(screen.getByRole("radio", { name: "Applying now" }));
  click("Continue");
  expect(screen.getByRole("heading", { name: /Step 2 of 10/ })).toBeTruthy();

  const ring = screen.getByRole("progressbar", {
    name: "Applications approved today",
  });
  expect(ring.getAttribute("aria-valuenow")).toBe("40");
  click("Approve one more");
  expect(ring.getAttribute("aria-valuenow")).toBe("60");

  click("Open a sheet");
  expect(screen.getByRole("dialog", { name: "Edit this answer" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Close" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  click("Open a full-screen cover");
  expect(
    screen.getByRole("dialog", { name: "Practice interview" }),
  ).toBeTruthy();
});
