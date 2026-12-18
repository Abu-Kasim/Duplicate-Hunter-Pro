import type { TranslationKey } from "../i18n";
import { useI18n } from "../i18n";
import { useNavigation, type PageId } from "../store/navigation";
import { Icon, type IconName } from "./Icon";
import { LanguageSwitcher } from "./LanguageSwitcher";

interface NavItem {
  id: PageId;
  labelKey: TranslationKey;
  icon: IconName;
}

const NAV_ITEMS: NavItem[] = [
  { id: "dashboard", labelKey: "nav.dashboard", icon: "dashboard" },
  { id: "scan", labelKey: "nav.scan", icon: "scan" },
  { id: "results", labelKey: "nav.results", icon: "results" },
  { id: "images", labelKey: "nav.images", icon: "images" },
  { id: "video", labelKey: "nav.video", icon: "video" },
  { id: "quarantine", labelKey: "nav.quarantine", icon: "quarantine" },
  { id: "history", labelKey: "nav.history", icon: "history" },
  { id: "settings", labelKey: "nav.settings", icon: "settings" },
];

export function Sidebar() {
  const { t } = useI18n();
  const { activePage, navigate } = useNavigation();

  return (
    <aside className="flex w-60 shrink-0 flex-col border-e border-border-subtle bg-surface-1">
      <div className="px-5 pb-4 pt-6">
        <div className="flex items-center gap-2.5">
          <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-accent text-sm font-bold text-white">
            DH
          </div>
          <p className="text-sm font-semibold leading-tight">{t("app.name")}</p>
        </div>
      </div>

      <nav className="flex-1 space-y-0.5 overflow-y-auto px-3">
        {NAV_ITEMS.map((item) => {
          const isActive = item.id === activePage;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => navigate(item.id)}
              aria-current={isActive ? "page" : undefined}
              className={`flex w-full items-center gap-2.5 rounded-lg px-3 py-2 text-start text-[13px] transition-colors ${
                isActive
                  ? "bg-accent-soft text-text-primary"
                  : "text-text-secondary hover:bg-surface-2 hover:text-text-primary"
              }`}
            >
              <Icon name={item.icon} />
              {t(item.labelKey)}
            </button>
          );
        })}
      </nav>

      <div className="border-t border-border-subtle p-4">
        <LanguageSwitcher />
      </div>
    </aside>
  );
}
