import { useEffect, useState } from "react";
import { Button } from "./Button";
import { MediaViewer } from "./MediaViewer";
import { PdfViewer } from "./PdfViewer";
import { useI18n } from "../i18n";
import { getFilePreview } from "../services/previewService";
import type { FilePreview } from "../types/preview";
import { formatBytes } from "../utils/format";

interface PreviewDialogProps {
  fileId: number;
  fileName: string;
  onClose: () => void;
}

/**
 * Modal preview. The backend caps size and formats; unsupported, missing,
 * inaccessible, oversized and corrupted files each get a clear message.
 * The image is sent as a bounded base64 data URL, so no object URL needs to be
 * revoked; unmounting releases the data.
 */
export function PreviewDialog({ fileId, fileName, onClose }: PreviewDialogProps) {
  const { t } = useI18n();
  const [preview, setPreview] = useState<FilePreview | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setPreview(null);
    setError(null);
    getFilePreview(fileId)
      .then((result) => {
        if (!cancelled) setPreview(result);
      })
      .catch((cause: unknown) => {
        if (!cancelled) setError(String(cause));
      });
    return () => {
      cancelled = true;
    };
  }, [fileId]);

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-6"
      role="dialog"
      aria-modal="true"
      aria-label={fileName}
      onClick={onClose}
    >
      <div
        className="flex max-h-[85vh] w-full max-w-3xl flex-col rounded-xl border border-border-strong bg-surface-1 p-5 shadow-xl"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="flex items-center justify-between gap-3">
          <h2 dir="auto" title={fileName} className="min-w-0 truncate text-sm font-semibold">
            {fileName}
          </h2>
          <Button onClick={onClose}>{t("common.close")}</Button>
        </div>
        <div className="mt-3 min-h-0 flex-1 overflow-auto">
          {error !== null && <p className="text-xs text-danger">{error}</p>}
          {preview === null && error === null && (
            <p className="text-xs text-text-muted">{t("preview.loading")}</p>
          )}
          {preview !== null && <PreviewBody preview={preview} />}
        </div>
      </div>
    </div>
  );
}

function PreviewBody({ preview }: { preview: FilePreview }) {
  const { t } = useI18n();
  const content = preview.content;

  switch (content.kind) {
    case "image":
      return (
        <img
          src={`data:${content.mime};base64,${content.dataBase64}`}
          alt={preview.name}
          className="mx-auto max-h-[70vh] max-w-full object-contain"
        />
      );
    case "text":
      return (
        <div>
          <pre
            dir="auto"
            className="whitespace-pre-wrap break-all font-mono text-xs text-text-secondary"
          >
            {content.content}
          </pre>
          {content.truncated && (
            <p className="mt-2 text-[11px] text-warning">{t("preview.truncated")}</p>
          )}
        </div>
      );
    case "media":
      return <MediaViewer preview={preview} />;
    case "pdf":
      return <PdfViewer preview={preview} />;
    case "unsupported":
      return (
        <p className="text-xs text-text-secondary">
          {t("preview.unsupported")}
          {content.extension !== null && ` (.${content.extension})`}
        </p>
      );
    case "missing":
      return <p className="text-xs text-warning">{t("preview.missing")}</p>;
    case "access_denied":
      return <p className="text-xs text-danger">{t("preview.accessDenied")}</p>;
    case "too_large":
      return (
        <p className="text-xs text-warning">
          {t("preview.tooLarge")} ({formatBytes(content.size)} &gt; {formatBytes(content.limit)})
        </p>
      );
    case "corrupted":
      return (
        <p className="text-xs text-danger">
          {t("preview.corrupted")}: {content.message}
        </p>
      );
  }
}
