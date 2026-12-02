import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SdkworkI18nProvider } from "@sdkwork/i18n-pc-react";
import {
  SDKWORK_AUTH_I18N_CATALOG,
} from "../src/auth-copy.ts";
import {
  buildSdkworkAuthDesktopLaunchLocation,
  buildSdkworkAuthDesktopLaunchPath,
  buildSdkworkDesktopAuthErrorRedirect,
  createAuthRouteCatalog,
  isSdkworkDesktopDeepLinkRedirect,
  resolveAuthAccess,
} from "../src/auth.ts";
import {
  clearSdkworkDesktopLaunchRedirect,
  readSdkworkDesktopLaunchRedirect,
  storeSdkworkDesktopLaunchRedirect,
} from "../src/desktop-launch-handoff.ts";
import { SdkworkAuthDesktopLaunchPage } from "../src/pages/AuthDesktopLaunchPage.tsx";
import { SdkworkAuthPage } from "../src/pages/AuthPage.tsx";
import { SdkworkAuthOAuthCallbackPage } from "../src/pages/AuthOAuthCallbackPage.tsx";
import type { SdkworkAuthBrand } from "../src/auth-brand.ts";
import { mockAccessToken, mockAuthToken } from "./authJwtFixtures.ts";
import type { SdkworkAuthDesktopBrowserLoginBinding } from "../src/desktop-browser-login.ts";
import {
  createSdkworkAuthController,
  type SdkworkAuthController,
} from "../src/auth-controller.ts";

describe("desktop deep-link redirect helpers", () => {
  it("detects custom-scheme deep-link redirects", () => {
    expect(isSdkworkDesktopDeepLinkRedirect("sdkwork-iam://auth/callback?code=abc")).toBe(true);
    expect(isSdkworkDesktopDeepLinkRedirect("  sdkwork-iam://auth/callback ")).toBe(true);
    expect(isSdkworkDesktopDeepLinkRedirect("https://app.example.com/next")).toBe(false);
    expect(isSdkworkDesktopDeepLinkRedirect("http://127.0.0.1:41017/cb")).toBe(false);
    expect(isSdkworkDesktopDeepLinkRedirect("")).toBe(false);
    expect(isSdkworkDesktopDeepLinkRedirect(null)).toBe(false);
  });

  it("builds the hosted desktop launch location", () => {
    expect(buildSdkworkAuthDesktopLaunchPath()).toBe("/oauth/desktop/launch");
    const location = buildSdkworkAuthDesktopLaunchLocation(
      "sdkwork-iam://auth/callback?code=a b&state=x",
    );
    expect(location).toContain("/oauth/desktop/launch?redirectUrl=");
    expect(location).not.toContain(" ");
  });

  it("reports a failed completion through the registered app callback", () => {
    expect(
      buildSdkworkDesktopAuthErrorRedirect({
        clientId: "birdcoder",
        error: "server_error",
        errorDescription: "Try again",
        redirectUri: "birdcoder://auth/callback",
        state: "state-token",
      }),
    ).toBe("birdcoder://auth/callback?error=server_error&error_description=Try+again&state=state-token");
  });

  it("forwards the server trace id and problem code to the desktop app", () => {
    const redirect = buildSdkworkDesktopAuthErrorRedirect({
      clientId: "birdcoder",
      error: "server_error",
      errorCode: "iam_oauth_authorization_completion_failed",
      errorDescription: "The authorization state has expired.",
      redirectUri: "birdcoder://auth/callback",
      state: "state-token",
      traceId: "4f2a9c7de8b1",
    });
    expect(redirect).toBeDefined();
    const query = new URL(redirect as string).searchParams;
    expect(query.get("trace_id")).toBe("4f2a9c7de8b1");
    expect(query.get("error_code")).toBe("iam_oauth_authorization_completion_failed");
    expect(query.get("error")).toBe("server_error");
    expect(query.get("error_description")).toBe("The authorization state has expired.");
    expect(query.get("state")).toBe("state-token");
  });

  it("leaves the correlation parameters out when the caller has none", () => {
    const redirect = buildSdkworkDesktopAuthErrorRedirect({
      clientId: "birdcoder",
      error: "server_error",
      errorDescription: "Try again",
      redirectUri: "birdcoder://auth/callback",
      state: "state-token",
    });
    expect(redirect).not.toContain("trace_id");
    expect(redirect).not.toContain("error_code");
  });

  it("refuses an error callback that is not the client's derived deep link", () => {
    expect(
      buildSdkworkDesktopAuthErrorRedirect({
        clientId: "birdcoder",
        error: "server_error",
        redirectUri: "evil://auth/callback",
        state: "state-token",
      }),
    ).toBeUndefined();
    expect(
      buildSdkworkDesktopAuthErrorRedirect({
        clientId: "birdcoder",
        error: "server_error",
        redirectUri: "https://evil.example.com/callback",
        state: "state-token",
      }),
    ).toBeUndefined();
    expect(
      buildSdkworkDesktopAuthErrorRedirect({
        clientId: "Birdcoder",
        error: "server_error",
        redirectUri: "birdcoder://auth/callback",
        state: "state-token",
      }),
    ).toBeUndefined();
    expect(
      buildSdkworkDesktopAuthErrorRedirect({
        clientId: "birdcoder",
        error: "server_error",
        redirectUri: "birdcoder://auth/callback",
        state: "",
      }),
    ).toBeUndefined();
    expect(
      buildSdkworkDesktopAuthErrorRedirect({
        clientId: "birdcoder",
        error: "server_error",
        errorCode: "iam_oauth_authorization_completion_failed",
        redirectUri: "evil://auth/callback",
        state: "state-token",
        traceId: "4f2a9c7de8b1",
      }),
    ).toBeUndefined();
    expect(
      buildSdkworkDesktopAuthErrorRedirect({
        clientId: "Birdcoder",
        error: "server_error",
        errorCode: "iam_oauth_authorization_completion_failed",
        redirectUri: "birdcoder://auth/callback",
        state: "state-token",
        traceId: "4f2a9c7de8b1",
      }),
    ).toBeUndefined();
  });
});

describe("auth access for the desktop hand-off page", () => {
  const routes = createAuthRouteCatalog("/auth");
  const authenticatedSession = { accessToken: "a", authToken: "b" };

  it("allows authenticated users on the desktop launch page (no bounce to home)", () => {
    // The user just completed login in the browser; the hand-off page must
    // still render even though every other auth route redirects away.
    const decision = resolveAuthAccess({
      currentPath: "/oauth/desktop/launch",
      routes,
      session: authenticatedSession,
    });
    expect(decision).toMatchObject({ allowed: true });
  });

  it("still bounces authenticated users away from regular login routes", () => {
    const decision = resolveAuthAccess({
      currentPath: "/auth/login",
      routes,
      session: authenticatedSession,
    });
    expect(decision).toMatchObject({
      allowed: false,
      reason: "already-authenticated",
    });
  });

  it("allows anonymous users on the desktop launch page without redirect loops", () => {
    const decision = resolveAuthAccess({
      currentPath: "/oauth/desktop/launch",
      routes,
      session: null,
    });
    expect(decision).toMatchObject({ allowed: true });
  });
});

function renderLaunchPage(
  initialEntry: string,
  options: {
    brand?: SdkworkAuthBrand;
    controller?: SdkworkAuthController;
    onLaunch?: (url: string) => void;
  } = {},
) {
  return render(
    <SdkworkI18nProvider catalogs={[SDKWORK_AUTH_I18N_CATALOG]} locale="en-US">
      <MemoryRouter initialEntries={[initialEntry]}>
        <Routes>
          <Route
            element={
              <SdkworkAuthDesktopLaunchPage
                brand={options.brand}
                controller={options.controller}
                onLaunch={options.onLaunch}
              />
            }
            path="/oauth/desktop/launch"
          />
          <Route element={<output>login-page</output>} path="/auth/login" />
        </Routes>
      </MemoryRouter>
    </SdkworkI18nProvider>,
  );
}

describe("sdkwork desktop launch page", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  it("renders the success hand-off and auto-launches the deep link once", async () => {
    vi.useFakeTimers();
    const onLaunch = vi.fn();
    renderLaunchPage(
      buildSdkworkAuthDesktopLaunchLocation("sdkwork-iam://auth/callback?code=abc&state=xyz"),
      { onLaunch },
    );
    expect(screen.getByTestId("sdkwork-desktop-launch-description")).toBeInTheDocument();
    expect(screen.getByText("Login successful")).toBeInTheDocument();

    // The success page stays on screen first: the deep link must not replace
    // the confirmation step the visitor is meant to see.
    vi.advanceTimersByTime(1000);
    expect(onLaunch).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1500);
    expect(onLaunch).toHaveBeenCalledTimes(1);
    expect(onLaunch).toHaveBeenCalledWith("sdkwork-iam://auth/callback?code=abc&state=xyz");

    fireEvent.click(screen.getByTestId("sdkwork-desktop-launch-open-app"));
    expect(onLaunch).toHaveBeenCalledTimes(2);
  });

  it("shows the operator-published follow QR on the success page", async () => {
    const getLoginFollowQr = vi.fn(async () => ({
      accountName: "\u793a\u4f8b\u516c\u4f17\u53f7",
      qrCode: "https://cdn.example.test/follow-qr.png",
      scene: "follow:iamora-1",
    }));
    const controller = createSdkworkAuthController({
      service: {
        getCurrentSession: vi.fn().mockResolvedValue(null),
        getCurrentUser: vi.fn().mockResolvedValue(null),
        getLoginFollowQr,
      },
    });

    renderLaunchPage(
      buildSdkworkAuthDesktopLaunchLocation("birdcoder://auth/callback?code=abc&state=xyz"),
      { brand: { name: "WorkBuddy" }, controller },
    );

    const qr = await screen.findByTestId("sdkwork-desktop-launch-follow-qr");
    expect(qr).toHaveAttribute("src", "https://cdn.example.test/follow-qr.png");
    expect(screen.getByText("Follow our official account for the latest updates")).toBeInTheDocument();
    // The success line names the product the visitor should return to.
    expect(screen.getByText("Return to WorkBuddy to keep using it.")).toBeInTheDocument();
    expect(screen.getByTestId("sdkwork-desktop-launch-success")).toBeInTheDocument();
  });

  it("renders the success hand-off without a QR when none is configured", async () => {
    const getLoginFollowQr = vi.fn(async () => null);
    const controller = createSdkworkAuthController({
      service: {
        getCurrentSession: vi.fn().mockResolvedValue(null),
        getCurrentUser: vi.fn().mockResolvedValue(null),
        getLoginFollowQr,
      },
    });

    renderLaunchPage(
      buildSdkworkAuthDesktopLaunchLocation("birdcoder://auth/callback?code=abc&state=xyz"),
      { controller },
    );

    expect(await screen.findByTestId("sdkwork-desktop-launch-description")).toBeInTheDocument();
    await vi.waitFor(() => {
      expect(getLoginFollowQr).toHaveBeenCalledTimes(1);
    });
    expect(
      screen.queryByTestId("sdkwork-desktop-launch-follow-qr"),
    ).not.toBeInTheDocument();
    expect(screen.getByTestId("sdkwork-desktop-launch-open-app")).toBeInTheDocument();
  });

  it("stores, reads, and clears the launch redirect without touching the URL", () => {
    const redirect = "birdcoder://auth/callback?code=abc&state=xyz";
    expect(storeSdkworkDesktopLaunchRedirect(redirect)).toBe(true);
    expect(readSdkworkDesktopLaunchRedirect()).toBe(redirect);
    clearSdkworkDesktopLaunchRedirect();
    expect(readSdkworkDesktopLaunchRedirect()).toBeUndefined();
    expect(storeSdkworkDesktopLaunchRedirect("")).toBe(false);
  });

  it("auto-launches a redirect transferred through session storage", () => {
    vi.useFakeTimers();
    try {
      const redirect = "birdcoder://auth/callback?code=transfer&state=xyz";
      storeSdkworkDesktopLaunchRedirect(redirect);
      const onLaunch = vi.fn();
      renderLaunchPage("/oauth/desktop/launch", { onLaunch });

      expect(screen.getByTestId("sdkwork-desktop-launch-description")).toBeInTheDocument();
      vi.advanceTimersByTime(2500);
      expect(onLaunch).toHaveBeenCalledWith(redirect);
      // The launch page consumes the transfer immediately.
      expect(readSdkworkDesktopLaunchRedirect()).toBeUndefined();
    } finally {
      clearSdkworkDesktopLaunchRedirect();
      vi.useRealTimers();
    }
  });

  it("renders a user-activatable fallback link that carries the deep link", () => {
    const redirect = "sdkwork-iam://auth/callback?code=abc&state=xyz";
    renderLaunchPage(buildSdkworkAuthDesktopLaunchLocation(redirect));
    const link = screen.getByTestId("sdkwork-desktop-launch-link");
    expect(link).toHaveAttribute("href", redirect);
    // The label is copy, never the URL: the one-time code stays out of the page.
    expect(link).toHaveTextContent("Open the sign-in link manually");
    expect(link).not.toHaveTextContent("code=");
  });

  it("shows the fallback copy when the redirect parameter is missing", () => {
    renderLaunchPage("/oauth/desktop/launch");
    expect(
      screen.getByText(/hand-off link is missing or invalid/iu),
    ).toBeInTheDocument();
    expect(
      screen.queryByTestId("sdkwork-desktop-launch-open-app"),
    ).not.toBeInTheDocument();
  });

  it("navigates back to the login route", () => {
    renderLaunchPage("/oauth/desktop/launch");
    fireEvent.click(screen.getByText("Back to login"));
    expect(screen.getByText("login-page")).toBeInTheDocument();
  });

  it("renders the host brand name and logo instead of the IAM identity", () => {
    renderLaunchPage("/oauth/desktop/launch", {
      brand: {
        logoUrl: "https://cdn.example.test/cloud-router-logo.png",
        name: "Cloud Router",
      },
    });

    const header = screen.getByRole("banner");
    expect(within(header).getByTestId("sdkwork-auth-brand-logo")).toHaveAttribute(
      "src",
      "https://cdn.example.test/cloud-router-logo.png",
    );
    expect(within(header).getByTestId("sdkwork-auth-brand-name")).toHaveTextContent("Cloud Router");
    expect(within(header).queryByText("SDKWork IAM")).not.toBeInTheDocument();
    expect(within(header).queryByTestId("sdkwork-auth-brand-mark")).not.toBeInTheDocument();
  });

  it("falls back to an initials mark when the host configures only a name", () => {
    renderLaunchPage("/oauth/desktop/launch", {
      brand: { name: "Cloud Router" },
    });

    const header = screen.getByRole("banner");
    expect(within(header).getByTestId("sdkwork-auth-brand-mark")).toHaveTextContent("CR");
    expect(within(header).queryByTestId("sdkwork-auth-brand-logo")).not.toBeInTheDocument();
  });

  it("keeps the shipped IAM identity when the host supplies no brand", () => {
    renderLaunchPage("/oauth/desktop/launch");

    const header = screen.getByRole("banner");
    expect(within(header).getByTestId("sdkwork-auth-brand-name")).toHaveTextContent("SDKWork IAM");
    expect(within(header).getByTestId("sdkwork-auth-brand-mark")).toHaveTextContent("IAM");
  });
});

describe("sdkwork desktop launch page account header", () => {
  const SESSION = {
    accessToken: "access",
    authToken: "auth",
    user: {
      id: "u1",
      displayName: "Bird Coder",
      email: "bird@example.com",
      firstName: "Bird",
      lastName: "Coder",
      initials: "BC",
    },
  };

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  function renderSignedInLaunchPage() {
    const signOut = vi.fn().mockResolvedValue(undefined);
    const controller = createSdkworkAuthController({
      service: {
        getCurrentSession: vi.fn().mockResolvedValue(SESSION),
        signOut,
      },
    });
    renderLaunchPage("/oauth/desktop/launch", { controller });
    return { controller, signOut };
  }

  it("shows the signed-in identity and signs out from the header menu", async () => {
    const { signOut } = renderSignedInLaunchPage();

    const header = await screen.findByRole("banner");
    expect(await within(header).findByText("Bird Coder")).toBeInTheDocument();
    const trigger = within(header).getByTestId("sdkwork-auth-account-menu-trigger");
    expect(trigger).toHaveAttribute("aria-haspopup", "menu");
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();

    fireEvent.mouseEnter(trigger);
    expect(trigger).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByRole("menu")).toBeInTheDocument();
    expect(screen.getByText("Signed in as")).toBeInTheDocument();
    expect(screen.getByText("bird@example.com")).toBeInTheDocument();

    fireEvent.click(screen.getByTestId("sdkwork-auth-account-menu-sign-out"));

    await vi.waitFor(() => {
      expect(signOut).toHaveBeenCalledTimes(1);
    });
    await vi.waitFor(() => {
      expect(screen.getByText("login-page")).toBeInTheDocument();
    });
  });

  it("opens the account menu on click and closes it on Escape", async () => {
    renderSignedInLaunchPage();

    const trigger = await screen.findByTestId("sdkwork-auth-account-menu-trigger");
    fireEvent.click(trigger);
    expect(screen.getByRole("menu")).toBeInTheDocument();

    fireEvent.keyDown(document, { key: "Escape" });

    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    expect(trigger).toHaveFocus();
  });
});

describe("sdkwork auth page desktop browser-login entry", () => {
  function renderAuthPage(binding?: SdkworkAuthDesktopBrowserLoginBinding) {
    const controller = createSdkworkAuthController({
      service: {
        getCurrentSession: vi.fn().mockResolvedValue(null),
        getCurrentUser: vi.fn().mockResolvedValue(null),
      },
    });
    return render(
      <SdkworkI18nProvider catalogs={[SDKWORK_AUTH_I18N_CATALOG]} locale="en-US">
        <MemoryRouter initialEntries={["/auth/login"]}>
          <SdkworkAuthPage basePath="/auth" controller={controller} desktopBrowserLogin={binding} />
        </MemoryRouter>
      </SdkworkI18nProvider>,
    );
  }

  it("hides the entry on pure web (no binding provided)", () => {
    renderAuthPage(undefined);
    expect(
      screen.queryByTestId("sdkwork-desktop-browser-login-entry"),
    ).not.toBeInTheDocument();
  });

  it("renders the entry, starts the browser login, and shows the waiting state", async () => {
    const waitingListeners = new Set<() => void>();
    let waiting = false;
    const begin = vi.fn(async () => {
      waiting = true;
      for (const listener of [...waitingListeners]) {
        listener();
      }
    });
    const binding: SdkworkAuthDesktopBrowserLoginBinding = {
      begin,
      cancel: vi.fn(() => {
        waiting = false;
        for (const listener of [...waitingListeners]) {
          listener();
        }
      }),
      isWaiting: () => waiting,
      subscribe: (listener) => {
        waitingListeners.add(listener);
        return () => {
          waitingListeners.delete(listener);
        };
      },
    };

    renderAuthPage(binding);
    const entry = await screen.findByTestId("sdkwork-desktop-browser-login-entry");
    fireEvent.click(entry);
    await vi.waitFor(() => {
      expect(begin).toHaveBeenCalledTimes(1);
    });
    await vi.waitFor(() => {
      expect(screen.getByTestId("sdkwork-desktop-browser-login-waiting")).toBeInTheDocument();
    });
    expect(screen.getByText(/Finish signing in from your default browser/iu)).toBeInTheDocument();
    expect(screen.getByText(/Finish signing in from your default browser/iu)).toHaveAttribute("role", "status");

    fireEvent.click(screen.getByTestId("sdkwork-desktop-browser-login-cancel"));
    await vi.waitFor(() => {
      expect(screen.getByTestId("sdkwork-desktop-browser-login-entry")).toBeInTheDocument();
    });
  });
});

describe("provider login completes a pending desktop authorization", () => {
  function LocationProbe() {
    return <output data-testid="desktop-handoff-location" />;
  }

  it("completes the pending authorization and hands off to the deep link", async () => {
    const completeOAuthAuthorization = vi.fn().mockImplementation(async (stateId: string) => {
      expect(stateId).toBe("pending-state-1");
      return {
        authorizationCode: "authz-code",
        redirectUrl: "sdkwork-iam://auth/callback?code=final-code&state=s",
      };
    });
    const signInWithOAuth = vi.fn().mockResolvedValue({
      accessToken: "a",
      authToken: "b",
      user: { displayName: "P" },
    });
    const controller = createSdkworkAuthController({
      service: {
        completeOAuthAuthorization,
        getCurrentSession: vi.fn().mockResolvedValue(null),
        getCurrentUser: vi.fn().mockResolvedValue(null),
        signInWithOAuth,
      },
    });

    render(
      <SdkworkI18nProvider catalogs={[SDKWORK_AUTH_I18N_CATALOG]} locale="en-US">
        <MemoryRouter
          initialEntries={[
            "/oauth/callback/github?code=provider-code&state=st&oauthAuthorizationStateId=pending-state-1",
          ]}
        >
          <Routes>
            <Route
              element={
                <SdkworkAuthOAuthCallbackPage
                  controller={controller}
                  runtimeConfig={{
                    oauthLoginEnabled: true,
                    oauthProviders: ["github"],
                  }}
                />
              }
              path="/oauth/callback/:provider"
            />
            <Route element={<LocationProbe />} path="*" />
          </Routes>
        </MemoryRouter>
      </SdkworkI18nProvider>,
    );

    await vi.waitFor(() => {
      expect(completeOAuthAuthorization).toHaveBeenCalledWith("pending-state-1");
    });
  });
});

describe("auth page account choice for an already-authenticated browser user", () => {
  it("shows the account choice instead of auto-completing the pending authorization", async () => {
    const completeOAuthAuthorization = vi.fn(async () => ({
      authorizationCode: "authz-code",
      redirectUrl: "sdkwork-iam://auth/callback?code=final-code&state=s",
    }));
    const controller = createSdkworkAuthController({
      service: {
        completeOAuthAuthorization,
        getCurrentSession: vi.fn().mockResolvedValue({
          accessToken: mockAccessToken("account-choice-access"),
          authToken: mockAuthToken("account-choice-auth"),
          user: { displayName: "Session User" },
        }),
        getCurrentUser: vi.fn().mockResolvedValue(null),
      },
    });

    render(
      <SdkworkI18nProvider catalogs={[SDKWORK_AUTH_I18N_CATALOG]} locale="en-US">
        <MemoryRouter initialEntries={["/oauth/login?oauthAuthorizationStateId=pending-state-9"]}>
          <Routes>
            <Route
              element={<SdkworkAuthPage basePath="/auth" controller={controller} />}
              path="/oauth/login"
            />
          </Routes>
        </MemoryRouter>
      </SdkworkI18nProvider>,
    );

    // The browser user confirms the account first: landing on the pending
    // authorization never signs the app in behind their back.
    expect(
      await screen.findByTestId("sdkwork-auth-account-choice"),
    ).toBeInTheDocument();
    expect(completeOAuthAuthorization).not.toHaveBeenCalled();
    expect(screen.getAllByText("Session User").length).toBeGreaterThan(0);
  });
});
