import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { expect, it } from "vitest";
import { TextField } from "./TextField";

const email = (value: string) =>
  value.includes("@") ? undefined : "Enter an email address";

function Field({ error }: { error?: string }) {
  const [value, setValue] = useState("");
  return (
    <TextField
      label="Email"
      type="email"
      autoComplete="email"
      value={value}
      onChange={setValue}
      validate={email}
      error={error}
    />
  );
}

it("has a visible label tied to the input, and passes type and autocomplete through", () => {
  render(<Field />);
  const input = screen.getByLabelText("Email");
  expect(input.tagName).toBe("INPUT");
  expect(input.getAttribute("type")).toBe("email");
  expect(input.getAttribute("autocomplete")).toBe("email");
  expect(input.getAttribute("aria-invalid")).toBe("false");
  expect(input.hasAttribute("aria-describedby")).toBe(false);
});

it("validates on blur, not while typing, and clears once the value is valid", () => {
  render(<Field />);
  const input = screen.getByLabelText("Email");
  fireEvent.change(input, { target: { value: "sam" } });
  expect(screen.queryByText("Enter an email address")).toBeNull();

  fireEvent.blur(input);
  const message = screen.getByText("Enter an email address");
  expect(input.getAttribute("aria-invalid")).toBe("true");
  expect(input.getAttribute("aria-describedby")).toBe(message.id);
  expect(message.id).not.toBe("");

  fireEvent.change(input, { target: { value: "sam@example.com" } });
  expect(screen.queryByText("Enter an email address")).toBeNull();
  expect(input.getAttribute("aria-invalid")).toBe("false");
});

it("shows an error given from outside (on submit) at once", () => {
  render(<Field error="That address is already in use" />);
  const input = screen.getByLabelText("Email");
  expect(input.getAttribute("aria-invalid")).toBe("true");
  expect(input.getAttribute("aria-describedby")).toBe(
    screen.getByText("That address is already in use").id,
  );
});
