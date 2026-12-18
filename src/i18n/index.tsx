import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { ar } from "./ar";
import { en, type TranslationKey } from "./en";
import type { Direction, Language } from "./types";

interface I18nContextValue {
  language: Language;
  direction: Direction;
  setLanguage: (language: Language) => void;
  t: (key: TranslationKey) => string;
}

const STORAGE_KEY = "dhp.language";

const DICTIONARIES: Record<Language, Record<TranslationKey, string>> = { en, ar };

const I18nContext = createContext<I18nContextValue | null>(null);

function readStoredLanguage(): Language {
  const stored = window.localStorage.getItem(STORAGE_KEY);
  return stored === "ar" ? "ar" : "en";
}

/**
 * Lightweight i18n provider. Keeps the language in React state, persists it,
 * and keeps `<html lang>` and `<html dir>` in sync for RTL/LTR layout.
 */
export function I18nProvider({ children }: { children: ReactNode }) {
  const [language, setLanguage] = useState<Language>(readStoredLanguage);
  const direction: Direction = language === "ar" ? "rtl" : "ltr";

  useEffect(() => {
    document.documentElement.lang = language;
    document.documentElement.dir = direction;
    window.localStorage.setItem(STORAGE_KEY, language);
  }, [language, direction]);

  const t = useCallback(
    (key: TranslationKey) => DICTIONARIES[language][key],
    [language],
  );

  const value = useMemo<I18nContextValue>(
    () => ({ language, direction, setLanguage, t }),
    [language, direction, t],
  );

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nContextValue {
  const context = useContext(I18nContext);
  if (context === null) {
    throw new Error("useI18n must be used inside an I18nProvider.");
  }
  return context;
}

export type { TranslationKey } from "./en";
