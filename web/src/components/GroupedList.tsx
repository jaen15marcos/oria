import { ChevronRight } from "lucide-react";
import { useId, type ReactNode } from "react";
import "./GroupedList.css";

export function GroupedList({
  header,
  level = 2,
  children,
}: {
  header?: string;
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
    </section>
  );
}

export type GroupedListRowProps = {
  title: string;
  detail?: string;
  /** A row that navigates: the whole row is a link and shows a chevron. */
  href?: string;
  /** A row that acts in place: the whole row is a button. */
  onClick?: () => void;
};

export function GroupedListRow({
  title,
  detail,
  href,
  onClick,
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
        <a className="grouped-row" href={href}>
          {content}
          <ChevronRight className="grouped-chevron" aria-hidden="true" />
        </a>
      </li>
    );
  }
  if (onClick !== undefined) {
    return (
      <li>
        <button type="button" className="grouped-row" onClick={onClick}>
          {content}
        </button>
      </li>
    );
  }
  return <li className="grouped-row">{content}</li>;
}
