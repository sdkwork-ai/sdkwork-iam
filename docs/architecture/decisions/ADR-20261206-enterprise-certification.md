# ADR-20261206 Enterprise Certification Component

- Status: Accepted
- Date: 2026-12-06
- Scope: `sdkwork-iam` (app-api contract, persistence, client packages) and every
  host that consumes enterprise verification (`sdkwork-cloudrouter`,
  `sdkwork-membership`).

## Context

Team (organization) token plans are billed per organization. Today the product
surface answers an account that belongs to zero organizations with a dead end,
and an account that belongs to several organizations has to switch the session
before it can even see a price. Industry practice is the opposite: a single
checkout button, an organization picker only when a choice actually exists, and
a guided onboarding path when the account has no organization at all.

`iam_organization.verification_status` already exists in the baseline DDL, but
nothing writes it except a hard-coded `'verified'` on operator-created rows.
There is no self-service enterprise certification contract, no evidence storage,
and no representative model. Blocker: a person cannot certify a company, so a
company that has no operator-created organization cannot buy a team plan.

## Decision

### D1 — Enterprise certification is an IAM-owned aggregate

Certification state lives on the organization, not on the plan or the buyer:

- `iam_organization.verification_status` owns the coarse state machine:
  `unverified` → `pending` → `verified` | `rejected` (with `expired` and
  `revoked` as terminal side states). Existing `verified` rows stay valid.
- `iam_enterprise_certification` owns one review submission per attempt:
  jurisdiction, entity type, subject identity, evidence, representatives,
  reviewer decision, and validity window.
- `iam_organization_representative` owns the people attached to the
  organization: the legal representative and the business administrator.

Rejected: storing certification on the buyer's user record. A company is
certified once and may be bought for by any administrator later.

### D2 — Two jurisdictions, one state machine

`jurisdiction` is `CN` or `OVERSEAS`, and it selects a schema profile, not a
separate flow:

| | `CN` | `OVERSEAS` |
| --- | --- | --- |
| Subject types | 企业法人 / 个体工商户 / 分支机构 | Company / LLP / Partnership / Sole trader / Non-profit |
| Primary identifier | 统一社会信用代码 (18 chars, checksum) | Registration number + tax id |
| Primary evidence | 营业执照 | Certificate of incorporation |
| Extra CN fields | 法定代表人姓名 + 身份证号 | Country + registered address |
| Verification | Human review default, optional vendor adapter | Human review default, optional vendor adapter |

Both profiles converge on the same transitions, the same evidence model, and
the same client component, so a new jurisdiction is a profile row, not a branch
in every surface.

### D3 — Human review is the baseline, vendor checks are pluggable

The default reviewer is an operator in the IAM backend-admin surface. The
contract exposes `verificationMethod: 'manual' | 'vendor'` on the submission so
a KYB provider (Sumsub, Onfido, …) can be attached later as a review
submission producer without changing the client component or the state
machine. Rejected: hard-wiring a vendor SDK into the app-api today — it would
couple the contract to one provider's token model and callback shape before the
operator has chosen one.

### D4 — Evidence uploads are content-addressed, not file-system paths

`POST /app/v3/api/iam/enterprise_certifications/evidence` returns an opaque
`evidenceId` after the API has validated MIME, magic bytes, and size, computed a
SHA-256, and stored the object through the IAM media adapter. The submission
references evidence by id, so the client never sends a storage path and the
review surface never trusts a client URL. This mirrors the existing
`logo_resource_snapshot` precedent (bounded snapshot, server-side media).

### D5 — One headless controller, thin per-surface renderers

The client is split into three layers so a new surface never re-implements
business rules:

1. `@sdkwork/iam-enterprise-certification-core` — framework-free state machine,
   validation (including the CN unified social credit code checksum), schema
   profile resolution, and a `ports` interface (`gateway` + `evidenceUploader` +
   `navigator` + `clock`). Zero React, zero DOM, zero platform API.
2. `@sdkwork/iam-pc-enterprise-certification`, `-h5-`, `-mp-` — rendering only,
   fed by the same controller and the same locale resource bundle.
3. `sdkwork_iam_flutter_mobile_enterprise_certification` and
   `sdkwork_iam_harmony_mobile_enterprise_certification` — ports adapters plus
   illustrative renderers, so those surfaces reuse the rules instead of
   forking them.

The controller emits a closed set of states
(`idle → jurisdiction → entity → subject → evidence → representatives → review →
submitted`, plus `verified`, `rejected`, `expired`), and it never calls
`window`, `uni`, or an SDK client directly.

### D6 — The plan surface and the certification flow meet at one seam

`sdkwork-membership` stays the owner of the team checkout container. It gains
one port method, `startEnterpriseCertification()`, and one optional
`onEnterpriseCertificationRequired` host callback. That is the entire coupling:
the plan surface asks the host to certify, the host mounts the IAM component,
and the plan surface re-reads its snapshot when the flow returns `verified`.

## Consequences

- The `sdkwork-cloudrouter` token-plan page loses its always-on organization
  list and shows the picker only inside the checkout confirmation step.
- An account with no organization gets a first-class onboarding path instead of
  a disabled purchase button.
- IAM gains a review queue (backend-admin) and a self-service flow (app-api)
  over the same tables, so operator and customer cannot disagree on state.
- New jurisdictions, new reviewers, and new surfaces are additive.

## Verification

- Contract: `node ../sdkwork-specs/tools/check-api-operation-patterns.mjs --workspace .`
  and `check-api-response-envelope.mjs --workspace .` from this root.
- Rust: `cargo test -p sdkwork-routes-iam-app-api -p sdkwork-iam-directory-repository-sqlx`.
- Client: `pnpm typecheck && pnpm test` in each touched app.
- Cross-repo: `pnpm test` in `sdkwork-membership` and `sdkwork-cloudrouter`
  covers the three checkout states.
