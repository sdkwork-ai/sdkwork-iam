import { render, waitFor } from "@testing-library/react";
import { SdkworkI18nProvider } from "@sdkwork/i18n-pc-react";
import { describe, expect, it, vi } from "vitest";

import { OauthWebhookConfigSection } from "../src/components/oauth-login-sections";
import type { SdkworkIamOauthAdminController } from "../src/types/oauth-admin-types";

describe("OAuth webhook config account binding options", () => {
  it("loads official account options through the server-side kind filter", async () => {
    const listResourceAccountPage = vi.fn().mockResolvedValue({
      items: [
        {
          id: "iamora-official-1",
          resourceAccountKind: "official_account",
          displayName: "Official One",
        },
      ],
    });
    const controller = {
      listResourceAccountPage,
    } as unknown as SdkworkIamOauthAdminController;

    render(
      <SdkworkI18nProvider locale="en-US">
        <OauthWebhookConfigSection
          controller={controller}
          disabled={false}
          listPageInfo={{}}
          onChanged={() => undefined}
          resourceAccounts={[]}
          status="ready"
          webhookConfigs={[]}
        />
      </SdkworkI18nProvider>,
    );

    await waitFor(() => {
      expect(listResourceAccountPage).toHaveBeenCalledWith({
        page: 1,
        page_size: 200,
        resourceAccountKind: "official_account",
      });
    });
  });
});
