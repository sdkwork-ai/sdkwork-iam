# @sdkwork/iam-pc-enterprise-certification

PC rendering of the enterprise (company) certification flow for
`sdkwork-iam`: the applicant wizard, the standalone status card, and the entry
point rendered below the signed-in person's identity block.

## Ownership

- Rules, validation, the state machine, and copy:
  `@sdkwork/iam-enterprise-certification-core` (`sdkwork-iam-common`).
- Transport: the host implements `SdkworkEnterpriseCertificationGateway` with its
  own generated IAM app SDK client and passes the resulting controller in.
- This package: layout only. It never builds an SDK client and never re-implements
  a validation rule.

## Mount

```tsx
import { SdkworkIamPcEnterpriseCertification } from '@sdkwork/iam-pc-enterprise-certification';

<SdkworkIamPcEnterpriseCertification
  controller={certificationController}
  organizationId={organizationId}
  onClose={closePanel}
  onLoginRequired={goToSignIn}
  onNotify={notify}
/>
```

## Surfaces

| Export | Where it mounts |
| --- | --- |
| `SdkworkIamPcEnterpriseCertification` | the full wizard (profile page, checkout gate, deep link) |
| `SdkworkIamPcEnterpriseCertificationStatusCard` | compact status + action, anywhere a status is needed |
| `SdkworkIamPcEnterpriseCertificationEntry` | the row below the user's identity block |

## Contract notes

- The organization the flow certifies is an explicit path target. The backend
  authorizes it against the caller's own active owner/admin membership; a
  plain member reads the status and gets no submit action.
- Evidence uploads are bounded by the profile the server publishes
  (`maxEvidenceBytes`, `acceptedEvidenceMimeTypes`), never by a client constant.
- `onClose` is called after a successful submission so the host can return to the
  page that asked for certification.
