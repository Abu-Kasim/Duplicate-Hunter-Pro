import type { ReactNode } from "react";
import { useI18n } from "../i18n";
import { Button } from "./Button";

interface ConfirmDialogProps {
  title: string;
  children: ReactNode;
  confirmLabel: string;
  tone?: "primary" | "danger";
  isBusy?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

/**
 * Modal confirmation. Used before any file operation: nothing moves without
 * an explicit user decision.
 */
export function ConfirmDialog({
  title,
  children,
  confirmLabel,
  tone = "primary",
  isBusy = false,
  onConfirm,
  onCancel,
}: ConfirmDialogProps) {
  const { t } = useI18n();

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-6"
      role="dialog"
      aria-modal="true"
      aria-label={title}
    >
      <div className="w-full max-w-md rounded-xl border border-border-strong bg-surface-1 p-5 shadow-xl">
        <h2 className="text-sm font-semibold">{title}</h2>
        <div className="mt-2 text-xs leading-relaxed text-text-secondary">{children}</div>
        <div className="mt-5 flex justify-end gap-2">
          <Button onClick={onCancel} disabled={isBusy}>
            {t("common.cancel")}
          </Button>
          <Button variant={tone} onClick={onConfirm} disabled={isBusy}>
            {confirmLabel}
          </Button>
        </div>
      </div>
    </div>
  );
}
