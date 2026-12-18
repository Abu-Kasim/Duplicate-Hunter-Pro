import { useEffect, useState } from "react";
import { Button } from "../components/Button";
import { PageSection } from "../components/PageSection";
import { Panel } from "../components/Panel";
import { ScanStatusBadge } from "../components/ScanStatusBadge";
import { useI18n } from "../i18n";
import { listScanSessions } from "../services/databaseService";
import { isTauriRuntime } from "../services/ipc";
import { useNavigation } from "../store/navigation";
import type { ScanSession } from "../types/scan";
import { formatBytes, formatCount, formatTimestamp } from "../utils/format";

const PAGE_SIZE = 50;

export function HistoryPage() {
  const { t, language } = useI18n();
  const { openResults } = useNavigation();
  const desktop = isTauriRuntime();

  const [sessions, setSessions] = useState<ScanSession[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [reloadToken, setReloadToken] = useState(0);

  useEffect(() => {
    if (!desktop) return;
    let cancelled = false;

    listScanSessions(1, PAGE_SIZE)
      .then((result) => {
        if (!cancelled) setSessions(result.items);
      })
      .catch((cause: unknown) => {
        if (!cancelled) setError(String(cause));
      });

    return () => {
      cancelled = true;
    };
  }, [desktop, reloadToken]);

  return (
    <PageSection title={t("history.title")} description={t("history.description")}>
      <div className="space-y-4">
        {!desktop && (
          <p className="rounded-xl border border-warning/30 bg-warning/10 p-4 text-xs text-text-secondary">
            {t("history.desktopOnly")}
          </p>
        )}

        {error !== null && (
          <p className="rounded-xl border border-danger/30 bg-danger/10 p-4 text-xs text-danger">
            {error}
          </p>
        )}

        <Panel title={t("history.sessionsTitle")}>
          <div className="flex justify-end">
            <Button onClick={() => setReloadToken((token) => token + 1)}>
              {t("history.refresh")}
            </Button>
          </div>

          {sessions === null ? (
            <p className="mt-3 text-xs text-text-muted">{t("history.loading")}</p>
          ) : sessions.length === 0 ? (
            <p className="mt-3 text-xs text-text-muted">{t("history.empty")}</p>
          ) : (
            <ul className="mt-3 space-y-1.5">
              {sessions.map((session) => (
                <li
                  key={session.id}
                  className="flex flex-wrap items-center gap-3 rounded-lg border border-border-subtle bg-surface-2/40 px-3 py-2"
                >
                  <ScanStatusBadge status={session.status} />
                  <span className="font-mono text-xs text-text-muted">#{session.id}</span>
                  <span className="text-xs text-text-secondary">
                    {formatTimestamp(session.startedAt, language)}
                  </span>
                  <span className="text-xs text-text-muted">
                    {formatCount(session.filesScanned)} {t("results.files")} ·{" "}
                    {formatBytes(session.totalBytes)} · {formatCount(session.errorsCount)}{" "}
                    {t("scan.counterErrors")}
                  </span>
                  <Button className="ms-auto" onClick={() => openResults(session.id)}>
                    {t("history.viewResults")}
                  </Button>
                </li>
              ))}
            </ul>
          )}
        </Panel>
      </div>
    </PageSection>
  );
}
