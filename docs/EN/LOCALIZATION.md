# Maintaining translations

[简体中文](../CN/LOCALIZATION.md)

Under **Settings & storage → Language**, Flint supports Follow system, Simplified Chinese, and English. Follow system is the default. Chinese system locales, including zh-Hant, use Simplified Chinese. Other unsupported locales fall back to English.

## Implementation

- src/locales/zh-CN.json and en.json share keys. The Chinese source messages serve as stable lookup keys, while translations can change independently. React and the Rust native menus read the same files.
- src/i18n.ts resolves the locale, looks up messages, and interpolates values locally.
- src-tauri/src/preferences.rs writes preferences.json in the data directory using a temporary file and replacement. A failed write leaves the in-memory preference unchanged. Preferences are independent of service configuration.
- The main window and menu bar synchronize through the preferences-changed event. The WebView supplies the system language on startup. An explicit preference takes precedence.
- crates/flint-core/messages.json is the catalog of engine and desktop messages (errors, progress stages, log lines). Each has a stable code such as `port_in_use_by` and Chinese and English text with named placeholders. The engine returns `{"code", "params", "message"}`, where `message` is English and a parameter can itself be a message. The UI renders the code in the chosen locale (`describe()` in src/i18n.ts), and scripts and agents can branch on the code. Unknown codes fall back to `message`. Lines Flint writes into service logs, and messages printed by the CLI, are always English: English is Flint's working language, while the app UI follows the chosen language.

## Editing copy

Use t() with a complete message key and named parameters. Keep keys and placeholder sets identical in both resources. Treat command examples such as `${port}` as literal text. Translate Flint's empty-log placeholder but preserve user-provided names, paths, commands, versions, and logs. Native file pickers follow the operating system.

To add an engine message, add a code with both texts to messages.json and return `msg!("code", name = value)`. Never format a sentence in Rust. Keep ports, PIDs, paths and other diagnostic values as parameters. A Rust test fails if a code is used but missing from the catalog, defined but unused, or has mismatched placeholders.

## Adding a language

1. Add a locale JSON with the existing keys.
2. Extend Locale, LanguagePreference, the resource map, system-locale matching, and the settings selector.
3. Extend Rust Language, resolve_locale, and native-menu resource selection.
4. Test fallback, persistence, native menus, long strings, and accessible names in the actual UI.

Run npm run test:i18n for key and placeholder parity, static UI coverage, catalog messages, fallback, special-character interpolation, and nested errors. npm test also exercises Rust preference persistence, failure behavior, and service regressions. Check the native macOS UI separately.
