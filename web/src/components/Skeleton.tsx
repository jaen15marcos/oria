import "./Skeleton.css";

export type SkeletonProps = {
  /** What is loading, for assistive technology: "Loading matches". */
  label: string;
  /** How many list rows the loaded content is expected to have. */
  rows?: number;
};

export function Skeleton({ label, rows = 3 }: SkeletonProps) {
  return (
    <div className="skeleton" role="status" aria-busy="true" aria-label={label}>
      {Array.from({ length: rows }, (_, row) => (
        <div key={row} className="skeleton-row" aria-hidden="true">
          <span className="skeleton-block skeleton-title" />
          <span className="skeleton-block skeleton-detail" />
        </div>
      ))}
    </div>
  );
}
