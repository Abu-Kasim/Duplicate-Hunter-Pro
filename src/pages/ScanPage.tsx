import { useEffect, useState } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { Button } from "../components/Button";
import { DrivePicker } from "../components/DrivePicker";
import { PageSection } from "../components/PageSection";
import { Panel } from "../components/Panel";
import { PathListItem } from "../components/PathListItem";
import { ScanStatusBadge } from "../components/ScanStatusBadge";
import { useI18n, type TranslationKey } from "../i18n";
import { pickFolders } from "../services/folderDialog";
import { isTauriRuntime } from "../services/ipc";
import {
  cancelScan,
  listDrives,
  onScanProgress,
  startScan,
  validateScanRoots,
} from "../services/scanService";
import type {
  DriveInfo,
  RootPathIssue,
  RootPathIssueKind,
  ScanConfig,
  ScanProgress,
  ScanStatus,
} from "../types/scan";
import { formatBytes, formatCount } from "../utils/format";

interface Notice {
  tone: "warning" | "danger";
  title: string;
  body: string;
}

const ISSUE_LABEL_KEYS: Record<RootPathIssueKind, TranslationKey> = {
  not_found: "scan.issueNotFound",
  not_a_directory: "scan.issueNotADirectory",
  access_denied: "scan.issueAccessDenied",
  duplicate: "scan.issueDuplicate",
  overlaps_with: "scan.issueOverlaps",
  invalid_path: "scan.issueInvalidPath",
};

const SUMMARY_KEYS: Record<ScanStatus, TranslationKey> = {
  pending: "scan.summaryRunning",
  running: "scan.summaryRunning",
  paused: "scan.summaryRunning",
  completed: "scan.summaryCompleted",
  cancelled: "scan.summaryCancelled",
  failed: "scan.summaryFailed",
};

export function ScanPage() {
  const { t } = useI18n();
  const desktop = isTauriRuntime();

  const [rootPaths, setRootPaths] = useState<string[]>([]);
  const [excludedPaths, setExcludedPaths] = useState<string[]>([]);
  const [includeSubfolders, setIncludeSubfolders] = useState(true);
  const [issues, setIssues] = useState<RootPathIssue[]>([]);
  const [drives, setDrives] = useState<DriveInfo[] | null>(null);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [isBusy, setIsBusy] = useState(false);

  const [activeScanId, setActiveScanId] = useState<number | null>(null);
  const [progress, setProgress] = useState<ScanProgress | null>(null);
  const [finalSummary, setFinalSummary] = useState<ScanProgress | null>(null);
  const [isCancelling, setIsCancelling] = useState(false);

  const scanning = activeScanId !== null;

  // Subscribe once to the real progress events emitted by the Rust worker.
  useEffect(() => {
    if (!desktop) return;

    let unlisten: UnlistenFn | undefined;
    let disposed = false;

    onScanProgress((update) => {
      setProgress(update);
      if (update.status !== "running" && update.status !== "pending") {
        setFinalSummary(update);
        setActiveScanId(null);
        setIsCancelling(false);
      }
    })
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch(() => {
        // Events are unavailable outside the desktop runtime; the UI already
        // explains that when the user tries to scan.
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [desktop]);

  function showDesktopOnly() {
    setNotice({
      tone: "warning",
      title: t("scan.desktopOnlyTitle"),
      body: t("scan.desktopOnlyBody"),
    });
  }

  /**
   * Validates the current roots plus new candidates in Rust and keeps the
   * accepted list. Rejected paths stay visible instead of being dropped.
   */
  async function applyCandidates(candidates: string[]) {
    setIsBusy(true);
    try {
      const report = await validateScanRoots([...rootPaths, ...candidates]);
      setRootPaths(report.accepted.map((root) => root.path));
      setIssues(report.rejected);
    } catch (error) {
      setNotice({
        tone: "danger",
        title: t("scan.validationFailed"),
        body: String(error),
      });
    } finally {
      setIsBusy(false);
    }
  }

  async function addFolders() {
    if (!desktop) {
      showDesktopOnly();
      return;
    }
    setNotice(null);
    try {
      const selected = await pickFolders(t("scan.folderDialogTitle"));
      // Cancellation resolves to an empty list and is not an error.
      if (selected.length > 0) await applyCandidates(selected);
    } catch (error) {
      setNotice({ tone: "danger", title: t("scan.pickerFailed"), body: String(error) });
    }
  }

  async function addExclusions() {
    if (!desktop) {
      showDesktopOnly();
      return;
    }
    setNotice(null);
    try {
      const selected = await pickFolders(t("scan.exclusionDialogTitle"));
      if (selected.length === 0) return;
      setExcludedPaths((previous) => [...new Set([...previous, ...selected])]);
    } catch (error) {
      setNotice({ tone: "danger", title: t("scan.pickerFailed"), body: String(error) });
    }
  }

  async function openDrivePicker() {
    if (!desktop) {
      showDesktopOnly();
      return;
    }
    setNotice(null);
    try {
      setDrives(await listDrives());
    } catch (error) {
      setNotice({ tone: "danger", title: t("scan.pickerFailed"), body: String(error) });
    }
  }

  function removeRoot(path: string) {
    setRootPaths((previous) => previous.filter((candidate) => candidate !== path));
    setIssues((previous) => previous.filter((issue) => issue.path !== path));
  }

  function removeExclusion(path: string) {
    setExcludedPaths((previous) => previous.filter((candidate) => candidate !== path));
  }

  function clearAll() {
    setRootPaths([]);
    setIssues([]);
    setDrives(null);
    setNotice(null);
  }

  async function handleStartScan() {
    if (!desktop) {
      showDesktopOnly();
      return;
    }
    if (rootPaths.length === 0) {
      setNotice({
        tone: "warning",
        title: t("scan.noRootsTitle"),
        body: t("scan.noRootsBody"),
      });
      return;
    }

    const configuration: ScanConfig = {
      roots: rootPaths,
      excludedPaths,
      minFileSize: null,
      maxFileSize: null,
      followSymlinks: false,
      includeSubfolders,
    };

    setNotice(null);
    setProgress(null);
    setFinalSummary(null);
    try {
      const scanId = await startScan(configuration);
      setActiveScanId(scanId);
    } catch (error) {
      setNotice({ tone: "danger", title: t("scan.startFailed"), body: String(error) });
    }
  }

  async function handleCancelScan() {
    if (activeScanId === null) return;
    setIsCancelling(true);
    try {
      await cancelScan(activeScanId);
    } catch (error) {
      setIsCancelling(false);
      setNotice({ tone: "danger", title: t("scan.cancelFailed"), body: String(error) });
    }
  }

  const selectionLocked = scanning || isBusy;

  return (
    <PageSection title={t("scan.title")} description={t("scan.description")}>
      <div className="space-y-4">
        {notice !== null && <NoticeBanner notice={notice} onClose={() => setNotice(null)} />}

        <Panel title={t("scan.rootsTitle")}>
          <div className="flex flex-wrap gap-2">
            <Button variant="primary" onClick={() => void addFolders()} disabled={selectionLocked}>
              {t("scan.addFolder")}
            </Button>
            <Button onClick={() => void openDrivePicker()} disabled={selectionLocked}>
              {t("scan.addDrive")}
            </Button>
            <Button
              variant="danger"
              onClick={clearAll}
              disabled={selectionLocked || (rootPaths.length === 0 && issues.length === 0)}
            >
              {t("scan.clearAll")}
            </Button>
          </div>

          {rootPaths.length === 0 ? (
            <p className="mt-4 text-xs text-text-muted">{t("scan.rootsEmpty")}</p>
          ) : (
            <ul className="mt-4 space-y-1.5">
              {rootPaths.map((path) => (
                <PathListItem
                  key={path}
                  path={path}
                  actionLabel={t("scan.remove")}
                  onAction={() => removeRoot(path)}
                />
              ))}
            </ul>
          )}

          {issues.length > 0 && <RejectedPaths issues={issues} />}
        </Panel>

        {drives !== null && (
          <DrivePicker
            drives={drives}
            onAdd={(root) => {
              setDrives(null);
              void applyCandidates([root]);
            }}
            onClose={() => setDrives(null)}
          />
        )}

        <Panel title={t("scan.optionsTitle")}>
          <label className="flex items-start gap-2.5">
            <input
              type="checkbox"
              checked={includeSubfolders}
              onChange={(event) => setIncludeSubfolders(event.target.checked)}
              disabled={selectionLocked}
              className="mt-0.5 h-4 w-4 accent-[var(--color-accent)]"
            />
            <span>
              <span className="block text-sm font-medium">{t("scan.includeSubfolders")}</span>
              <span className="mt-0.5 block text-xs text-text-muted">
                {t("scan.includeSubfoldersHint")}
              </span>
            </span>
          </label>
        </Panel>

        <Panel title={t("scan.exclusionsTitle")}>
          <Button onClick={() => void addExclusions()} disabled={selectionLocked}>
            {t("scan.addExclusion")}
          </Button>
          {excludedPaths.length === 0 ? (
            <p className="mt-3 text-xs text-text-muted">{t("scan.exclusionsEmpty")}</p>
          ) : (
            <ul className="mt-3 space-y-1.5">
              {excludedPaths.map((path) => (
                <PathListItem
                  key={path}
                  path={path}
                  actionLabel={t("scan.remove")}
                  onAction={() => removeExclusion(path)}
                />
              ))}
            </ul>
          )}
        </Panel>

        <div className="flex flex-wrap items-center gap-2">
          <Button variant="primary" onClick={() => void handleStartScan()} disabled={selectionLocked}>
            {t("scan.startScan")}
          </Button>
          <Button
            onClick={() => void handleCancelScan()}
            disabled={!scanning || isCancelling}
            title={scanning ? undefined : t("scan.cancelUnavailable")}
          >
            {t("scan.cancelScan")}
          </Button>
          {isCancelling && <span className="text-xs text-text-muted">{t("scan.cancelRequested")}</span>}
          {isBusy && <span className="text-xs text-text-muted">{t("scan.validating")}</span>}
        </div>

        {progress !== null && (
          <Panel title={t("scan.progressTitle")}>
            <div className="mb-3 flex flex-wrap items-center gap-2">
              <ScanStatusBadge status={progress.status} />
              {progress.currentPath !== null && (
                <span
                  dir="ltr"
                  title={progress.currentPath}
                  className="min-w-0 flex-1 truncate text-end font-mono text-[11px] text-text-muted"
                >
                  {progress.currentPath}
                </span>
              )}
            </div>
            <ScanCounters progress={progress} />
          </Panel>
        )}

        {finalSummary !== null && (
          <Panel title={t("scan.summaryTitle")}>
            <div className="mb-3 flex flex-wrap items-center gap-2">
              <ScanStatusBadge status={finalSummary.status} />
              <span className="text-xs text-text-secondary">{t(SUMMARY_KEYS[finalSummary.status])}</span>
            </div>
            <ScanCounters progress={finalSummary} />
          </Panel>
        )}
      </div>
    </PageSection>
  );
}

function ScanCounters({ progress }: { progress: ScanProgress }) {
  const { t } = useI18n();
  const counters: Array<{ label: TranslationKey; value: string }> = [
    { label: "scan.counterDiscovered", value: formatCount(progress.filesDiscovered) },
    { label: "scan.counterSaved", value: formatCount(progress.filesSaved) },
    { label: "scan.counterSkipped", value: formatCount(progress.filesSkipped) },
    { label: "scan.counterDirectories", value: formatCount(progress.directoriesVisited) },
    { label: "scan.counterBytes", value: formatBytes(progress.bytesDiscovered) },
    { label: "scan.counterHashed", value: formatCount(progress.filesHashed) },
    { label: "scan.counterReused", value: formatCount(progress.filesReused) },
    { label: "scan.counterBytesHashed", value: formatBytes(progress.bytesHashed) },
    { label: "scan.counterDuplicateGroups", value: formatCount(progress.duplicateGroups) },
    { label: "scan.counterErrors", value: formatCount(progress.errors) },
    { label: "scan.counterHashingErrors", value: formatCount(progress.hashingErrors) },
  ];

  return (
    <dl className="grid grid-cols-2 gap-2 sm:grid-cols-3">
      {counters.map((counter) => (
        <div
          key={counter.label}
          className="rounded-lg border border-border-subtle bg-surface-2/40 px-3 py-2"
        >
          <dt className="text-[10px] uppercase tracking-wider text-text-muted">{t(counter.label)}</dt>
          <dd className="mt-0.5 font-mono text-sm text-text-primary">{counter.value}</dd>
        </div>
      ))}
    </dl>
  );
}

function NoticeBanner({ notice, onClose }: { notice: Notice; onClose: () => void }) {
  const { t } = useI18n();
  const isDanger = notice.tone === "danger";

  return (
    <div
      className={`rounded-xl border p-4 ${
        isDanger ? "border-danger/30 bg-danger/10" : "border-warning/30 bg-warning/10"
      }`}
    >
      <div className="flex items-start justify-between gap-3">
        <div>
          <p className={`text-xs font-semibold ${isDanger ? "text-danger" : "text-warning"}`}>
            {notice.title}
          </p>
          <p className="mt-1 text-xs leading-relaxed text-text-secondary">{notice.body}</p>
        </div>
        <button
          type="button"
          onClick={onClose}
          className="shrink-0 text-xs text-text-muted transition-colors hover:text-text-primary"
        >
          {t("common.close")}
        </button>
      </div>
    </div>
  );
}

function RejectedPaths({ issues }: { issues: RootPathIssue[] }) {
  const { t } = useI18n();

  return (
    <div className="mt-4 rounded-lg border border-warning/30 bg-warning/5 p-3">
      <p className="text-[11px] font-semibold uppercase tracking-wider text-warning">
        {t("scan.rejectedTitle")}
      </p>
      <ul className="mt-2 space-y-1.5">
        {issues.map((issue, index) => (
          <li key={`${issue.kind}-${index}-${issue.path}`} className="text-xs text-text-secondary">
            <span dir="ltr" className="font-mono text-text-muted">
              {issue.path}
            </span>
            <span className="ms-2">{t(ISSUE_LABEL_KEYS[issue.kind])}</span>
            {issue.conflictsWith !== null && (
              <span dir="ltr" className="ms-1 font-mono text-[11px] text-text-muted">
                ({issue.conflictsWith})
              </span>
            )}
          </li>
        ))}
      </ul>
    </div>
  );
}
