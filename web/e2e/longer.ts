// A language whose texts are longer than the English ones, to see that the screens have room, and
// whose marks show a text that did not come from a language file. Only the tests make it.
import { type MessageFormatElement, parse, TYPE } from "@formatjs/icu-messageformat-parser";
import { printAST } from "@formatjs/icu-messageformat-parser/printer.js";

/** How much longer than the English text each word, and each form as a whole, gets. */
const growth = 1.4;

/**
 * Each text at least 40% longer, between ⟦ and ⟧. Only the words change, by letters said again:
 * "Today" becomes "⟦Toodaay⟧". Values, plural forms and formats stay as they are.
 */
export function longer(texts: Record<string, string>): Record<string, string> {
  return Object.fromEntries(
    Object.entries(texts).map(([name, message]) => {
      // A text holds no markup, as for the app.
      const parts = parse(message, { ignoreTag: true });
      lengthen(parts);
      return [name, `⟦${printAST(parts)}⟧`];
    }),
  );
}

type Letter = { letter: string; times: number };

/**
 * Lengthens the words of one form of a message, and then those of each plural form inside it, so
 * that every form that can show is long enough.
 */
function lengthen(parts: MessageFormatElement[]): void {
  let length = 0;
  const words: Letter[][] = [];
  const written: (() => void)[] = [];
  for (const part of parts) {
    if (part.type === TYPE.plural || part.type === TYPE.select) {
      for (const option of Object.values(part.options)) {
        lengthen(option.value);
      }
    }
    if (part.type !== TYPE.literal) {
      continue;
    }
    length += part.value.length;
    const pieces = part.value.split(/(\p{L}+)/u).map((piece, index) => {
      const letters = [...piece].map((letter) => ({ letter, times: 1 }));
      // Between the runs of letters, every second piece is a word.
      if (index % 2 === 1) {
        words.push(letters);
      }
      return letters;
    });
    written.push(() => {
      part.value = pieces.map(spelled).join("");
    });
  }
  for (const word of words) {
    grow(word, Math.ceil(word.length * growth) - word.length);
  }
  // The spaces and signs between the words do not grow, so the words may have to grow further.
  const letters = words.flat();
  const grown = length + letters.reduce((sum, { times }) => sum + times - 1, 0);
  grow(letters, Math.ceil(length * growth) - grown);
  for (const write of written) {
    write();
  }
}

/** A word with a capital at its start repeats it small; one in capitals, as "HTTPS", does not. */
function spelled(letters: Letter[]): string {
  const capitals = letters.every(({ letter }) => letter === letter.toUpperCase());
  return letters
    .map(({ letter, times }) => {
      const again = capitals && letters.length > 1 ? letter : letter.toLowerCase();
      return letter + again.repeat(times - 1);
    })
    .join("");
}

/** Says so many letters once more: those said the least first, and of these the vowels. */
function grow(letters: Letter[], more: number): void {
  const vowel = ({ letter }: Letter) => (/[aeiou]/i.test(letter) ? 0 : 1);
  for (let step = 0; step < more && letters.length > 0; step += 1) {
    const [next] = letters.toSorted((a, b) => a.times - b.times || vowel(a) - vowel(b));
    (next as Letter).times += 1;
  }
}
