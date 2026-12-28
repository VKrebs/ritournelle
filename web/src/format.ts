// How a text of a language file is read. The app and the checks of the texts both use this, so that
// they cannot disagree. Nothing here depends on Vite, so that Node runs it as it is.
import { IntlMessageFormat } from "intl-messageformat";

/** Reads a text in the ICU message format, and stops with an error if it cannot. */
export function readMessage(message: string, language: string): IntlMessageFormat {
  // A text holds no markup, so `<` is a plain character.
  return new IntlMessageFormat(message, language, undefined, { ignoreTag: true });
}

export function formatText(
  message: string,
  language: string,
  values?: Record<string, string | number>,
): string {
  // Only a value that is not a string or a number would give anything but one string.
  return String(readMessage(message, language).format(values));
}
