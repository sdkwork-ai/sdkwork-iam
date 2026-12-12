/** Locale tag to display-text map, for example {"zh-CN":"角色","en-US":"Role"}. The server serves the persisted catalog copy verbatim - no Accept-Language negotiation and no Content-Language/Vary variance - and the caller resolves its own locale, falling back to the canonical English name. */
export type IamLocaleText = Record<string, string>;
