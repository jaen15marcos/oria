import { ChevronRight } from "lucide-react";
import { useId, type ReactNode } from "react";
import { Link } from "../router";
import "./GroupedList.css";

export function GroupedList({
  header,
  footer,
  level = 2,
  children,
}: {
  header?: string;
  /** One quiet line under the list: what its rows mean. */
  footer?: string;
  /** The heading level of the header, one below the section the list stands in. */
  level?: 2 | 3;
  children: ReactNode;
}) {
  const id = useId();
  const Heading = `h${level}` as const;
  return (
    <section className="grouped">
      {header !== undefined && (
        <Heading className="grouped-header" id={id}>
          {header}
        </Heading>
      )}
      <ul
        className="grouped-list"
        aria-labelledby={header === undefined ? undefined : id}
      >
        {children}
      </ul>
      {footer !== undefined && <p className="grouped-footer">{footer}</p>}
    </section>
  );
}

export type GroupedListRowProps = {
  title: string;
  detail?: string;
  /** A row that navigates: the whole row is a link and shows a chevron. */
  href?: string;
  /**
   * The detail is the person's own (an answer in words, their email address), so it sits
   * under the title, whole, and is never cut short. Not for rows that act in place.
   */
  stacked?: boolean;
  /** With `href`: the link saves a file instead of opening a screen, and shows no chevron. */
  download?: boolean;
  /** A row that acts in place: the whole row is a button. */
  onClick?: () => void;
  /** With `onClick`: the action cannot be undone, and the row says so in red. */
  destructive?: boolean;
  disabled?: boolean;
};

export function GroupedListRow({
  title,
  detail,
  href,
  stacked = false,
  download = false,
  onClick,
  destructive = false,
  disabled = false,
}: GroupedListRowProps) {
  const content = (
    <>
      <span className="grouped-title">{title}</span>
      {detail !== undefined && (
        <span className="grouped-detail"> {detail}</span>
      )}
    </>
  );
  if (href !== undefined) {
    return (
      <li>
        {download ? (
          <a className="grouped-row" href={href} download>
            {content}
          </a>
        ) : (
          // A screen of this app: reached without loading the page again.
          <Link
            className={
              stacked ? "grouped-row grouped-row-stacked" : "grouped-row"
            }
            to={href}
          >
            {content}
            <ChevronRight className="grouped-chevron" aria-hidden="true" />
          </Link>
        )}
      </li>
    );
  }
  if (onClick !== undefined) {
    return (
      <li>
        <button
          type="button"
          className="grouped-row"
          data-destructive={destructive || undefined}
          disabled={disabled}
          onClick={onClick}
        >
          {content}
        </button>
      </li>
    );
  }
  return (
    <li className={stacked ? "grouped-row grouped-row-stacked" : "grouped-row"}>
      {content}
    </li>
  );
}

/** A row that turns one thing on or off, in place: the whole row is the switch's label. */
export function GroupedListSwitch({
  title,
  checked,
  onChange,
}: {
  title: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <li>
      <label className="grouped-row">
        <span className="grouped-title">{title}</span>
        <input
          type="checkbox"
          role="switch"
          className="grouped-switch"
          checked={checked}
          onChange={(event) => onChange(event.target.checked)}
        />
      </label>
    </li>
  );
}
