import { CircleAlert } from "lucide-react";
import { useId, useState, type ComponentProps } from "react";
import "./TextField.css";

export type TextFieldProps = {
  label: string;
  value: string;
  onChange: (value: string) => void;
  /** Returns the message to show, or undefined when the value is fine. Runs on blur. */
  validate?: (value: string) => string | undefined;
  /** A message from outside, for example from the server on submit. Shown at once. */
  error?: string;
} & Pick<
  ComponentProps<"input">,
  "type" | "inputMode" | "autoComplete" | "name" | "required" | "placeholder"
>;

export function TextField({
  label,
  value,
  onChange,
  validate,
  error,
  ...input
}: TextFieldProps) {
  const id = useId();
  const [found, setFound] = useState<string>();
  const message = error ?? found;

  return (
    <div className="field">
      <label className="field-label" htmlFor={id}>
        {label}
      </label>
      <input
        {...input}
        id={id}
        className="field-input"
        value={value}
        aria-invalid={message !== undefined}
        aria-describedby={message === undefined ? undefined : `${id}-message`}
        onChange={(event) => {
          onChange(event.target.value);
          // Never nag while typing; only withdraw a message that no longer applies.
          if (found !== undefined) setFound(validate?.(event.target.value));
        }}
        onBlur={() => setFound(validate?.(value))}
      />
      {message !== undefined && (
        <p className="field-message" id={`${id}-message`}>
          <CircleAlert aria-hidden="true" />
          {message}
        </p>
      )}
    </div>
  );
}
