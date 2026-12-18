// @vitest-environment jsdom
import { cleanup, render, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nProvider } from "../i18n";
import type { FilePreview } from "../types/preview";
import { PdfViewer } from "./PdfViewer";

const mocks = vi.hoisted(() => {
  const cancel = vi.fn();
  const destroy = vi.fn(() => Promise.resolve());
  const renderTask = { promise: Promise.resolve(), cancel };
  const page = {
    getViewport: ({ scale }: { scale: number }) => ({
      width: 400 * scale,
      height: 300 * scale,
    }),
    render: vi.fn(() => renderTask),
  };
  const documentProxy = {
    numPages: 3,
    getPage: vi.fn(() => Promise.resolve(page)),
  };
  const loadingTask = { promise: Promise.resolve(documentProxy), destroy };
  return { cancel, destroy, loadingTask, documentProxy };
});

vi.mock("pdfjs-dist", () => ({
  GlobalWorkerOptions: { workerSrc: "" },
  getDocument: () => mocks.loadingTask,
}));
vi.mock("pdfjs-dist/build/pdf.worker.min.mjs?url", () => ({ default: "worker.js" }));

const preview: FilePreview = {
  fileId: 3,
  path: "C:\\data\\doc.pdf",
  name: "doc.pdf",
  size: 100,
  content: { kind: "pdf", url: "http://dhpmedia.localhost/3", size: 100 },
};

describe("PdfViewer lifecycle", () => {
  afterEach(() => {
    cleanup();
    mocks.destroy.mockClear();
    mocks.cancel.mockClear();
  });

  it("destroys the loading task on unmount", async () => {
    const { unmount, findByText } = render(
      <I18nProvider>
        <PdfViewer preview={preview} />
      </I18nProvider>,
    );
    await findByText(/Page 1 \/ 3/);

    unmount();

    expect(mocks.destroy).toHaveBeenCalled();
  });

  it("cancels the running render on unmount", async () => {
    const { unmount, findByText } = render(
      <I18nProvider>
        <PdfViewer preview={preview} />
      </I18nProvider>,
    );
    await findByText(/Page 1 \/ 3/);
    await waitFor(() => expect(mocks.documentProxy.getPage).toHaveBeenCalled());

    unmount();

    expect(mocks.cancel).toHaveBeenCalled();
  });

  it("attaches a rejection handler to destroy", () => {
    // A thenable that records whether a catch handler was attached.
    const catchSpy = vi.fn();
    const rejectingThenable = { then: () => {}, catch: catchSpy };
    mocks.destroy.mockReturnValueOnce(rejectingThenable as unknown as Promise<void>);

    const { unmount } = render(
      <I18nProvider>
        <PdfViewer preview={preview} />
      </I18nProvider>,
    );

    unmount();

    expect(catchSpy).toHaveBeenCalled();
  });
});
