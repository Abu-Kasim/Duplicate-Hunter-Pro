import { useI18n } from "../i18n";
import type { Language } from "../i18n/types";

const LANGUAGES: Language[] = ["en", "ar"];

/** Segmented English/Arabic switch. Changing the language also flips the layout direction. */
export function LanguageSwitcher() {
  const { language, setLanguage, t } = useI18n();

  return (
    <div
      role="group"
      aria-label={t("settings.language")}
      className="inline-flex rounded-lg border border-border-subtle bg-surface-2 p-0.5"
    >
      {LANGUAGES.map((candidate) => {
        const isActive = candidate === language;
        return (
          <button
            key={candidate}
            type="button"
            onClick={() => setLanguage(candidate)}
            aria-pressed={isActive}
            className={`rounded-md px-3 py-1 text-xs font-medium transition-colors ${
              isActive
                ? "bg-accent-soft text-text-primary"
                : "text-text-muted hover:text-text-secondary"
            }`}
          >
            {t(candidate === "en" ? "language.english" : "language.arabic")}
          </button>
        );
      })}
    </div>
  );
}
