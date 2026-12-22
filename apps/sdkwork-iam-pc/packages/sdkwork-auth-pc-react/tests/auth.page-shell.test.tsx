import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { SdkworkAuthPageShell } from "../src/components/auth-page-shell.tsx";

describe("SdkworkAuthPageShell", () => {
  it("visually orders the credential form before a right-hand QR aside", () => {
    render(
      <SdkworkAuthPageShell
        aside={<div data-testid="qr-aside">QR</div>}
        asidePosition="right"
        description="Sign in"
        title="Welcome back"
      >
        <div data-testid="credential-form">Form</div>
      </SdkworkAuthPageShell>,
    );

    const asideContainer = screen.getByTestId("qr-aside").closest('[class*="order-2"]');
    const contentContainer = screen.getByTestId("credential-form").closest('[class*="order-1"]');
    expect(asideContainer?.className).toContain("order-2");
    expect(contentContainer?.className).toContain("order-1");
  });
});
