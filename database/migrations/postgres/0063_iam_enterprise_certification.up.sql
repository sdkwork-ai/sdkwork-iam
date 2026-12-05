-- sdkwork:migration
-- id: 0063_iam_enterprise_certification
-- engine: postgres
-- module: sdkwork-iam
-- purpose: Self-service enterprise (company) certification for an
--   organization. `iam_organization.verification_status` already exists in the
--   baseline and owns the coarse state machine; this migration adds the review
--   submission aggregate and the representative directory it collects.
--
--   Three customer-facing states are expressed on iam_organization:
--     unverified -> pending -> verified | rejected
--   with `expired` and `revoked` reachable from `verified`, and
--   `rejected -> pending` re-entry when the applicant resubmits.
--
--   iam_enterprise_certification keeps one row per review attempt so the
--   reviewer sees what was submitted, not only the latest revision, and so an
--   appeal keeps the rejected evidence available. Existing rows are unaffected:
--   every organization currently `verified` by an operator keeps its status.
-- reversible: false
-- rollback: forward-fix (dropping the tables would discard submitted
--   certification evidence, reviewer decisions, and representative data that
--   cannot be reconstructed; DATABASE_FRAMEWORK_SPEC.md section 7.1 forbids a
--   lossy .down.sql)
-- transactional: true
-- lock: lightweight (CREATE TABLE / CREATE INDEX only; one nullable column add)
-- lock_timeout: 2s
-- statement_timeout: 30s

BEGIN;

-- One review attempt of an organization's enterprise certification.
--
-- `organization_id` is the certified subject. The applicant columns are
-- historical: they record who submitted this attempt even if that membership is
-- later revoked, which is what a compliance reviewer must be able to answer.
CREATE TABLE IF NOT EXISTS iam_enterprise_certification (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    organization_id TEXT NOT NULL,
    -- 'CN' | 'OVERSEAS' - selects the schema profile, not a separate flow.
    jurisdiction TEXT NOT NULL,
    -- Legal entity type within the jurisdiction, e.g. 'company' | 'partnership'
    -- for OVERSEAS and 'enterprise_legal_person' | 'individual_business' |
    -- 'branch' for CN. Validated against the profile catalog in the routes.
    entity_type TEXT NOT NULL,
    -- 'unified_social_credit_code' (CN) | 'registration_number' (OVERSEAS) ...
    subject_id_type TEXT NOT NULL,
    -- The canonical registration identifier; unique per tenant and type while
    -- the attempt is not rejected, so two accounts cannot certify one company
    -- concurrently.
    subject_id TEXT NOT NULL,
    subject_id_checksum TEXT,
    -- Overseas-only ISO 3166-1 alpha-2 registration country.
    registration_country TEXT,
    -- Overseas-only tax identifier; CN derives tax identity from the credit code.
    tax_id TEXT,
    -- Registered legal name exactly as printed on the certificate of record.
    legal_name TEXT NOT NULL,
    -- Trading / brand name, free text, optional.
    trading_name TEXT,
    -- Overseas-only registered address (street level).
    registered_address TEXT,
    -- Primary evidence: business license (CN) / certificate of incorporation.
    license_evidence_id TEXT,
    -- Secondary evidence, JSON array of evidence ids (authorization letter,
    -- identification document of the legal representative, etc.).
    supporting_evidence_ids TEXT NOT NULL DEFAULT '[]',
    -- 'manual' (operator review) | 'vendor' (KYB adapter produced a decision).
    verification_method TEXT NOT NULL DEFAULT 'manual',
    -- The KYB provider reference when verification_method = 'vendor'.
    vendor_reference TEXT,
    -- unverified | pending | verified | rejected | expired | revoked
    status TEXT NOT NULL DEFAULT 'pending',
    submitted_at TIMESTAMPTZ,
    decided_at TIMESTAMPTZ,
    -- Reviewer user id; NULL until an operator decides.
    reviewed_by TEXT,
    rejection_reason TEXT,
    -- Reviewer-facing note, never shown to the applicant verbatim.
    reviewer_comment TEXT,
    -- Validity window of an approved certification.
    valid_from TIMESTAMPTZ,
    valid_until TIMESTAMPTZ,
    submitted_by TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CONSTRAINT ck_iam_enterprise_certification_status
        CHECK (status IN ('unverified', 'pending', 'verified', 'rejected', 'expired', 'revoked')),
    CONSTRAINT ck_iam_enterprise_certification_jurisdiction
        CHECK (jurisdiction IN ('CN', 'OVERSEAS')),
    CONSTRAINT ck_iam_enterprise_certification_method
        CHECK (verification_method IN ('manual', 'vendor'))
);

-- One organization has at most one attempt that still blocks a new one.
CREATE UNIQUE INDEX IF NOT EXISTS ux_iam_enterprise_certification_active_subject
    ON iam_enterprise_certification (tenant_id, subject_id_type, subject_id)
    WHERE status IN ('pending', 'verified');

CREATE INDEX IF NOT EXISTS ix_iam_enterprise_certification_organization
    ON iam_enterprise_certification (tenant_id, organization_id, created_at DESC);

-- The operator review queue reads pending attempts oldest first.
CREATE INDEX IF NOT EXISTS ix_iam_enterprise_certification_review_queue
    ON iam_enterprise_certification (tenant_id, status, submitted_at);

-- People the certification collects. `role` is closed:
--   legal_representative  - the legal representative / director
--   business_administrator - the person who operates the account day to day
CREATE TABLE IF NOT EXISTS iam_organization_representative (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    organization_id TEXT NOT NULL,
    -- The review attempt that collected this person, when it came from one.
    certification_id TEXT,
    role TEXT NOT NULL,
    full_name TEXT NOT NULL,
    -- E.164 phone of the representative; used for contact and verification.
    phone TEXT NOT NULL,
    phone_country_code TEXT,
    email TEXT,
    -- CN legal representative identity document (居民身份证). Stored in full
    -- because a compliance reviewer must see it; the read API projects a masked
    -- form for anyone who is not the organization owner.
    id_document_type TEXT,
    id_document_number TEXT,
    -- Overseas representatives carry a passport / national id instead.
    id_document_country TEXT,
    -- Whether the person confirmed they are the representative. Recorded as an
    -- attestation: the platform does not impersonate verification of consent.
    attestation_accepted_at TIMESTAMPTZ,
    status TEXT NOT NULL DEFAULT 'active',
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CONSTRAINT ck_iam_organization_representative_role
        CHECK (role IN ('legal_representative', 'business_administrator')),
    CONSTRAINT ck_iam_organization_representative_status
        CHECK (status IN ('active', 'archived'))
);

CREATE UNIQUE INDEX IF NOT EXISTS ux_iam_organization_representative_role
    ON iam_organization_representative (tenant_id, organization_id, role)
    WHERE status = 'active';

CREATE INDEX IF NOT EXISTS ix_iam_organization_representative_certification
    ON iam_organization_representative (certification_id);

-- Media admission for certification evidence.
--
-- Evidence bytes live in the media store; this table is the admission record
-- that makes an `evidenceId` resolvable only inside the tenant that uploaded it
-- and only for the organization that owns the attempt. `object_key` is server
-- generated (content addressed), never a client-supplied path.
CREATE TABLE IF NOT EXISTS iam_enterprise_certification_evidence (
    id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    organization_id TEXT NOT NULL,
    certification_id TEXT,
    -- 'business_license' | 'certificate_of_incorporation' | 'authorization_letter'
    -- | 'legal_representative_id' | 'other'
    evidence_kind TEXT NOT NULL,
    -- Server-side MIME after magic-byte sniffing, not the client Content-Type.
    mime_type TEXT NOT NULL,
    byte_size BIGINT NOT NULL,
    sha256 TEXT NOT NULL,
    object_key TEXT NOT NULL,
    original_file_name TEXT,
    uploaded_by TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'uploaded',
    expires_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CONSTRAINT ck_iam_enterprise_certification_evidence_status
        CHECK (status IN ('uploaded', 'attached', 'rejected'))
);

CREATE INDEX IF NOT EXISTS ix_iam_enterprise_certification_evidence_scope
    ON iam_enterprise_certification_evidence (tenant_id, organization_id, created_at DESC);

-- Idempotency for the upload handshake: the same tenant cannot re-upload
-- identical bytes as two evidence rows, so a retried request resolves instead of
-- duplicating storage.
CREATE UNIQUE INDEX IF NOT EXISTS ux_iam_enterprise_certification_evidence_digest
    ON iam_enterprise_certification_evidence (tenant_id, organization_id, sha256);

-- The submission timestamp is owned by the first transition to `pending`.
CREATE INDEX IF NOT EXISTS ix_iam_organization_verification_status
    ON iam_organization (tenant_id, verification_status);

COMMIT;
