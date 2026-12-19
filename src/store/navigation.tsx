import { createContext, useContext, useMemo, useState, type ReactNode } from "react";

/**
 * v0.1.0 exposes only the working sections. Dashboard and the Phase 5
 * placeholders (image similarity, video analysis) were removed by owner
 * decision; Git history keeps them for future work.
 */
export type PageId = "scan" | "results" | "quarantine" | "history" | "settings";

interface NavigationContextValue {
  activePage: PageId;
  navigate: (page: PageId) => void;
  /** Scan selected from the history page, consumed by the results page. */
  resultsScanId: number | null;
  /** Opens the results page for a specific scan. */
  openResults: (scanId: number) => void;
}

const NavigationContext = createContext<NavigationContextValue | null>(null);

/**
 * Minimal navigation store. A routing library is intentionally not used;
 * pages are switched in memory and can later be backed by a router.
 */
export function NavigationProvider({ children }: { children: ReactNode }) {
  const [activePage, setActivePage] = useState<PageId>("scan");
  const [resultsScanId, setResultsScanId] = useState<number | null>(null);

  const value = useMemo<NavigationContextValue>(
    () => ({
      activePage,
      navigate: setActivePage,
      resultsScanId,
      openResults: (scanId: number) => {
        setResultsScanId(scanId);
        setActivePage("results");
      },
    }),
    [activePage, resultsScanId],
  );

  return <NavigationContext.Provider value={value}>{children}</NavigationContext.Provider>;
}

export function useNavigation(): NavigationContextValue {
  const context = useContext(NavigationContext);
  if (context === null) {
    throw new Error("useNavigation must be used inside a NavigationProvider.");
  }
  return context;
}
