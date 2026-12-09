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
};

export function EmptyState({ icon, title, help, action }: EmptyStateProps) {
  return (
    <div className="empty">
      <span className="empty-icon" aria-hidden="true">
        {icon}
      </span>
      <h2 className="empty-title">{title}</h2>
      <p className="empty-help">{help}</p>
      <Button variant="secondary" onClick={action.onClick}>
        {action.label}
      </Button>
    </div>
  );
}
