/**
 * Invite code syntax and share-link composition.
 *
 * The server is the only authority on whether a code is *valid*, but the client
 * still needs the same *syntax* rules: a form must not send a value the server
 * will always reject, and a share link must carry the canonical form a scanner
 * reads back. The alphabet, normalization, and checksum here mirror
 * `sdkwork-iam-invite-service/src/codec.rs` exactly; a divergence would show up
 * as "the preview says valid, the request says not found".
 */

/** De-confused alphabet: `A–Z` minus `I`/`O`, plus `2–9`. 32 symbols. */
export const SDKWORK_IAM_INVITE_CODE_ALPHABET = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789';

/** Shortest accepted payload before the checksum symbol. */
const MIN_PAYLOAD_LENGTH = 4;
/** Longest accepted payload before the checksum symbol. */
const MAX_PAYLOAD_LENGTH = 24;
/** Width of the trailing checksum symbol. */
const CHECKSUM_WIDTH = 1;

/** Syntax failures a form can report without a round trip. */
export type SdkworkIamInviteCodeFormat =
  | 'empty'
  | 'non_alphabet_symbol'
  | 'too_short'
  | 'too_long'
  | 'checksum_mismatch';

/** Parsed outcome of a user-entered invite code. */
export type SdkworkIamInviteCodeParseResult =
  | { readonly ok: true; readonly canonical: string }
  | { readonly ok: false; readonly format: SdkworkIamInviteCodeFormat };

/**
 * Folds user input into the canonical code form.
 *
 * Case is upper-cased and grouping separators removed. Ambiguous characters are
 * deliberately **not** remapped onto digits or neighbours: `L` is a real symbol,
 * so folding it would corrupt a valid code, and `O`/`0`/`I`/`1` cannot appear in
 * any issued code, so a typo is reported honestly instead of guessed.
 */
export function normalizeSdkworkIamInviteCode(value: string): string {
  let normalized = '';
  for (const character of value) {
    // `\s` does not match a zero-width space, and that character is exactly what
    // a copy/paste out of a chat client or a PDF leaves inside a code.
    if (
      /\s/u.test(character) ||
      character === '-' ||
      character === '_' ||
      character === '.' ||
      character === '/' ||
      character === '\u200B' ||
      character === '\u200C' ||
      character === '\u200D' ||
      character === '\uFEFF'
    ) {
      continue;
    }
    normalized += character.toUpperCase();
  }
  return normalized;
}

function checksumSymbol(payload: string): string {
  const alphabetSize = 32;
  let accumulator = 0;
  for (let index = 0; index < payload.length; index += 1) {
    const position = index + 1;
    const value = payload.charCodeAt(index) % alphabetSize;
    accumulator = (accumulator + position * value) % alphabetSize;
  }
  return SDKWORK_IAM_INVITE_CODE_ALPHABET[accumulator];
}

/**
 * Parses a raw invite code into its canonical form, verifying the checksum.
 *
 * Mirroring the server check here lets a form reject a typo before spending a
 * round trip, and lets the share UI confirm it is copying a well-formed code.
 */
export function parseSdkworkIamInviteCode(value: string): SdkworkIamInviteCodeParseResult {
  const canonical = normalizeSdkworkIamInviteCode(value);
  if (canonical.length === 0) {
    return { ok: false, format: 'empty' };
  }
  for (const character of canonical) {
    if (!SDKWORK_IAM_INVITE_CODE_ALPHABET.includes(character)) {
      return { ok: false, format: 'non_alphabet_symbol' };
    }
  }
  if (canonical.length < MIN_PAYLOAD_LENGTH + CHECKSUM_WIDTH) {
    return { ok: false, format: 'too_short' };
  }
  if (canonical.length > MAX_PAYLOAD_LENGTH + CHECKSUM_WIDTH) {
    return { ok: false, format: 'too_long' };
  }
  const payload = canonical.slice(0, canonical.length - CHECKSUM_WIDTH);
  const checksum = canonical.slice(canonical.length - CHECKSUM_WIDTH);
  if (checksumSymbol(payload) !== checksum) {
    return { ok: false, format: 'checksum_mismatch' };
  }
  return { ok: true, canonical };
}

/**
 * Groups a canonical code for display: `ABCD-EFGH-…`.
 *
 * Presentation only. The grouping separator is stripped again by
 * {@link normalizeSdkworkIamInviteCode}, so a copied display form round-trips.
 */
export function presentSdkworkIamInviteCode(canonical: string): string {
  const groups: string[] = [];
  for (let index = 0; index < canonical.length; index += 4) {
    groups.push(canonical.slice(index, index + 4));
  }
  return groups.join('-');
}
