import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import {
  MemoryRouter,
  Route,
  Routes,
  useLocation,
  useNavigate,
} from "react-router-dom";
import { SdkworkI18nProvider } from "@sdkwork/i18n-pc-react";
import { SdkworkThemeProvider } from "@sdkwork/ui-pc-react/theme";

import {
  createSdkworkAuthController,
  SDKWORK_AUTH_I18N_CATALOG,
  SdkworkAuthGate,
  SdkworkAuthPage,
} from "../src";

function LocationProbe() {
  const location = useLocation();
  return <div data-testid="location">{`${location.pathname}${location.search}`}</div>;
}

function NavigateProbe({ to }: { readonly to: string }) {
  const navigate = useNavigate();
  return <button type="button" onClick={() => navigate(to)}>navigate</button>;
}

function createDeferred<T>() {
  let resolve!: (value: T | PromiseLike<T>) => void;
  const promise = new Promise<T>((resolvePromise) => {
    resolve = resolvePromise;
  });
  return { promise, resolve };
}

describe("SdkworkAuthGate", () => {
  it("redirects anonymous users on protected routes to login with redirect target", async () => {
    const controller = createSdkworkAuthController({
      service: {
        getCurrentSession: vi.fn().mockResolvedValue(null),
        getCurrentUser: vi.fn().mockResolvedValue(null),
      },
    });

    render(
      <MemoryRouter initialEntries={["/workspace/reports"]}>
        <Routes>
          <Route
            path="*"
            element={(
              <>
                <LocationProbe />
                <SdkworkAuthGate
                  authBasePath="/auth"
                  controller={controller}
                  homePath="/home"
                  protectedPrefixes={["/workspace"]}
                  renderAuthRoutes={<div data-testid="auth-surface">auth</div>}
                >
                  <div data-testid="protected-surface">protected</div>
                </SdkworkAuthGate>
              </>
            )}
          />
        </Routes>
      </MemoryRouter>,
    );

    await waitFor(() => {
      expect(screen.getByTestId("location").textContent).toBe(
        "/auth/login?redirect=%2Fworkspace%2Freports",
      );
    });
    expect(screen.queryByTestId("protected-surface")).toBeNull();
  });

  it("redirects authenticated users away from auth routes to the resolved home target", async () => {
    const controller = createSdkworkAuthController({
      service: {
        getCurrentSession: vi.fn().mockResolvedValue({
          accessToken: "access-token-1",
          authToken: "auth-token-1",
          refreshToken: "refresh-token-1",
          user: {
            displayName: "Sdkwork Operator",
            id: "1",
            username: "sdkwork",
          },
        }),
        getCurrentUser: vi.fn().mockResolvedValue({
          displayName: "Sdkwork Operator",
          id: "1",
          username: "sdkwork",
        }),
      },
    });

    render(
      <MemoryRouter initialEntries={["/auth/login?redirect=%2Fworkspace%2Freports"]}>
        <Routes>
          <Route
            path="*"
            element={(
              <>
                <LocationProbe />
                <SdkworkAuthGate
                  authBasePath="/auth"
                  controller={controller}
                  homePath="/home"
                  protectedPrefixes={["/workspace"]}
                  renderAuthRoutes={<div data-testid="auth-surface">auth</div>}
                >
                  <div data-testid="protected-surface">protected</div>
                </SdkworkAuthGate>
              </>
            )}
          />
        </Routes>
      </MemoryRouter>,
    );

    await waitFor(() => {
      expect(screen.getByTestId("location").textContent).toBe("/workspace/reports");
    });
    expect(screen.queryByTestId("auth-surface")).toBeNull();
  });

  it("renders auth routes for anonymous auth paths", async () => {
    const controller = createSdkworkAuthController({
      service: {
        getCurrentSession: vi.fn().mockResolvedValue(null),
        getCurrentUser: vi.fn().mockResolvedValue(null),
      },
    });

    render(
      <MemoryRouter initialEntries={["/auth/login"]}>
        <Routes>
          <Route
            path="*"
            element={(
              <SdkworkAuthGate
                authBasePath="/auth"
                controller={controller}
                homePath="/home"
                protectedPrefixes={["/workspace"]}
                renderAuthRoutes={<div data-testid="auth-surface">auth</div>}
              >
                <div data-testid="protected-surface">protected</div>
              </SdkworkAuthGate>
            )}
          />
        </Routes>
      </MemoryRouter>,
    );

    await waitFor(() => {
      expect(screen.getByTestId("auth-surface")).toBeTruthy();
    });
  });

  it("keeps the auth page mounted while its own controller actions run", async () => {
    const pageSession = createDeferred<null>();
    const verificationPolicyResult = {
      emailCodeLoginEnabled: false,
      emailRegistrationVerificationRequired: false,
      phoneCodeLoginEnabled: false,
      phoneRegistrationVerificationRequired: false,
    };
    const verificationPolicy = createDeferred<typeof verificationPolicyResult>();
    const scanLoginModes = createDeferred<never[]>();
    const getCurrentSession = vi.fn()
      .mockResolvedValueOnce(null)
      .mockReturnValueOnce(pageSession.promise);
    const getVerificationPolicy = vi.fn().mockReturnValue(verificationPolicy.promise);
    const listScanLoginModes = vi.fn().mockReturnValue(scanLoginModes.promise);
    const controller = createSdkworkAuthController({
      service: {
        getCurrentSession,
        getCurrentUser: vi.fn().mockResolvedValue(null),
        getVerificationPolicy,
        listScanLoginModes,
      },
    });

    render(
      <MemoryRouter initialEntries={["/auth/login"]}>
        <SdkworkThemeProvider defaultTheme="light">
          <SdkworkI18nProvider catalogs={[SDKWORK_AUTH_I18N_CATALOG]}>
            <SdkworkAuthGate
              authBasePath="/auth"
              controller={controller}
              homePath="/home"
              protectedPrefixes={["/workspace"]}
              renderAuthRoutes={(
                <SdkworkAuthPage
                  controller={controller}
                  runtimeConfig={{
                    loginMethods: ["password"],
                    oauthProviders: [],
                    qrLoginEnabled: false,
                  }}
                />
              )}
            >
              <div data-testid="protected-surface">protected</div>
            </SdkworkAuthGate>
          </SdkworkI18nProvider>
        </SdkworkThemeProvider>
      </MemoryRouter>,
    );

    expect(
      await screen.findByRole("heading", {
        level: 1,
        name: /welcome back/i,
      }),
    ).toBeInTheDocument();

    expect(getCurrentSession).toHaveBeenCalledTimes(1);
    expect(getVerificationPolicy).toHaveBeenCalledTimes(1);
    expect(listScanLoginModes).toHaveBeenCalledTimes(1);

    await act(async () => {
      pageSession.resolve(null);
      verificationPolicy.resolve(verificationPolicyResult);
      scanLoginModes.resolve([]);
      await Promise.all([
        pageSession.promise,
        verificationPolicy.promise,
        scanLoginModes.promise,
      ]);
    });

    await waitFor(() => {
      expect(controller.getState().isBusy).toBe(false);
    });
    expect(getCurrentSession).toHaveBeenCalledTimes(1);
    expect(getVerificationPolicy).toHaveBeenCalledTimes(1);
    expect(listScanLoginModes).toHaveBeenCalledTimes(1);
  });

  it("does not re-read the current session on route changes after bootstrap", async () => {
    const getCurrentSession = vi.fn().mockResolvedValue({
      accessToken: "access-token-1",
      authToken: "auth-token-1",
      refreshToken: "refresh-token-1",
      user: {
        displayName: "Sdkwork Operator",
        id: "1",
        username: "sdkwork",
      },
    });
    const controller = createSdkworkAuthController({
      service: {
        getCurrentSession,
        getCurrentUser: vi.fn().mockResolvedValue(null),
      },
    });

    render(
      <MemoryRouter initialEntries={["/overview"]}>
        <Routes>
          <Route
            path="*"
            element={(
              <>
                <LocationProbe />
                <NavigateProbe to="/models" />
                <SdkworkAuthGate
                  authBasePath="/auth"
                  controller={controller}
                  homePath="/home"
                  protectedPrefixes={["/"]}
                >
                  <div data-testid="protected-surface">protected</div>
                </SdkworkAuthGate>
              </>
            )}
          />
        </Routes>
      </MemoryRouter>,
    );

    expect(await screen.findByTestId("protected-surface")).toBeTruthy();
    expect(getCurrentSession).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("button", { name: "navigate" }));
    await waitFor(() => {
      expect(screen.getByTestId("location").textContent).toBe("/models");
    });
    expect(getCurrentSession).toHaveBeenCalledTimes(1);

    // An explicit later bootstrap (authorization refresh) still re-reads once.
    await act(async () => {
      await controller.bootstrap();
    });
    expect(getCurrentSession).toHaveBeenCalledTimes(2);
  });

  it("renders protected children after authenticated bootstrap", async () => {
    const controller = createSdkworkAuthController({
      service: {
        getCurrentSession: vi.fn().mockResolvedValue({
          accessToken: "access-token-1",
          authToken: "auth-token-1",
          refreshToken: "refresh-token-1",
          user: {
            displayName: "Sdkwork Operator",
            id: "1",
            username: "sdkwork",
          },
        }),
        getCurrentUser: vi.fn().mockResolvedValue({
          displayName: "Sdkwork Operator",
          id: "1",
          username: "sdkwork",
        }),
      },
    });

    render(
      <MemoryRouter initialEntries={["/workspace/reports"]}>
        <Routes>
          <Route
            path="*"
            element={(
              <SdkworkAuthGate
                authBasePath="/auth"
                controller={controller}
                homePath="/home"
                protectedPrefixes={["/workspace"]}
                renderAuthRoutes={<div data-testid="auth-surface">auth</div>}
              >
                <div data-testid="protected-surface">protected</div>
              </SdkworkAuthGate>
            )}
          />
        </Routes>
      </MemoryRouter>,
    );

    await waitFor(() => {
      expect(screen.getByTestId("protected-surface")).toBeTruthy();
    });
  });
});
