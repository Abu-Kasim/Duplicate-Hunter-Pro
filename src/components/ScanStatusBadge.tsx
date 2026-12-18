import type { TranslationKey } from "../i18n";
import { useI18n } from "../i18n";
import type { ScanStatus } from "../types/scan";
import { Badge, type BadgeTone } from "./Badge";

/** Translation keys for every scan status, shared by pages and dropdowns. */
export const SCAN_STATUS_LABEL_KEYS: Record<ScanStatus, TranslationKey> = {
  pending: "scan.statusPending",
  running: "scan.statusRunning",
  paused: "scan.statusPaused",
  completed: "scan.statusCompleted",
  cancelled: "scan.statusCancelled",
  failed: "scan.statusFailed",
};

const STATUS_TONES: Record<ScanStatus, BadgeTone> = {
  pending: "neutral",
  running: "success",
  paused: "warning",
  completed: "success",
  cancelled: "warning",
  failed: "danger",
};

/** Localized, color-coded badge for a scan status. */
export function ScanStatusBadge({ status }: { status: ScanStatus }) {
  const { t } = useI18n();
  return <Badge tone={STATUS_TONES[status]}>{t(SCAN_STATUS_LABEL_KEYS[status])}</Badge>;
}
