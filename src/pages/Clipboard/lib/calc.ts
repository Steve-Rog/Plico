/** Longest copied expression the card evaluates. */
const MAX_EXPRESSION_CHARS = 64;
/** Results this large lose integer precision, so they are not shown. */
const MAX_RESULT = 1e15;

type Token = { kind: "number"; value: number } | { kind: "op"; value: string };

/**
 * Evaluates copied arithmetic (`1240*0,22`, `(2+3)×4`, `10 / 4 =`) with a recursive-descent
 * parser: plain numbers, `+ - * / × ÷`, parentheses and a leading minus. Returns null for
 * anything else, so the card falls back to text. Never uses `eval` or `Function`.
 */
export function evaluateCalc(text: string): number | null {
  const expression = text.trim().replace(/\s*=$/, "");
  if (text.trim().length > MAX_EXPRESSION_CHARS) return null;

  // A bare hyphen is a code or a range (`482-9130`), and a leading plus a phone number.
  if (!/[+*/×÷]|\s-\s/.test(expression)) return null;
  // Integers joined only by slashes read as a date (`19/12/26`), not as a division.
  if (/^\d+(?:\/\d+){2,}$/.test(expression)) return null;

  const tokens = tokenize(expression);
  if (!tokens) return null;

  const result = parseTokens(tokens);

  if (result === null || !Number.isFinite(result)) return null;
  if (Math.abs(result) >= MAX_RESULT) return null;

  // The card shows 10 decimals at most: a smaller value (or `-0`) would read "-0".
  return Math.abs(result) < 5e-11 ? 0 : result;
}

/**
 * Splits the expression into numbers and operators; null on any other character.
 */
function tokenize(expression: string): Token[] | null {
  const tokens: Token[] = [];
  const pattern = /\s*(?:(\d+(?:[.,]\d+)?)|([-+*/×÷()]))/y;
  let index = 0;

  while (index < expression.length) {
    pattern.lastIndex = index;
    const match = pattern.exec(expression);
    if (!match) return /^\s*$/.test(expression.slice(index)) ? tokens : null;

    const [whole, number, op] = match;
    tokens.push(
      number !== void 0
        ? { kind: "number", value: Number(number.replace(",", ".")) }
        : { kind: "op", value: op ?? "" },
    );
    index += whole.length;
  }

  return tokens;
}

/**
 * Parses the whole token list; null when the grammar fails, a divisor is zero or tokens are
 * left over.
 *
 * expression := "-"? term (("+" | "-") term)*
 * term       := factor (("*" | "/" | "×" | "÷") factor)*
 * factor     := number | "(" expression ")"
 */
function parseTokens(tokens: Token[]): number | null {
  let position = 0;
  // A failure returns NaN up the call chain; the value is discarded because `failed` is set.
  let failed = false;

  const accept = (op: string) => {
    const token = tokens[position];
    if (token?.kind !== "op" || token.value !== op) return false;

    position += 1;
    return true;
  };

  const fail = () => {
    failed = true;
    return Number.NaN;
  };

  const factor = (): number => {
    const token = tokens[position];
    if (token?.kind === "number") {
      position += 1;
      return token.value;
    }

    if (!accept("(")) return fail();

    const value = expression();
    return accept(")") ? value : fail();
  };

  const term = () => {
    let value = factor();

    while (!failed) {
      if (accept("*") || accept("×")) {
        value *= factor();
        continue;
      }
      if (!accept("/") && !accept("÷")) break;

      const divisor = factor();
      if (divisor === 0) return fail();
      value /= divisor;
    }

    return value;
  };

  const expression = () => {
    const negative = accept("-");
    let value = term();
    if (negative) value = -value;

    while (!failed) {
      if (accept("+")) value += term();
      else if (accept("-")) value -= term();
      else break;
    }

    return value;
  };

  const value = expression();

  return failed || position !== tokens.length ? null : value;
}
