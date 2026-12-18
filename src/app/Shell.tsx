import type { ComponentType } from "react";
import { Sidebar } from "../components/Sidebar";
import { DashboardPage } from "../pages/DashboardPage";
import { HistoryPage } from "../pages/HistoryPage";
import { ImageSimilarityPage } from "../pages/ImageSimilarityPage";
import { QuarantinePage } from "../pages/QuarantinePage";
import { ResultsPage } from "../pages/ResultsPage";
import { ScanPage } from "../pages/ScanPage";
import { SettingsPage } from "../pages/SettingsPage";
import { VideoAnalysisPage } from "../pages/VideoAnalysisPage";
import { useNavigation, type PageId } from "../store/navigation";

const PAGE_COMPONENTS: Record<PageId, ComponentType> = {
  dashboard: DashboardPage,
  scan: ScanPage,
  results: ResultsPage,
  images: ImageSimilarityPage,
  video: VideoAnalysisPage,
  quarantine: QuarantinePage,
  history: HistoryPage,
  settings: SettingsPage,
};

/**
 * Main window layout: fixed sidebar plus a scrollable content area.
 */
export function Shell() {
  const { activePage } = useNavigation();
  const ActivePage = PAGE_COMPONENTS[activePage];

  return (
    <div className="flex h-full bg-surface-0 text-text-primary">
      <Sidebar />
      <main className="flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-5xl px-8 py-8">
          <ActivePage />
        </div>
      </main>
    </div>
  );
}
