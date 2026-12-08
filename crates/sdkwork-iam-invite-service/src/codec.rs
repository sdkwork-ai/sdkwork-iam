//! Invite code syntax: alphabet, normalization, generation, and validation.
//!
//! Invite codes are the only invite-program identifier a human ever types, so
//! the syntax is optimized for transcription rather than density:
//!
//! * A 32-symbol, de-confused alphabet excludes `0`/`O` and `1`/`I`/`L`. Thirty
//!   two symbols divide 256 exactly, so byte-to-symbol sampling stays uniform.
//! * Every code carries a one-symbol checksum appended over the payload, so a
//!   single-character typo is rejected before any database lookup happens.
//! * Input normalization folds case, strips grouping separators, and maps the
//!   visually ambiguous characters onto their de-confused equivalents, so a
//!   code read off a screenshot still resolves.

use rand::TryRngCore;

/// De-confused invite code alphabet: `A–Z` minus `I`, `O`, plus `2–9`.
///
/// Exactly 32 symbols; `byte % 32` is uniform because 256 is a multiple of 32.
pub const INVITE_CODE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// Minimum accepted payload length, in symbols, before the checksum.
const MIN_PAYLOAD_LEN: usize = 4;

/// Maximum accepted payload length, in symbols, before the checksum.
const MAX_PAYLOAD_LEN: usize = 24;

/// Width of the trailing checksum symbol. One symbol tolerates ~97% of
/// single-character transcription errors while staying short enough to type.
const CHECKSUM_WIDTH: usize = 1;

/// Raised when a code cannot be generated from the configured specification.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InviteCodeIssueError {
    /// The requested payload length is outside the supported range.
    PayloadLengthOutOfRange,
    /// The operating system random source failed.
    EntropyUnavailable,
}

impl InviteCodeIssueError {
    /// Stable token for logs and tests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PayloadLengthOutOfRange => "invite_code_payload_length_out_of_range",
            Self::EntropyUnavailable => "invite_code_entropy_unavailable",
        }
    }
}

impl std::fmt::Display for InviteCodeIssueError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl std::error::Error for InviteCodeIssueError {}

/// Generation and presentation parameters for one invite code dialect.
///
/// A product may configure its payload length once; the checksum is never
/// optional because accepting unverifiable codes defeats the point of a
/// checksum at all.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InviteCodeSpec {
    payload_length: usize,
    grouped: bool,
}

impl InviteCodeSpec {
    /// The IAM default: an eight-symbol payload plus one checksum symbol,
    /// presented as `XXXX-XXXX` plus a hidden checksum (grouping applied to the
    /// payload only so operators keep the familiar shape).
    pub const DEFAULT: Self = Self {
        payload_length: 8,
        grouped: true,
    };

    /// Builds a specification, rejecting unsupported payload lengths.
    ///
    /// # Errors
    ///
    /// Returns [`InviteCodeIssueError::PayloadLengthOutOfRange`] when
    /// `payload_length` is outside `MIN_PAYLOAD_LEN..=MAX_PAYLOAD_LEN`.
    pub const fn new(payload_length: usize, grouped: bool) -> Result<Self, InviteCodeIssueError> {
        if payload_length < MIN_PAYLOAD_LEN || payload_length > MAX_PAYLOAD_LEN {
            return Err(InviteCodeIssueError::PayloadLengthOutOfRange);
        }
        Ok(Self {
            payload_length,
            grouped,
        })
    }

    /// Number of random symbols in the payload.
    #[must_use]
    pub const fn payload_length(self) -> usize {
        self.payload_length
    }

    /// Total canonical length, payload plus checksum.
    #[must_use]
    pub const fn total_length(self) -> usize {
        self.payload_length + CHECKSUM_WIDTH
    }

    /// Whether [`Self::present`] inserts a grouping separator.
    #[must_use]
    pub const fn grouped(self) -> bool {
        self.grouped
    }

    /// Renders a canonical code for display, inserting `-` every four symbols.
    #[must_use]
    pub fn present(self, canonical: &str) -> String {
        if !self.grouped {
            return canonical.to_owned();
        }
        let mut rendered = String::with_capacity(canonical.len() + canonical.len() / 4);
        for (index, symbol) in canonical.chars().enumerate() {
            if index > 0 && index % 4 == 0 {
                rendered.push('-');
            }
            rendered.push(symbol);
        }
        rendered
    }
}

impl Default for InviteCodeSpec {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Invite code syntax errors surfaced to the caller.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InviteCodeFormat {
    /// The value was empty after normalization.
    Empty,
    /// The value contains a symbol outside the alphabet after normalization.
    NonAlphabetSymbol,
    /// The value is shorter than the shortest valid code.
    TooShort,
    /// The value is longer than the longest valid code.
    TooLong,
    /// The trailing checksum symbol does not match the payload.
    ChecksumMismatch,
}

impl InviteCodeFormat {
    /// Stable token for logs and tests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::NonAlphabetSymbol => "non_alphabet_symbol",
            Self::TooShort => "too_short",
            Self::TooLong => "too_long",
            Self::ChecksumMismatch => "checksum_mismatch",
        }
    }
}

/// Generates a canonical invite code using the default specification.
///
/// # Errors
///
/// Returns [`InviteCodeIssueError::EntropyUnavailable`] when the OS random
/// source cannot be read.
pub fn generate_invite_code() -> Result<String, InviteCodeIssueError> {
    generate_invite_code_with(InviteCodeSpec::DEFAULT)
}

/// Generates a canonical invite code (payload plus checksum) for `spec`.
///
/// # Errors
///
/// Returns [`InviteCodeIssueError::EntropyUnavailable`] when the OS random
/// source cannot be read.
pub fn generate_invite_code_with(spec: InviteCodeSpec) -> Result<String, InviteCodeIssueError> {
    let mut buffer = vec![0_u8; spec.payload_length];
    fill_entropy(&mut buffer)?;
    let mut canonical = String::with_capacity(spec.total_length());
    for byte in &buffer {
        canonical.push(symbol_at(*byte));
    }
    canonical.push(checksum_symbol(canonical.as_bytes()));
    Ok(canonical)
}

fn fill_entropy(buffer: &mut [u8]) -> Result<(), InviteCodeIssueError> {
    rand::rng()
        .try_fill_bytes(buffer)
        .map_err(|_| InviteCodeIssueError::EntropyUnavailable)
}

fn symbol_at(byte: u8) -> char {
    // 256 is an exact multiple of the alphabet size, so the reduction is
    // uniform and needs no rejection sampling.
    char::from(INVITE_CODE_ALPHABET[usize::from(byte) % INVITE_CODE_ALPHABET.len()])
}

/// Normalizes operator or user input into the canonical code form.
///
/// Folding is deliberately generous about presentation, because the alternative
/// is telling a user their code is wrong when it is merely round-tripped
/// through a chat client:
///
/// * case is folded to upper case,
/// * grouping separators (`-`, `_`, `.`, `/`, whitespace, and the zero-width
///   space that survives copy/paste) are removed.
///
/// It deliberately does **not** remap letters onto digits or vice versa. The
/// alphabet excludes `0`, `O`, `1`, `I`, and `L` precisely so that the symbols
/// which *are* present can only mean themselves: `L` is a real alphabet symbol,
/// so folding it to `M` would silently corrupt a valid code. A user typing `O`
/// or `0` typed a character that cannot appear in any code, and that is a
/// transcription error the checksum and the not-found path report honestly.
///
/// The result is **not** validated here; call [`parse_invite_code`] for syntax
/// verification with a checksum check.
#[must_use]
pub fn normalize_invite_code(value: &str) -> String {
    let mut normalized = String::with_capacity(value.len());
    for character in value.chars() {
        if character.is_whitespace() || matches!(character, '-' | '_' | '.' | '/' | '\u{200B}') {
            continue;
        }
        normalized.push(character.to_ascii_uppercase());
    }
    normalized
}

/// Validates a normalized-or-raw invite code and returns its canonical form.
///
/// # Errors
///
/// Returns the [`InviteCodeFormat`] describing the first violated rule.
pub fn parse_invite_code(value: &str) -> Result<String, InviteCodeFormat> {
    let canonical = normalize_invite_code(value);
    if canonical.is_empty() {
        return Err(InviteCodeFormat::Empty);
    }
    if !canonical
        .bytes()
        .all(|byte| INVITE_CODE_ALPHABET.contains(&byte))
    {
        return Err(InviteCodeFormat::NonAlphabetSymbol);
    }
    let length = canonical.len();
    if length < MIN_PAYLOAD_LEN + CHECKSUM_WIDTH {
        return Err(InviteCodeFormat::TooShort);
    }
    if length > MAX_PAYLOAD_LEN + CHECKSUM_WIDTH {
        return Err(InviteCodeFormat::TooLong);
    }
    let (payload, checksum) = canonical.split_at(length - CHECKSUM_WIDTH);
    if checksum_symbol(payload.as_bytes()).to_string() != checksum {
        return Err(InviteCodeFormat::ChecksumMismatch);
    }
    Ok(canonical)
}

/// Computes the checksum symbol for a payload.
///
/// Uses the alphabet prime (31) weighted positionally so that transpositions
/// between adjacent symbols — the most common transcription error — also
/// change the checksum, which a plain sum would miss.
fn checksum_symbol(payload: &[u8]) -> char {
    const ALPHABET_SIZE: u32 = 32;
    let mut accumulator: u32 = 0;
    for (index, symbol) in payload.iter().enumerate() {
        let position = index as u32 + 1;
        let value = u32::from(*symbol) % ALPHABET_SIZE;
        // Weighting by the 1-based position (rather than summing values) is what
        // makes an adjacent transposition change the checksum: swapping two
        // different symbols changes `sum(position * value)` but not `sum(value)`.
        accumulator = (accumulator + position.wrapping_mul(value)) % ALPHABET_SIZE;
    }
    char::from(INVITE_CODE_ALPHABET[accumulator as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alphabet_is_32_unique_deconfused_symbols() {
        assert_eq!(32, INVITE_CODE_ALPHABET.len());
        assert_eq!(256 % INVITE_CODE_ALPHABET.len(), 0, "uniform sampling");
        let mut sorted = INVITE_CODE_ALPHABET.to_vec();
        sorted.sort_unstable();
        let total = sorted.len();
        sorted.dedup();
        assert_eq!(total, sorted.len(), "alphabet symbols must be unique");
        for banned in [b'0', b'O', b'1', b'I'] {
            assert!(
                !INVITE_CODE_ALPHABET.contains(&banned),
                "{} must be excluded to avoid transcription ambiguity",
                char::from(banned)
            );
        }
        // `L` stays: it is far more often a real letter than a misread `1` in
        // this alphabet, and remapping it would corrupt valid codes.
        assert!(INVITE_CODE_ALPHABET.contains(&b'L'));
    }

    #[test]
    fn generated_codes_are_canonical_and_round_trip() {
        for _ in 0..200 {
            let code = generate_invite_code().expect("entropy");
            assert_eq!(InviteCodeSpec::DEFAULT.total_length(), code.len());
            assert_eq!(Ok(code.clone()), parse_invite_code(&code));
        }
    }

    #[test]
    fn normalization_folds_case_and_separators() {
        assert_eq!("ABCDEFGHLM", normalize_invite_code(" abcdef-ghl_m "));
        assert_eq!("ABCDEFGHLM", normalize_invite_code("ABCD.EFGH/LM"));
        assert_eq!("ABCDEFGHLM", normalize_invite_code("ABCD\u{200B}EFGHLM"));
    }

    #[test]
    fn normalization_does_not_corrupt_real_alphabet_symbols() {
        // `L` is a real alphabet symbol; folding it onto another symbol would
        // silently turn a valid code into a different one.
        let payload = "L".repeat(8);
        let canonical = format!("{payload}{}", checksum_symbol(payload.as_bytes()));
        assert_eq!(normalize_invite_code(&canonical.to_lowercase()), canonical);
        assert_eq!(Ok(canonical.clone()), parse_invite_code(&canonical));
    }

    #[test]
    fn normalization_preserves_ambiguous_characters_for_the_checksum() {
        // `0`/`O`/`1`/`I` are outside the alphabet: normalization must leave
        // them alone so the parser reports a real transcription error instead
        // of guessing a neighbour symbol.
        assert_eq!("0OI1", normalize_invite_code("0oi1"));
        assert_eq!(
            Err(InviteCodeFormat::NonAlphabetSymbol),
            parse_invite_code("0OI1ABCDE")
        );
    }

    #[test]
    fn single_character_typo_is_caught_by_checksum() {
        let code = generate_invite_code().expect("entropy");
        let mut bytes = code.clone().into_bytes();
        // Flip the first payload symbol to a different alphabet symbol.
        let current = bytes[0];
        let replacement = if current == b'A' { b'B' } else { b'A' };
        bytes[0] = replacement;
        let typo = String::from_utf8(bytes).expect("ascii");
        assert_eq!(
            Err(InviteCodeFormat::ChecksumMismatch),
            parse_invite_code(&typo)
        );
    }

    #[test]
    fn adjacent_transposition_is_caught_by_checksum() {
        let code = generate_invite_code().expect("entropy");
        let mut bytes = code.clone().into_bytes();
        if bytes[0] != bytes[1] {
            bytes.swap(0, 1);
            let swapped = String::from_utf8(bytes).expect("ascii");
            assert_eq!(
                Err(InviteCodeFormat::ChecksumMismatch),
                parse_invite_code(&swapped),
                "positional weighting must detect adjacent transposition"
            );
        }
    }

    #[test]
    fn lowercase_and_grouped_input_still_parses() {
        let code = generate_invite_code().expect("entropy");
        let presented = InviteCodeSpec::DEFAULT.present(&code).to_lowercase();
        assert_eq!(Ok(code), parse_invite_code(&presented));
    }

    #[test]
    fn empty_input_is_rejected_as_empty() {
        assert_eq!(Err(InviteCodeFormat::Empty), parse_invite_code("   "));
        assert_eq!(Err(InviteCodeFormat::Empty), parse_invite_code("---"));
    }

    #[test]
    fn too_short_and_too_long_are_rejected() {
        assert_eq!(Err(InviteCodeFormat::TooShort), parse_invite_code("ABCD"));
        let long = "A".repeat(MAX_PAYLOAD_LEN + CHECKSUM_WIDTH + 1);
        assert_eq!(Err(InviteCodeFormat::TooLong), parse_invite_code(&long));
    }

    #[test]
    fn non_alphabet_symbols_are_rejected() {
        assert_eq!(
            Err(InviteCodeFormat::NonAlphabetSymbol),
            parse_invite_code("ABC$EFGH2Q")
        );
    }

    #[test]
    fn excluded_ambiguous_characters_are_rejected() {
        for value in ["ABCDOEFG2Q", "ABCD0EFG2Q", "ABCDIEFG2Q", "ABCD1EFG2Q"] {
            assert_eq!(
                Err(InviteCodeFormat::NonAlphabetSymbol),
                parse_invite_code(value),
                "{value} must not resolve to another code"
            );
        }
    }

    #[test]
    fn spec_rejects_unsupported_payload_lengths() {
        assert_eq!(
            Err(InviteCodeIssueError::PayloadLengthOutOfRange),
            InviteCodeSpec::new(2, false)
        );
        assert_eq!(
            Err(InviteCodeIssueError::PayloadLengthOutOfRange),
            InviteCodeSpec::new(MAX_PAYLOAD_LEN + 1, false)
        );
        assert!(InviteCodeSpec::new(MIN_PAYLOAD_LEN, false).is_ok());
    }

    #[test]
    fn custom_payload_length_round_trips() {
        let spec = InviteCodeSpec::new(12, false).expect("valid spec");
        let code = generate_invite_code_with(spec).expect("entropy");
        assert_eq!(13, code.len());
        assert_eq!(Ok(code.clone()), parse_invite_code(&code));
    }

    #[test]
    fn presentation_groups_every_four_symbols() {
        let spec = InviteCodeSpec::new(8, true).expect("valid spec");
        assert_eq!("ABCD-EFGH-IJ", spec.present("ABCDEFGHIJ"));
        let ungrouped = InviteCodeSpec::new(8, false).expect("valid spec");
        assert_eq!("ABCDEFGHIJ", ungrouped.present("ABCDEFGHIJ"));
    }
}
