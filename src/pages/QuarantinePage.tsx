import { useEffect, useState } from "react";
import { Badge, type BadgeTone } from "../components/Badge";
import { Button } from "../components/Button";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { PageSection } from "../components/PageSection";
import { Panel } from "../components/Panel";
import { useI18n, type TranslationKey } from "../i18n";
import { listQuarantineItems } from "../services/databaseService";
import { restoreQuarantineItems, purgeQuarantineItems } from "../services/fileOperationsService";
import { isTauriRuntime } from "../services/ipc";
import type { QuarantineItem, QuarantineStatus } from "../types/operations";
import { formatBytes, formatTimestamp } from "../utils/format";

const PAGE_SIZE = 20;

const STATUS_LABEL_KEYS: Record<QuarantineStatus, TranslationKey> = {
  quarantined: "quarantine.statusQuarantined",
  restored: "quarantine.statusRestored",
  purged: "quarantine.statusPurged",
  failed: "quarantine.statusFailed",
};

const STATUS_TONES: Record<QuarantineStatus, BadgeTone> = {
  quarantined: "warning",
  restored: "success",
  purged: "neutral",
  failed: "danger",
};

export function QuarantinePage() {
  const { t, language } = useI18n();
  const desktop = isTauriRuntime();

  const [items, setItems] = useState<{
    items: QuarantineItem[];
    page: number;
    pageSize: number;
    totalItems: number;
  } | null>(null);
  const [page, setPage] = useState(1);
  const [reloadToken, setReloadToken] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [pendingRestore, setPendingRestore] = useState<QuarantineItem | null>(null);
  const [pendingPurge, setPendingPurge] = useState<QuarantineItem | null>(null);
  const [isBusy, setIsBusy] = useState(false);
  const [restoreNotice, setRestoreNotice] = useState<string | null>(null);

  useEffect(() => {
    if (!desktop) return;
    let cancelled = false;

    listQuarantineItems(page, PAGE_SIZE)
      .then((result) => {
        if (!cancelled) setItems(result);
      })
      .catch((cause: unknown) => {
        if (!cancelled) setError(String(cause));
      });

    return () => {
      cancelled = true;
    };
  }, [desktop, page, reloadToken]);

  async function confirmRestore() {
    if (pendingRestore === null) return;
    setIsBusy(true);
    try {
      const outcome = await restoreQuarantineItems([pendingRestore.id]);
      setPendingRestore(null);
      setReloadToken((token) => token + 1);
      setRestoreNotice(
        outcome.failed.length > 0 ? outcome.failed[0].message : t("quarantine.restoreDone"),
      );
    } catch (cause) {
      setRestoreNotice(String(cause));
    } finally {
      setIsBusy(false);
    }
  }

  async function confirmPurge() {
    if (pendingPurge === null) return;
    setIsBusy(true);
    try {
      const outcome = await purgeQuarantineItems([pendingPurge.id]);
      setPendingPurge(null);
      setReloadToken((token) => token + 1);
      setRestoreNotice(
        outcome.failed.length > 0 ? outcome.failed[0].message : t("quarantine.purgeDone"),
      );
    } catch (cause) {
      setRestoreNotice(String(cause));
    } finally {
      setIsBusy(false);
    }
  }

  const totalPages =
    items === null ? 0 : Math.max(1, Math.ceil(items.totalItems / items.pageSize));

  return (
    <PageSection title={t("quarantine.title")} description={t("quarantine.description")}>
      <div className="space-y-4">
        {!desktop && (
          <p className="rounded-xl border border-warning/30 bg-warning/10 p-4 text-xs text-text-secondary">
            {t("quarantine.desktopOnly")}
          </p>
        )}

        {error !== null && (
          <p className="rounded-xl border border-danger/30 bg-danger/10 p-4 text-xs text-danger">
            {error}
          </p>
        )}

        <Panel title={t("quarantine.itemsTitle")}>
          <div className="flex flex-wrap items-center justify-between gap-2">
            {restoreNotice !== null ? (
              <p className="min-w-0 flex-1 truncate text-xs text-text-secondary" title={restoreNotice}>
                {restoreNotice}
              </p>
            ) : (
              <span />
            )}
            <Button onClick={() => setReloadToken((token) => token + 1)}>
              {t("quarantine.refresh")}
            </Button>
          </div>

          {items === null ? (
            <p className="mt-3 text-xs text-text-muted">{t("quarantine.loading")}</p>
          ) : items.items.length === 0 ? (
            <p className="mt-3 text-xs text-text-muted">{t("quarantine.empty")}</p>
          ) : (
            <ul className="mt-3 space-y-1.5">
              {items.items.map((item) => (
                <li
                  key={item.id}
                  className="flex flex-wrap items-center gap-3 rounded-lg border border-border-subtle bg-surface-2/40 px-3 py-2"
                >
                  <Badge tone={STATUS_TONES[item.status]}>
                    {t(STATUS_LABEL_KEYS[item.status])}
                  </Badge>
                  <div className="min-w-0 flex-1">
                    <p
                      dir="ltr"
                      title={item.originalPath}
                      className="truncate text-start font-mono text-xs text-text-secondary"
                    >
                      {item.originalPath}
                    </p>
                    <p className="text-[11px] text-text-muted">
                      {formatBytes(item.fileSize)} ·{" "}
                      {formatTimestamp(item.quarantinedAt, language)}
                    </p>
                  </div>
                  <Button
                    onClick={() => setPendingRestore(item)}
                    disabled={item.status !== "quarantined"}
                  >
                    {t("quarantine.restore")}
                  </Button>
                  <Button
                    variant="danger"
                    onClick={() => setPendingPurge(item)}
                    disabled={item.status !== "quarantined"}
                  >
                    {t("quarantine.purge")}
                  </Button>
                </li>
              ))}
            </ul>
          )}

          {items !== null && items.items.length > 0 && (
            <div className="mt-3 flex items-center justify-between gap-3">
              <Button disabled={page <= 1} onClick={() => setPage((current) => Math.max(1, current - 1))}>
                {t("results.pagePrevious")}
              </Button>
              <span className="text-xs text-text-muted">
                {t("results.page")} {page} / {totalPages}
              </span>
              <Button
                disabled={page >= totalPages}
                onClick={() => setPage((current) => current + 1)}
              >
                {t("results.pageNext")}
              </Button>
            </div>
          )}

          <p className="mt-3 text-[11px] text-text-muted">{t("quarantine.noDelete")}</p>
        </Panel>
      </div>

      {pendingRestore !== null && (
        <ConfirmDialog
          title={t("quarantine.restoreConfirmTitle")}
          confirmLabel={t("quarantine.restore")}
          isBusy={isBusy}
          onConfirm={() => void confirmRestore()}
          onCancel={() => setPendingRestore(null)}
        >
          <p>{t("quarantine.restoreConfirmBody")}</p>
          <p dir="ltr" className="mt-2 break-all font-mono text-[11px] text-text-muted">
            {pendingRestore.originalPath}
          </p>
        </ConfirmDialog>
      )}

      {pendingPurge !== null && (
        <ConfirmDialog
          title={t("quarantine.purgeConfirmTitle")}
          confirmLabel={t("quarantine.purge")}
          tone="danger"
          isBusy={isBusy}
          onConfirm={() => void confirmPurge()}
          onCancel={() => setPendingPurge(null)}
        >
          <p>{t("quarantine.purgeConfirmBody")}</p>
          <p dir="ltr" className="mt-2 break-all font-mono text-[11px] text-text-muted">
            {pendingPurge.quarantinePath}
          </p>
        </ConfirmDialog>
      )}
    </PageSection>
  );
}
