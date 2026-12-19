import type { ComponentType } from "react";
import { Sidebar } from "../components/Sidebar";
import { HistoryPage } from "../pages/HistoryPage";
import { QuarantinePage } from "../pages/QuarantinePage";
import { ResultsPage } from "../pages/ResultsPage";
import { ScanPage } from "../pages/ScanPage";
import { SettingsPage } from "../pages/SettingsPage";
import { useNavigation, type PageId } from "../store/navigation";

const PAGE_COMPONENTS: Record<PageId, ComponentType> = {
  scan: ScanPage,
  results: ResultsPage,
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
