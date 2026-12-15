import zh from "./locales/zh-CN.json";
import en from "./locales/en.json";
import engineMessages from "../crates/flint-core/messages.json";

export type Locale = "zh-CN" | "en";
export type LanguagePreference = "system" | Locale;
export type Preferences = {
  language: LanguagePreference;
  locale: Locale;
  checkUpdates?: boolean;
  /** Light or dark colours; "system" follows the operating system. */
  theme?: ThemePreference;
};
export type ThemePreference = "system" | "light" | "dark";
export const locales: Record<Locale, Record<string, string>> = {
  "zh-CN": zh,
  en,
};
/**
 * Catalog entries can carry their own translations (`translations` in
 * registry/<id>.json), so packages from the online catalog are translated
 * without a Flint update. Entries built into Flint win.
 */
export function addCatalogTranslations(
  packages: {
    translations?: Partial<Record<Locale, Record<string, string>>>;
  }[],
) {
  for (const p of packages) {
    for (const [locale, entries] of Object.entries(p.translations ?? {})) {
      if (!(locale in locales)) continue;
      for (const [key, value] of Object.entries(entries ?? {})) {
        if (typeof value !== "string") continue;
        if (!Object.hasOwn(locales[locale as Locale], key))
          locales[locale as Locale][key] = value;
        // English text is its own English translation; without this, the
        // English UI would fall back to the Chinese entry.
        if (!Object.hasOwn(locales.en, key)) locales.en[key] = key;
      }
    }
  }
}
export function resolveLocale(
  language: LanguagePreference,
  systemLocale: string,
): Locale {
  return language === "system"
    ? systemLocale.toLowerCase().startsWith("zh")
      ? "zh-CN"
      : "en"
    : language;
}
export function translate(
  locale: Locale,
  key: string,
  values: Record<string, string | number> = {},
): string {
  const message = Object.hasOwn(locales[locale], key)
    ? locales[locale][key]
    : Object.hasOwn(locales["zh-CN"], key)
      ? locales["zh-CN"][key]
      : key;
  // Only supplied placeholders are replaced. Runtime syntax such as ${port} stays literal.
  return message.replace(/\{(\w+)\}/g, (match, name) =>
    Object.hasOwn(values, name) ? String(values[name]) : match,
  );
}
/** A message from the engine or the desktop shell: a stable code plus parameters. */
export type EngineMessage = {
  code: string;
  params: Record<string, string | EngineMessage>;
  message: string;
};
const catalog = engineMessages as Record<string, Record<Locale, string>>;
const isEngineMessage = (value: unknown): value is EngineMessage =>
  typeof value === "object" &&
  value !== null &&
  typeof (value as EngineMessage).code === "string" &&
  typeof (value as EngineMessage).params === "object";
function renderMessage(
  locale: Locale,
  m: EngineMessage,
  depth: number,
): string {
  const template = catalog[m.code]?.[locale] ?? m.message ?? m.code;
  // Parameters are data: a ${port} inside one stays literal.
  return template.replace(/\{(\w+)\}/g, (match, name) => {
    if (!Object.hasOwn(m.params ?? {}, name)) return match;
    const value = m.params[name];
    return isEngineMessage(value) && depth < 4
      ? renderMessage(locale, value, depth + 1)
      : String(isEngineMessage(value) ? value.message : value);
  });
}
/**
 * Text for anything shown as a status or error: an engine message is rendered
 * from its code, a UI key is translated, and other text (raw logs, user input,
 * a JavaScript error) is shown unchanged.
 */
export function describe(locale: Locale, value: unknown): string {
  if (value === null || value === undefined) return "";
  if (isEngineMessage(value)) return renderMessage(locale, value, 0);
  const text = String(value);
  return Object.hasOwn(locales[locale], text) ? translate(locale, text) : text;
}
