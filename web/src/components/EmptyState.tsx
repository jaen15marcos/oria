import type { ReactNode } from "react";
import { Button } from "./Button";
import "./EmptyState.css";

export type EmptyStateProps = {
  icon: ReactNode;
  /** One line saying what will appear here. */
  title: string;
  /** One line of help. */
  help: string;
  /** Exactly one action. */
  action: { label: string; onClick: () => void };
  /** The heading level of the title, one below the section it stands in. */
  level?: 2 | 3;
};

export function EmptyState({
  icon,
  title,
  help,
  action,
  level = 2,
}: EmptyStateProps) {
  const Heading = `h${level}` as const;
  return (
    <div className="empty">
      <span className="empty-icon" aria-hidden="true">
        {icon}
      </span>
      <Heading className="empty-title">{title}</Heading>
      <p className="empty-help">{help}</p>
      <Button variant="secondary" onClick={action.onClick}>
        {action.label}
      </Button>
    </div>
  );
}
