import { useEffect, useState } from "react";
import { Badge } from "../components/Badge";
import { Button } from "../components/Button";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { PageSection } from "../components/PageSection";
import { Panel } from "../components/Panel";
import { PreviewDialog } from "../components/PreviewDialog";
import { SCAN_STATUS_LABEL_KEYS } from "../components/ScanStatusBadge";
import { useI18n } from "../i18n";
import {
  getDuplicateResults,
  getDuplicateSummary,
  getGroupFiles,
  listScanSessions,
} from "../services/databaseService";
import { quarantineFiles } from "../services/fileOperationsService";
import { exportScanReport, type ExportFormat } from "../services/exportService";
import { isTauriRuntime } from "../services/ipc";
import { useNavigation } from "../store/navigation";
import type { FileOperationFailure } from "../types/operations";
import type {
  DuplicateGroupOrder,
  DuplicateGroupView,
  DuplicateSummary,
  FileEntry,
  Page,
  ScanSession,
} from "../types/scan";
import { formatBytes, formatCount, formatTimestamp } from "../utils/format";

const PAGE_SIZE = 20;

/** Members loaded per request when a group expands. */
const MEMBER_PAGE_SIZE = 100;

const SELECT_CLASS =
  "rounded-lg border border-border-subtle bg-surface-2 px-3 py-1.5 text-xs text-text-primary";

export function ResultsPage() {
  const { t, language } = useI18n();
  const { resultsScanId } = useNavigation();
  const desktop = isTauriRuntime();

  const [sessions, setSessions] = useState<ScanSession[]>([]);
  const [selectedScanId, setSelectedScanId] = useState<number | null>(null);
  const [summary, setSummary] = useState<DuplicateSummary | null>(null);
  const [groups, setGroups] = useState<Page<DuplicateGroupView> | null>(null);
  const [page, setPage] = useState(1);
  const [minFileSize, setMinFileSize] = useState<number | null>(null);
  const [minFiles, setMinFiles] = useState<number | null>(null);
  const [order, setOrder] = useState<DuplicateGroupOrder>("file_size_desc");
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [reloadToken, setReloadToken] = useState(0);

  // Quarantine flow: explicit keeper selection and confirmation.
  const [keepers, setKeepers] = useState<Record<number, number>>({});
  const [pendingQuarantine, setPendingQuarantine] = useState<{
    groupId: number;
    fileIds: number[];
  } | null>(null);
  const [isQuarantining, setIsQuarantining] = useState(false);
  const [quarantineNotice, setQuarantineNotice] = useState<{
    quarantined: number;
    failed: FileOperationFailure[];
  } | null>(null);

  const [isExporting, setIsExporting] = useState(false);
  const [exportNotice, setExportNotice] = useState<string | null>(null);
  const [exportError, setExportError] = useState<string | null>(null);
  const [previewFile, setPreviewFile] = useState<FileEntry | null>(null);

  async function handleExport(format: ExportFormat) {
    if (selectedScanId === null) return;
    setIsExporting(true);
    setExportNotice(null);
    setExportError(null);
    try {
      const result = await exportScanReport(selectedScanId, format);
      if (result !== null) {
        setExportNotice(`${result.path} (${formatBytes(result.bytes)})`);
      }
    } catch (cause) {
      setExportError(String(cause));
    } finally {
      setIsExporting(false);
    }
  }

  async function confirmQuarantine() {
    if (pendingQuarantine === null) return;
    setIsQuarantining(true);
    try {
      const outcome = await quarantineFiles(pendingQuarantine.fileIds);
      setPendingQuarantine(null);
      setQuarantineNotice({
        quarantined: outcome.quarantined.length,
        failed: outcome.failed,
      });
      setReloadToken((token) => token + 1);
    } catch (cause) {
      setQuarantineNotice({
        quarantined: 0,
        failed: [{ path: "-", message: String(cause) }],
      });
    } finally {
      setIsQuarantining(false);
    }
  }

  // A scan opened from the history page takes precedence.
  useEffect(() => {
    if (resultsScanId !== null) {
      setSelectedScanId(resultsScanId);
      setPage(1);
    }
  }, [resultsScanId]);

  // Load the scan sessions (once, and on refresh).
  useEffect(() => {
    if (!desktop) return;
    let cancelled = false;

    listScanSessions(1, 50)
      .then((result) => {
        if (cancelled) return;
        setSessions(result.items);
        setSelectedScanId((current) => {
          if (current !== null) return current;
          const latest =
            result.items.find(
              (session) => session.status === "completed" || session.status === "cancelled",
            ) ?? result.items[0];
          return latest ? latest.id : null;
        });
      })
      .catch((cause: unknown) => {
        if (!cancelled) setError(String(cause));
      });

    return () => {
      cancelled = true;
    };
  }, [desktop, reloadToken]);

  // Load the summary and one page of duplicate groups.
  useEffect(() => {
    if (!desktop || selectedScanId === null) return;
    let cancelled = false;
    setIsLoading(true);
    setError(null);

    Promise.all([
      getDuplicateSummary(selectedScanId),
      getDuplicateResults(selectedScanId, page, PAGE_SIZE, { minFileSize, minFiles, order }),
    ])
      .then(([summaryResult, groupsResult]) => {
        if (cancelled) return;
        setSummary(summaryResult);
        setGroups(groupsResult);
      })
      .catch((cause: unknown) => {
        if (!cancelled) setError(String(cause));
      })
      .finally(() => {
        if (!cancelled) setIsLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [desktop, selectedScanId, page, minFileSize, minFiles, order, reloadToken]);

  const totalPages =
    groups === null ? 0 : Math.max(1, Math.ceil(groups.totalItems / groups.pageSize));

  return (
    <PageSection title={t("results.title")} description={t("results.description")}>
      <div className="space-y-4">
        {!desktop && (
          <p className="rounded-xl border border-warning/30 bg-warning/10 p-4 text-xs text-text-secondary">
            {t("results.desktopOnly")}
          </p>
        )}

        {error !== null && (
          <p className="rounded-xl border border-danger/30 bg-danger/10 p-4 text-xs text-danger">
            {error}
          </p>
        )}

        {quarantineNotice !== null && (
          <div
            className={`rounded-xl border p-4 text-xs ${
              quarantineNotice.failed.length === 0
                ? "border-success/30 bg-success/10 text-success"
                : "border-warning/30 bg-warning/10 text-warning"
            }`}
          >
            <p>
              {t("results.quarantineResultTitle")}:{" "}
              {formatCount(quarantineNotice.quarantined)} {t("results.quarantineMoved")}
            </p>
            {quarantineNotice.failed.length > 0 && (
              <ul className="mt-1 space-y-0.5 text-text-secondary">
                {quarantineNotice.failed.map((failure, index) => (
                  <li key={index}>
                    <span dir="ltr" className="font-mono">
                      {failure.path}
                    </span>
                    : {failure.message}
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}

        {desktop && (
          <Panel title={t("results.session")}>
            <div className="flex flex-wrap items-center gap-2">
              <select
                value={selectedScanId ?? ""}
                onChange={(event) => {
                  const value = event.target.value;
                  setSelectedScanId(value === "" ? null : Number(value));
                  setPage(1);
                }}
                className={`min-w-0 flex-1 ${SELECT_CLASS}`}
                aria-label={t("results.session")}
              >
                {sessions.length === 0 && <option value="">{t("results.noSessions")}</option>}
                {sessions.map((session) => (
                  <option key={session.id} value={session.id}>
                    #{session.id} · {t(SCAN_STATUS_LABEL_KEYS[session.status])} ·{" "}
                    {formatTimestamp(session.startedAt, language)}
                  </option>
                ))}
              </select>
              <Button onClick={() => setReloadToken((token) => token + 1)}>
                {t("results.refresh")}
              </Button>
            </div>

            <div className="mt-3 flex flex-wrap items-center gap-2">
              <select
                value={minFileSize ?? ""}
                onChange={(event) => {
                  setMinFileSize(event.target.value === "" ? null : Number(event.target.value));
                  setPage(1);
                }}
                className={SELECT_CLASS}
                aria-label={t("results.minSize")}
              >
                <option value="">{t("results.anySize")}</option>
                <option value={1024 * 1024}>≥ 1 MB</option>
                <option value={10 * 1024 * 1024}>≥ 10 MB</option>
                <option value={100 * 1024 * 1024}>≥ 100 MB</option>
              </select>

              <select
                value={minFiles ?? ""}
                onChange={(event) => {
                  setMinFiles(event.target.value === "" ? null : Number(event.target.value));
                  setPage(1);
                }}
                className={SELECT_CLASS}
                aria-label={t("results.minFiles")}
              >
                <option value="">{t("results.anyFiles")}</option>
                <option value={2}>≥ 2</option>
                <option value={3}>≥ 3</option>
                <option value={5}>≥ 5</option>
              </select>

              <select
                value={order}
                onChange={(event) => {
                  setOrder(event.target.value as DuplicateGroupOrder);
                  setPage(1);
                }}
                className={SELECT_CLASS}
                aria-label={t("results.order")}
              >
                <option value="file_size_desc">{t("results.orderSize")}</option>
                <option value="files_count_desc">{t("results.orderCount")}</option>
                <option value="recoverable_desc">{t("results.orderRecoverable")}</option>
              </select>
            </div>

            <div className="mt-3 flex flex-wrap items-center gap-2">
              <span className="text-xs text-text-muted">{t("results.export")}:</span>
              {(["csv", "json", "html"] as ExportFormat[]).map((format) => (
                <Button
                  key={format}
                  onClick={() => void handleExport(format)}
                  disabled={isExporting || selectedScanId === null}
                >
                  {t(
                    format === "csv"
                      ? "results.exportCsv"
                      : format === "json"
                        ? "results.exportJson"
                        : "results.exportHtml",
                  )}
                </Button>
              ))}
              {isExporting && (
                <span className="text-xs text-text-muted">{t("results.exporting")}</span>
              )}
            </div>
            {exportNotice !== null && (
              <p className="mt-2 break-all text-[11px] text-success">
                {t("results.exportSaved")}: {exportNotice}
              </p>
            )}
            {exportError !== null && (
              <p className="mt-2 text-[11px] text-danger">{exportError}</p>
            )}
          </Panel>
        )}

        {summary !== null && (
          <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
            <StatCard label={t("results.summaryGroups")} value={formatCount(summary.groups)} />
            <StatCard label={t("results.summaryFiles")} value={formatCount(summary.duplicateFiles)} />
            <StatCard label={t("results.summaryTotal")} value={formatBytes(summary.totalBytes)} />
            <StatCard
              label={t("results.summaryRecoverable")}
              value={formatBytes(summary.recoverableBytes)}
              accent
            />
          </div>
        )}

        {summary !== null && (
          <p className="text-xs text-text-muted">{t("results.recoverableNote")}</p>
        )}

        {groups !== null &&
          (groups.items.length === 0 ? (
            <Panel title={t("results.groupsTitle")}>
              <p className="text-sm font-medium">{t("results.noDuplicates")}</p>
              <p className="mt-1 text-xs text-text-muted">{t("results.noDuplicatesHint")}</p>
            </Panel>
          ) : (
            <div className="space-y-3">
              {groups.items.map((view) => {
                const keeperId = keepers[view.group.id] ?? view.files[0]?.id;
                return (
                  <GroupCard
                    key={view.group.id}
                    view={view}
                    keeperId={keeperId}
                    onKeep={(fileId) =>
                      setKeepers((previous) => ({ ...previous, [view.group.id]: fileId }))
                    }
                    onPreview={(file) => setPreviewFile(file)}
                    onQuarantine={() =>
                      setPendingQuarantine({
                        groupId: view.group.id,
                        fileIds: view.files
                          .filter((file) => file.id !== keeperId)
                          .map((file) => file.id),
                      })
                    }
                  />
                );
              })}
              <div className="flex items-center justify-between gap-3">
                <Button
                  disabled={page <= 1}
                  onClick={() => setPage((current) => Math.max(1, current - 1))}
                >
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
            </div>
          ))}

        {isLoading && <p className="text-xs text-text-muted">{t("results.loading")}</p>}
      </div>

      {pendingQuarantine !== null && (
        <ConfirmDialog
          title={t("results.quarantineConfirmTitle")}
          confirmLabel={t("results.quarantineConfirmAction")}
          tone="danger"
          isBusy={isQuarantining}
          onConfirm={() => void confirmQuarantine()}
          onCancel={() => setPendingQuarantine(null)}
        >
          <p>{t("results.quarantineConfirmBody")}</p>
          <p className="mt-2 text-[11px] text-text-muted">
            {formatCount(pendingQuarantine.fileIds.length)} {t("results.files")}
          </p>
        </ConfirmDialog>
      )}

      {previewFile !== null && (
        <PreviewDialog
          fileId={previewFile.id}
          fileName={previewFile.name}
          onClose={() => setPreviewFile(null)}
        />
      )}
    </PageSection>
  );
}

function StatCard({
  label,
  value,
  accent = false,
}: {
  label: string;
  value: string;
  accent?: boolean;
}) {
  return (
    <div
      className={`rounded-xl border p-4 ${
        accent ? "border-accent/40 bg-accent-soft/40" : "border-border-subtle bg-surface-1"
      }`}
    >
      <p className="text-[10px] uppercase tracking-wider text-text-muted">{label}</p>
      <p className="mt-1 font-mono text-lg text-text-primary">{value}</p>
    </div>
  );
}

function GroupCard({
  view,
  keeperId,
  onKeep,
  onPreview,
  onQuarantine,
}: {
  view: DuplicateGroupView;
  keeperId: number | undefined;
  onKeep: (fileId: number) => void;
  onPreview: (file: FileEntry) => void;
  onQuarantine: () => void;
}) {
  const { t } = useI18n();
  const { group, files } = view;

  // The backend sends at most 100 members per group; the rest load on demand.
  const [expanded, setExpanded] = useState(false);
  const [extraFiles, setExtraFiles] = useState<FileEntry[]>([]);
  const [nextPage, setNextPage] = useState(2);
  const [isLoadingMore, setIsLoadingMore] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);

  const allFiles = [...files, ...extraFiles];

  async function loadMore() {
    setIsLoadingMore(true);
    setLoadError(null);
    try {
      const page = await getGroupFiles(group.id, nextPage, MEMBER_PAGE_SIZE);
      setExtraFiles((previous) => [...previous, ...page.items]);
      setNextPage((current) => current + 1);
    } catch (cause) {
      setLoadError(String(cause));
    } finally {
      setIsLoadingMore(false);
    }
  }

  return (
    <div className="rounded-xl border border-border-subtle bg-surface-1 p-4">
      <div className="flex flex-wrap items-center gap-2">
        <Badge tone="success">{formatBytes(group.fileSize)}</Badge>
        <Badge>
          {formatCount(group.filesCount)} {t("results.files")}
        </Badge>
        <span dir="ltr" title={group.hash} className="font-mono text-[11px] text-text-muted">
          {group.hash.slice(0, 16)}…
        </span>
        <Button className="ms-auto" onClick={() => setExpanded((value) => !value)}>
          {expanded
            ? t("results.collapse")
            : `${t("results.showFiles")} (${formatCount(group.filesCount)})`}
        </Button>
      </div>

      {expanded && (
        <>
          <ul className="mt-3 space-y-1">
            {allFiles.map((file) => (
              <li
                key={file.id}
                className="flex items-center gap-3 rounded-md bg-surface-2/40 px-3 py-1.5"
              >
                <input
                  type="radio"
                  name={`keeper-${group.id}`}
                  checked={file.id === keeperId}
                  onChange={() => onKeep(file.id)}
                  aria-label={t("results.keepThis")}
                  title={t("results.keepThis")}
                  className="h-3.5 w-3.5 shrink-0 accent-[var(--color-accent)]"
                />
                <div className="min-w-0 flex-1">
                  <p className="truncate text-xs font-medium text-text-primary">{file.name}</p>
                  <p
                    dir="ltr"
                    title={file.path}
                    className="truncate text-start font-mono text-[11px] text-text-muted"
                  >
                    {file.path}
                  </p>
                </div>
                <span className="shrink-0 font-mono text-[11px] text-text-secondary">
                  {formatBytes(file.size)}
                </span>
                <Button onClick={() => onPreview(file)}>{t("results.preview")}</Button>
              </li>
            ))}
          </ul>

          <div className="mt-2 flex flex-wrap items-center gap-2">
            <span className="text-[11px] text-text-muted">
              {formatCount(allFiles.length)} / {formatCount(group.filesCount)}
            </span>
            {allFiles.length < group.filesCount && (
              <Button onClick={() => void loadMore()} disabled={isLoadingMore}>
                {isLoadingMore ? t("results.loadingMore") : t("results.showMore")}
              </Button>
            )}
            {loadError !== null && <span className="text-[11px] text-danger">{loadError}</span>}
          </div>
        </>
      )}

      <div className="mt-3 flex justify-end">
        <Button variant="danger" onClick={onQuarantine} disabled={group.filesCount < 2}>
          {t("results.quarantineOthers")}
        </Button>
      </div>
    </div>
  );
}
