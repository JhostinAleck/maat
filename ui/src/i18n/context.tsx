import { createContext, useContext, type ReactNode } from "react";
import { defaultLocale, locales, type Locale, type Messages } from "./messages";

const MessagesContext = createContext<Messages>(locales[defaultLocale]);

export function LocaleProvider({ locale, children }: { locale: Locale; children: ReactNode }) {
  return <MessagesContext value={locales[locale]}>{children}</MessagesContext>;
}

export function useMessages(): Messages {
  return useContext(MessagesContext);
}
