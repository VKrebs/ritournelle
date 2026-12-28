// Which language of the app suits a browser. Apart from `language.ts`, so that Node runs it as it
// is, for its test.

/** The language of a code without its country: `pt` for `pt-BR`. */
function baseOf(code: string): string {
  const [base = ""] = code.split("-");
  // Norwegian Bokmål has two codes.
  return base === "no" ? "nb" : base;
}

/**
 * The first language of the browser that the app has: `fr` also serves `fr-CA`, and, for want of a
 * closer one, `pt-BR` serves `pt-PT`. English when there is none.
 */
export function preferredLanguage(wanted: readonly string[], languages: readonly string[]): string {
  for (const code of wanted) {
    const found =
      languages.find((language) => language === code) ??
      languages.find((language) => language === code.split("-")[0]) ??
      languages.find((language) => baseOf(language) === baseOf(code));
    if (found !== undefined) {
      return found;
    }
  }
  return "en";
}
