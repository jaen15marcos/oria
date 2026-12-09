import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { ProgressRing } from "./ProgressRing";

it("is a progressbar with the value as an attribute and as text", () => {
  render(<ProgressRing value={60} label="Today's applications" />);
  const ring = screen.getByRole("progressbar", {
    name: "Today's applications",
  });
  expect(ring.getAttribute("aria-valuenow")).toBe("60");
  expect(ring.getAttribute("aria-valuemin")).toBe("0");
  expect(ring.getAttribute("aria-valuemax")).toBe("100");
  expect(ring.textContent).toBe("60%");
});

it.each([
  [-5, "0"],
  [140, "100"],
  [33.4, "33"],
  [Number.NaN, "0"], // 0 of 0 done
  [Number.POSITIVE_INFINITY, "100"],
  [Number.NEGATIVE_INFINITY, "0"],
])("clamps and rounds %d to %s", (value, shown) => {
  render(<ProgressRing value={value} label="Progress" />);
  expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBe(
    shown,
  );
});
