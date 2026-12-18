import type { ReactNode } from "react";
import { useI18n } from "../i18n";

interface PlaceholderPanelProps {
  phase: string;
  children: ReactNode;
}

/**
 * Clearly marked placeholder for functionality that is not implemented yet.
 * It never displays simulated results.
 */
export function PlaceholderPanel({ phase, children }: PlaceholderPanelProps) {
  const { t } = useI18n();

  return (
    <div className="rounded-xl border border-dashed border-border-strong bg-surface-1/60 p-6">
      <span className="inline-flex items-center rounded-full border border-border-subtle bg-surface-2 px-2.5 py-0.5 text-[11px] font-medium uppercase tracking-wide text-text-muted">
        {t("common.phase")} {phase} · {t("common.notImplemented")}
      </span>
      <p className="mt-3 max-w-2xl text-sm leading-relaxed text-text-secondary">{children}</p>
    </div>
  );
}
