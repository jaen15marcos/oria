import { Search } from "lucide-react";
import {
  useId,
  useRef,
  useState,
  type FocusEvent,
  type KeyboardEvent,
} from "react";
import { Button } from "./Button";
import "./SearchablePicker.css";

export type SearchablePickerProps = {
  label: string;
  options: string[];
  value: string | null;
  onChange: (value: string | null) => void;
  /** Shown when nothing matches: why, and the one thing the person can do about it. */
  noMatch: { message: string; label: string; onClick: () => void };
  placeholder?: string;
};

/** A text field that filters a list as you type (the ARIA combobox pattern with a listbox). */
export function SearchablePicker({
  label,
  options,
  value,
  onChange,
  noMatch,
  placeholder,
}: SearchablePickerProps) {
  const id = useId();
  const [query, setQuery] = useState(value ?? "");
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const picker = useRef<HTMLDivElement>(null);

  const needle = query.trim().toLowerCase();
  const matches = options.filter((option) =>
    option.toLowerCase().includes(needle),
  );
  const listed = open && matches.length > 0;

  function choose(option: string) {
    setQuery(option);
    setOpen(false);
    setActive(-1);
    onChange(option);
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      setOpen(false);
      setActive(-1);
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      setOpen(true);
      if (matches.length === 0) return;
      const step = event.key === "ArrowDown" ? 1 : -1;
      const from = active === -1 && step === -1 ? 0 : active;
      setActive((from + step + matches.length) % matches.length);
    } else if (
      event.key === "Enter" &&
      listed &&
      matches[active] !== undefined
    ) {
      event.preventDefault();
      choose(matches[active]);
    }
  }

  function onBlur(event: FocusEvent) {
    // Stay open while focus moves within the picker (to the no-match action).
    if (picker.current?.contains(event.relatedTarget)) return;
    setOpen(false);
    setActive(-1);
  }

  return (
    <div ref={picker} className="picker">
      <label className="picker-label" htmlFor={id}>
        {label}
      </label>
      <div className="picker-field">
        <Search aria-hidden="true" />
        <input
          id={id}
          className="picker-input"
          role="combobox"
          aria-expanded={listed}
          aria-controls={listed ? `${id}-list` : undefined}
          aria-autocomplete="list"
          aria-activedescendant={
            listed && active >= 0 ? `${id}-option-${active}` : undefined
          }
          autoComplete="off"
          placeholder={placeholder}
          value={query}
          onFocus={() => setOpen(true)}
          onBlur={onBlur}
          onKeyDown={onKeyDown}
          onChange={(event) => {
            setQuery(event.target.value);
            setOpen(true);
            setActive(-1);
            if (value !== null) onChange(null);
          }}
        />
      </div>
      {listed && (
        <div
          className="picker-list"
          id={`${id}-list`}
          role="listbox"
          aria-label={label}
          // A scrolling box is a tab stop of its own unless told otherwise.
          tabIndex={-1}
          onBlur={onBlur}
        >
          {matches.map((option, index) => (
            <div
              key={option}
              id={`${id}-option-${index}`}
              className="picker-option"
              role="option"
              aria-selected={index === active}
              tabIndex={-1}
              // The pointer chooses on press, before the field can lose focus. The keyboard
              // reaches options through the field (aria-activedescendant), never by tabbing.
              onMouseDown={(event) => {
                event.preventDefault();
                choose(option);
              }}
            >
              {option}
            </div>
          ))}
        </div>
      )}
      {open && matches.length === 0 && (
        <div className="picker-empty">
          <span>{noMatch.message}</span>
          <Button variant="plain" onClick={noMatch.onClick} onBlur={onBlur}>
            {noMatch.label}
          </Button>
        </div>
      )}
    </div>
  );
}
