/// Parsed scan-login QR content.
///
/// A self-developed app may scan any of the manifest modes produced by IAM:
/// the custom `sdkwork-auth://` app entry, an HTTPS `/auth/qr/<key>` deep
/// link, or an H5 `/auth/login?session_key=...` URL. All of them share the
/// same `session_key` / `scan_token` contract; a legacy `poll_secret` in the
/// URL fragment is accepted as a fallback.
class IamFlutterMobileQrScanPayload {
  const IamFlutterMobileQrScanPayload({
    required this.sessionKey,
    this.pollSecret,
    this.purpose,
    this.scanToken,
    this.source = 'app',
  });

  /// QR session identifier (also the device-authorization id).
  final String sessionKey;

  /// Legacy desktop credential carried in some browser QR URLs.
  final String? pollSecret;

  /// `login` or `register` when the QR content declares it.
  final String? purpose;

  /// Short scanner credential embedded in the QR content.
  final String? scanToken;

  /// Intended scanner surface: `app`, `deeplink` or `browser`.
  final String source;

  bool get isRegistration => purpose == 'register';

  /// Parses [content] or returns `null` when it is not a scan-login payload.
  static IamFlutterMobileQrScanPayload? tryParse(String content) {
    final String trimmed = content.trim();
    if (trimmed.isEmpty) return null;
    final String normalized = !trimmed.contains('://') && !trimmed.startsWith('/')
        ? '/$trimmed'
        : trimmed;
    final Uri? uri = Uri.tryParse(normalized);
    if (uri == null) return null;

    final bool customScheme =
        uri.scheme.isNotEmpty && uri.scheme != 'http' && uri.scheme != 'https';
    final bool isAppEntry = customScheme &&
        (uri.host == 'auth' || uri.path.startsWith('/auth/')) &&
        uri.path.contains('qr');
    final bool isHttpsEntry = (uri.scheme == 'https' || uri.scheme == 'http') &&
        (uri.path.startsWith('/auth/qr') ||
            uri.path == '/auth/login' ||
            uri.path == '/auth/register');
    // Flutter may hand a deep link to the app as a route-only path
    // (`/qr?...` or `/auth/qr/...`), without the original scheme/host.
    final bool isRelativeEntry = uri.scheme.isEmpty &&
        (uri.path == '/qr' ||
            uri.path.startsWith('/auth/qr') ||
            uri.path == '/auth/login' ||
            uri.path == '/auth/register');
    if (!isAppEntry && !isHttpsEntry && !isRelativeEntry) return null;

    final Map<String, String> query = uri.queryParameters;
    final Map<String, String> fragment = _parseFragment(uri.fragment);
    String sessionKey = _firstNonEmpty(<String?>[
      query['session_key'],
      query['sessionKey'],
      _sessionKeyFromPath(uri.path),
    ]);
    if (sessionKey.isEmpty) return null;

    final String pollSecret = _firstNonEmpty(<String?>[
      query['poll_secret'],
      query['pollSecret'],
      fragment['poll_secret'],
      fragment['pollSecret'],
    ]);
    final String scanToken = _firstNonEmpty(<String?>[
      query['scan_token'],
      query['scanToken'],
      fragment['scan_token'],
      fragment['scanToken'],
    ]);
    final String purpose = _firstNonEmpty(<String?>[
      query['purpose'],
      fragment['purpose'],
    ]);
    final String scanSource = _firstNonEmpty(<String?>[
      query['scan_source'],
      query['scanSource'],
    ]);
    return IamFlutterMobileQrScanPayload(
      sessionKey: sessionKey,
      pollSecret: pollSecret.isEmpty ? null : pollSecret,
      purpose: purpose.isEmpty ? null : purpose,
      scanToken: scanToken.isEmpty ? null : scanToken,
      source: scanSource.isNotEmpty
          ? scanSource
          : (isAppEntry ? 'app' : 'deeplink'),
    );
  }

  static Map<String, String> _parseFragment(String fragment) {
    final String raw = fragment.trim();
    if (raw.isEmpty) return const <String, String>{};
    try {
      return Uri.splitQueryString(raw);
    } on FormatException {
      return const <String, String>{};
    }
  }

  static String _sessionKeyFromPath(String path) {
    final List<String> segments = path.split('/').where((segment) => segment.isNotEmpty).toList();
    if (segments.length >= 3 && segments[segments.length - 3] == 'auth' &&
        segments[segments.length - 2] == 'qr') {
      try {
        return Uri.decodeComponent(segments.last);
      } on ArgumentError {
        return segments.last;
      }
    }
    return '';
  }

  static String _firstNonEmpty(List<String?> values) {
    for (final String? value in values) {
      final String normalized = value?.trim() ?? '';
      if (normalized.isNotEmpty) return normalized;
    }
    return '';
  }
}
