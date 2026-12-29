import 'dart:convert';
import 'dart:math';

import 'package:crypto/crypto.dart';

import 'auth_session_controller.dart';

/// Pending SDKWork OAuth redirect flow (PKCE verifier and state only).
class IamFlutterOAuthPendingFlow {
  const IamFlutterOAuthPendingFlow({
    required this.clientId,
    required this.codeChallenge,
    required this.codeVerifier,
    required this.createdAt,
    required this.expiresAt,
    required this.redirectUri,
    required this.state,
    required this.surface,
  });

  final String clientId;
  final String codeChallenge;
  final String codeVerifier;
  final DateTime createdAt;
  final DateTime expiresAt;
  final String redirectUri;
  final String state;
  final String surface;

  Map<String, dynamic> toJson() => <String, dynamic>{
        'clientId': clientId,
        'codeChallenge': codeChallenge,
        'codeVerifier': codeVerifier,
        'createdAt': createdAt.toUtc().toIso8601String(),
        'expiresAt': expiresAt.toUtc().toIso8601String(),
        'redirectUri': redirectUri,
        'state': state,
        'surface': surface,
      };

  static IamFlutterOAuthPendingFlow? tryParse(Object? value) {
    if (value is! Map) return null;
    final Map<String, dynamic> json = Map<String, dynamic>.from(value);
    String? readString(String key) {
      final Object? raw = json[key];
      if (raw is! String || raw.trim().isEmpty) return null;
      return raw;
    }

    final String? clientId = readString('clientId');
    final String? codeChallenge = readString('codeChallenge');
    final String? codeVerifier = readString('codeVerifier');
    final String? redirectUri = readString('redirectUri');
    final String? state = readString('state');
    final String? surface = readString('surface');
    final Object? createdAtRaw = json['createdAt'];
    final Object? expiresAtRaw = json['expiresAt'];
    final DateTime? createdAt =
        createdAtRaw is String ? DateTime.tryParse(createdAtRaw) : null;
    final DateTime? expiresAt =
        expiresAtRaw is String ? DateTime.tryParse(expiresAtRaw) : null;
    if (clientId == null ||
        codeChallenge == null ||
        codeVerifier == null ||
        redirectUri == null ||
        state == null ||
        surface == null ||
        createdAt == null ||
        expiresAt == null) {
      return null;
    }
    return IamFlutterOAuthPendingFlow(
      clientId: clientId,
      codeChallenge: codeChallenge,
      codeVerifier: codeVerifier,
      createdAt: createdAt,
      expiresAt: expiresAt,
      redirectUri: redirectUri,
      state: state,
      surface: surface,
    );
  }
}

/// Pluggable pending-flow storage for mobile hosts (memory, prefs, secure storage).
abstract class IamFlutterOAuthFlowStore {
  Future<void> clear();
  Future<IamFlutterOAuthPendingFlow?> load();
  Future<void> save(IamFlutterOAuthPendingFlow flow);
}

/// Default in-memory store; hosts should bind durable storage for app restarts.
class IamFlutterInMemoryOAuthFlowStore implements IamFlutterOAuthFlowStore {
  IamFlutterOAuthPendingFlow? _flow;
  DateTime Function() _clock = DateTime.now;

  IamFlutterInMemoryOAuthFlowStore({DateTime Function()? clock})
      : _clock = clock ?? DateTime.now;

  @override
  Future<void> clear() async {
    _flow = null;
  }

  @override
  Future<IamFlutterOAuthPendingFlow?> load() async {
    final IamFlutterOAuthPendingFlow? flow = _flow;
    if (flow == null) return null;
    if (!flow.expiresAt.isAfter(_clock().toUtc())) {
      _flow = null;
      return null;
    }
    return flow;
  }

  @override
  Future<void> save(IamFlutterOAuthPendingFlow flow) async {
    _flow = flow;
  }
}

/// Authorize URL plus the pending flow persisted for callback validation.
class IamFlutterOAuthRedirectRequest {
  const IamFlutterOAuthRedirectRequest({
    required this.authorizeUrl,
    required this.pending,
  });

  final String authorizeUrl;
  final IamFlutterOAuthPendingFlow pending;
}

const List<String> _defaultScopes = <String>[
  'openid',
  'profile',
  'offline_access',
];

String _base64UrlNoPad(List<int> bytes) =>
    base64Url.encode(bytes).replaceAll('=', '');

String _randomToken(int byteLength) {
  final Random random = Random.secure();
  return _base64UrlNoPad(
    List<int>.generate(byteLength, (_) => random.nextInt(256)),
  );
}

/// Create a PKCE S256 authorization redirect request and persist its flow.
Future<IamFlutterOAuthRedirectRequest> createIamFlutterOAuthRedirect({
  required String authorizeBaseUrl,
  required String clientId,
  required String redirectUri,
  List<String>? scopes,
  String surface = 'h5',
  IamFlutterOAuthFlowStore? flowStore,
  Duration flowTtl = const Duration(minutes: 5),
  DateTime Function()? clock,
}) async {
  final String trimmedClientId = clientId.trim();
  final String trimmedRedirectUri = redirectUri.trim();
  final String base = authorizeBaseUrl.trim().replaceFirst(RegExp(r'/+$'), '');
  if (trimmedClientId.isEmpty) {
    throw ArgumentError('SDKWork OAuth clientId is required');
  }
  if (trimmedRedirectUri.isEmpty) {
    throw ArgumentError('SDKWork OAuth redirectUri is required');
  }
  if (base.isEmpty) {
    throw ArgumentError('SDKWork OAuth authorizeBaseUrl is required');
  }
  final String codeVerifier = _randomToken(32);
  final String codeChallenge =
      _base64UrlNoPad(sha256.convert(utf8.encode(codeVerifier)).bytes);
  final String state = _randomToken(24);
  final DateTime now = (clock ?? DateTime.now)().toUtc();
  final IamFlutterOAuthPendingFlow pending = IamFlutterOAuthPendingFlow(
    clientId: trimmedClientId,
    codeChallenge: codeChallenge,
    codeVerifier: codeVerifier,
    createdAt: now,
    expiresAt: now.add(flowTtl),
    redirectUri: trimmedRedirectUri,
    state: state,
    surface: surface,
  );
  final Uri endpoint = Uri.parse('$base/iam/oauth/authorize').replace(
    queryParameters: <String, String>{
      'response_type': 'code',
      'client_id': trimmedClientId,
      'redirect_uri': trimmedRedirectUri,
      'scope': (scopes ?? _defaultScopes).join(' '),
      'state': state,
      'code_challenge': codeChallenge,
      'code_challenge_method': 'S256',
    },
  );
  await (flowStore ?? IamFlutterInMemoryOAuthFlowStore()).save(pending);
  return IamFlutterOAuthRedirectRequest(
    authorizeUrl: endpoint.toString(),
    pending: pending,
  );
}

/// One redirect callback parsed from its URL.
class IamFlutterOAuthCallbackParams {
  const IamFlutterOAuthCallbackParams({
    this.code,
    this.state,
    this.error,
    this.errorDescription,
  });

  final String? code;
  final String? state;
  final String? error;
  final String? errorDescription;
}

/// Parse OAuth callback query parameters from [href].
IamFlutterOAuthCallbackParams? parseIamFlutterOAuthCallback(String href) {
  final Uri? uri = Uri.tryParse(href);
  if (uri == null) return null;
  final Map<String, String> query = uri.queryParameters;
  String? read(String key) {
    final String? value = query[key]?.trim();
    return value == null || value.isEmpty ? null : value;
  }

  final String? code = read('code');
  final String? error = read('error');
  if (code == null && error == null) return null;
  return IamFlutterOAuthCallbackParams(
    code: code,
    state: read('state'),
    error: error,
    errorDescription: read('error_description'),
  );
}

bool _redirectShapeMatches(String expected, Uri actual) {
  final Uri? target = Uri.tryParse(expected);
  if (target == null) return false;
  String normalizePath(String path) =>
      path.replaceFirst(RegExp(r'/+$'), '');
  return target.scheme.toLowerCase() == actual.scheme.toLowerCase()
      && target.host.toLowerCase() == actual.host.toLowerCase()
      && normalizePath(target.path) == normalizePath(actual.path);
}

/// Validate and redeem a SDKWork OAuth redirect callback.
///
/// A state mismatch keeps the pending flow; success, provider error, expiry,
/// and exchange failure clear it.
Future<IamFlutterMobileAuthSession> completeIamFlutterOAuthRedirect({
  required String href,
  required Future<Map<String, dynamic>> Function(Map<String, dynamic> body)
      exchange,
  required IamFlutterOAuthFlowStore flowStore,
  String? deviceId,
  DateTime Function()? clock,
}) async {
  final IamFlutterOAuthPendingFlow? pending = await flowStore.load();
  if (pending == null) {
    throw StateError('No SDKWork OAuth login is in progress');
  }
  final Uri? uri = Uri.tryParse(href);
  if (uri == null) {
    throw StateError('SDKWork OAuth callback URL is invalid');
  }
  if (!_redirectShapeMatches(pending.redirectUri, uri)) {
    throw StateError(
      'SDKWork OAuth callback does not match the pending redirect URI',
    );
  }
  final IamFlutterOAuthCallbackParams? params =
      parseIamFlutterOAuthCallback(href);
  if (params == null) {
    throw StateError('SDKWork OAuth callback is missing code or error');
  }
  if (params.error != null) {
    if (params.state != null && params.state != pending.state) {
      throw StateError(
        'SDKWork OAuth callback state does not match the pending login',
      );
    }
    await flowStore.clear();
    throw StateError(params.errorDescription ?? params.error!);
  }
  final String? code = params.code;
  final String? state = params.state;
  if (code == null || state == null) {
    throw StateError('SDKWork OAuth callback is missing code or state');
  }
  if (state != pending.state) {
    throw StateError(
      'SDKWork OAuth callback state does not match the pending login',
    );
  }
  final DateTime now = (clock ?? DateTime.now)().toUtc();
  if (!pending.expiresAt.isAfter(now)) {
    await flowStore.clear();
    throw StateError('SDKWork OAuth login expired; start the login again');
  }
  final String? trimmedDeviceId = deviceId?.trim();
  try {
    final Map<String, dynamic> payload = await exchange(<String, dynamic>{
      'clientId': pending.clientId,
      'authorizationCode': code,
      'codeVerifier': pending.codeVerifier,
      'redirectUri': pending.redirectUri,
      'surface': pending.surface,
      if (trimmedDeviceId != null && trimmedDeviceId.isNotEmpty)
        'deviceId': trimmedDeviceId,
    });
    await flowStore.clear();
    return parseIamFlutterMobileAuthSession(payload);
  } catch (_) {
    await flowStore.clear();
    rethrow;
  }
}
