import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { Skeleton } from "./Skeleton";

it("is a busy, labelled region whose blocks are hidden from assistive technology", () => {
  render(<Skeleton label="Loading matches" rows={3} />);
  const region = screen.getByRole("status", { name: "Loading matches" });
  expect(region.getAttribute("aria-busy")).toBe("true");
  expect(region.children).toHaveLength(3);
  for (const row of region.children)
    expect(row.getAttribute("aria-hidden")).toBe("true");
});
