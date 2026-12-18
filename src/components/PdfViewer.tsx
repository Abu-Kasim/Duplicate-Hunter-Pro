import { useEffect, useRef, useState } from "react";
import * as pdfjsLib from "pdfjs-dist";
import workerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";
import { useI18n } from "../i18n";
import type { FilePreview, PreviewContent } from "../types/preview";
import { pdfErrorKind, type PdfErrorKind } from "../utils/pdfError";

pdfjsLib.GlobalWorkerOptions.workerSrc = workerUrl;

type PdfContent = Extract<PreviewContent, { kind: "pdf" }>;

const ZOOM_STEPS = [0.75, 1, 1.25, 1.5, 2];
/** Hard cap for one rendered page canvas (pixels). */
const MAX_CANVAS_PIXELS = 4096 * 4096;

const ERROR_KEYS: Record<PdfErrorKind, "preview.pdfPassword" | "preview.pdfCorrupted" | "preview.pdfMissing" | "preview.pdfFailed"> = {
  password: "preview.pdfPassword",
  corrupted: "preview.pdfCorrupted",
  missing: "preview.pdfMissing",
  unknown: "preview.pdfFailed",
};

/**
 * PDF viewer built on pdf.js (pinned version).
 *
 * - Bytes come from the bounded dhpmedia stream (file_id only).
 * - Embedded PDF JavaScript is never executed: scripting is not enabled and
 *   eval support is disabled; only the page canvas is rendered (no annotation
 *   layer, so links are not interactive).
 * - No external resources: no remote fonts, cmaps or standard fonts are
 *   configured; everything loads from the local bundle.
 * - One page is rendered at a time; the document and the render task are
 *   destroyed on file switch and unmount.
 */
export function PdfViewer({ preview }: { preview: FilePreview }) {
  const { t } = useI18n();
  const content = preview.content as PdfContent;
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const documentRef = useRef<pdfjsLib.PDFDocumentProxy | null>(null);
  const renderTaskRef = useRef<pdfjsLib.RenderTask | null>(null);

  const [pageCount, setPageCount] = useState(0);
  const [page, setPage] = useState(1);
  const [zoomIndex, setZoomIndex] = useState(1);
  const [errorKind, setErrorKind] = useState<PdfErrorKind | null>(null);
  const [isLoading, setIsLoading] = useState(true);

  // Load one document per file; destroy it on switch or unmount.
  useEffect(() => {
    let cancelled = false;
    setIsLoading(true);
    setErrorKind(null);
    setPage(1);
    setPageCount(0);

    const loadingTask = pdfjsLib.getDocument({
      url: content.url,
      disableAutoFetch: true,
      rangeChunkSize: 256 * 1024,
    });

    loadingTask.promise
      .then((document) => {
        if (cancelled) {
          // Already closing: release the document and worker, ignoring a
          // rejection during teardown.
          loadingTask.destroy().catch(() => {});
          return;
        }
        documentRef.current = document;
        setPageCount(document.numPages);
        setIsLoading(false);
      })
      .catch((cause: unknown) => {
        if (!cancelled) {
          setErrorKind(pdfErrorKind(cause));
          setIsLoading(false);
        }
      });

    return () => {
      cancelled = true;
      renderTaskRef.current?.cancel();
      renderTaskRef.current = null;
      documentRef.current = null;
      // Destroys the document, the render queue and the worker.
      loadingTask.destroy().catch(() => {});
    };
  }, [content.url]);

  // Render the current page at the current zoom.
  useEffect(() => {
    const document = documentRef.current;
    const canvas = canvasRef.current;
    if (document === null || canvas === null || pageCount === 0) return;

    let cancelled = false;
    renderTaskRef.current?.cancel();

    document
      .getPage(page)
      .then((pdfPage) => {
        if (cancelled) return;
        const viewport = pdfPage.getViewport({ scale: ZOOM_STEPS[zoomIndex] });
        if (viewport.width * viewport.height > MAX_CANVAS_PIXELS) return;
        const context = canvas.getContext("2d");
        if (context === null) return;
        canvas.width = Math.floor(viewport.width);
        canvas.height = Math.floor(viewport.height);
        const task = pdfPage.render({ canvas, canvasContext: context, viewport });
        renderTaskRef.current = task;
        task.promise.catch(() => {
          // Cancelled renders reject by design; nothing to report.
        });
      })
      .catch(() => {
        // The document may have been destroyed while loading.
      });

    return () => {
      cancelled = true;
    };
  }, [page, zoomIndex, pageCount]);

  if (errorKind !== null) {
    return <p className="text-xs text-warning">{t(ERROR_KEYS[errorKind])}</p>;
  }

  return (
    <div className="flex flex-col items-center gap-3">
      <div className="flex flex-wrap items-center justify-center gap-2">
        <button
          type="button"
          onClick={() => setPage((current) => Math.max(1, current - 1))}
          disabled={page <= 1}
          className="rounded-md border border-border-subtle bg-surface-2 px-2.5 py-1 text-xs disabled:opacity-40"
        >
          {t("preview.pdfPrevious")}
        </button>
        <span className="font-mono text-xs text-text-secondary">
          {t("preview.pdfPage")} {page} / {pageCount}
        </span>
        <button
          type="button"
          onClick={() => setPage((current) => Math.min(pageCount, current + 1))}
          disabled={page >= pageCount}
          className="rounded-md border border-border-subtle bg-surface-2 px-2.5 py-1 text-xs disabled:opacity-40"
        >
          {t("preview.pdfNext")}
        </button>
        <button
          type="button"
          onClick={() => setZoomIndex((current) => Math.max(0, current - 1))}
          disabled={zoomIndex <= 0}
          className="rounded-md border border-border-subtle bg-surface-2 px-2.5 py-1 text-xs disabled:opacity-40"
        >
          {t("preview.pdfZoomOut")}
        </button>
        <button
          type="button"
          onClick={() => setZoomIndex((current) => Math.min(ZOOM_STEPS.length - 1, current + 1))}
          disabled={zoomIndex >= ZOOM_STEPS.length - 1}
          className="rounded-md border border-border-subtle bg-surface-2 px-2.5 py-1 text-xs disabled:opacity-40"
        >
          {t("preview.pdfZoomIn")}
        </button>
      </div>

      {isLoading && <p className="text-xs text-text-muted">{t("preview.pdfLoading")}</p>}
      <canvas ref={canvasRef} className="max-w-full rounded-md border border-border-subtle bg-white" />
    </div>
  );
}
