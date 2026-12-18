import { I18nProvider } from "../i18n";
import { NavigationProvider } from "../store/navigation";
import { Shell } from "./Shell";

/**
 * Application root. Providers are composed here so that every page
 * receives internationalization and navigation state.
 */
export function App() {
  return (
    <I18nProvider>
      <NavigationProvider>
        <Shell />
      </NavigationProvider>
    </I18nProvider>
  );
}
