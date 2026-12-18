import type { ReactNode } from "react";

interface PanelProps {
  title: string;
  children: ReactNode;
  className?: string;
}

/** Bordered surface used to group related content. */
export function Panel({ title, children, className }: PanelProps) {
  return (
    <div className={`rounded-xl border border-border-subtle bg-surface-1 p-5 ${className ?? ""}`}>
      <h2 className="text-[11px] font-semibold uppercase tracking-wider text-text-muted">
        {title}
      </h2>
      <div className="mt-3">{children}</div>
    </div>
  );
}
