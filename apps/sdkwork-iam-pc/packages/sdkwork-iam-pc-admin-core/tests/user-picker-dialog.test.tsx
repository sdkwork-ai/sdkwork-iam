import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import {
  SdkworkIamUserPickerDialog,
  type SdkworkIamUserPickerCopy,
  type SdkworkIamUserPickerUser,
} from "../src";

const copy: SdkworkIamUserPickerCopy = {
  title: "Pick a user",
  searchLabel: "Search users",
  searchPlaceholder: "Search users",
  searchAction: "Search",
  searchReset: "Reset",
  loadingLabel: "Loading users…",
  errorTitle: "Users could not be loaded",
  emptyTitle: "No users",
  emptyDescription: "No users to pick.",
  noSearchResultsTitle: "No matches",
  noSearchResultsDescription: "Try another keyword.",
  resultsSummary: "Total {total}",
  selectedSummary: "{count} selected",
  noneSelected: "Nothing selected",
  clear: "Clear",
  cancel: "Cancel",
  confirm: "Confirm",
  confirmCount: "Confirm ({count})",
  alreadySelected: "Already added",
  selectedListTitle: "Selected ({count})",
  removeSelection: "Remove {name}",
  partialFailureTitle: "{count} could not be added",
  unavailableDisabledUser: "This account is disabled",
  hideUnavailable: "Hide {count} unavailable",
  allUnavailableTitle: "No members to add",
  allUnavailableDescription: "Every member is already here.",
  create: "New user",
  createTitle: "New user",
  createDescription: "Create a user.",
  createSubmit: "Create",
  createCancel: "Cancel",
  requiredHint: "Fields marked * are required.",
  createName: "Display name",
  createUsername: "Username",
  createEmail: "Email",
  createPhone: "Phone",
  createPassword: "Initial password",
  createPasswordConfirm: "Confirm password",
  createPasswordHint: "8-64 characters, optional when a contact is provided.",
  loginCapabilityRequired: "Set a password or provide an email or phone.",
  passwordMismatch: "The two passwords do not match.",
  passwordOutOfRange: "The password must be 8-64 characters.",
  createNameRequired: "Enter a display name.",
  createUsernameRequired: "Enter a username.",
  usernameInvalid: "Use 3-64 letters, digits and . _ @ + -",
  emailInvalid: "Enter a valid email address",
  phoneInvalid: "Enter a valid phone number",
  usernameTaken: "This username is taken",
  emailTaken: "This email is taken",
  phoneTaken: "This phone is taken",
  identityChecking: "Checking availability…",
  createFailed: "The user could not be created.",
  pagination: { next: "Next", pageSize: "Page size", previous: "Previous", total: "Total {total}" },
};

const users: SdkworkIamUserPickerUser[] = [
  { displayName: "Alice", id: "user-1", username: "alice" },
  { displayName: "Bob", id: "user-2", username: "bob" },
];

function renderDialog(props: Partial<React.ComponentProps<typeof SdkworkIamUserPickerDialog>> = {}) {
  const onConfirm = vi.fn();
  const onOpenChange = vi.fn();
  render(
    <SdkworkIamUserPickerDialog
      copy={copy}
      loadUsers={vi.fn().mockResolvedValue({
        items: users,
        pageInfo: { mode: "offset", page: 1, pageSize: 20, totalItems: 2, totalPages: 1 },
      })}
      onConfirm={onConfirm}
      onOpenChange={onOpenChange}
      open
      {...props}
    />,
  );
  return { onConfirm, onOpenChange };
}

describe("SdkworkIamUserPickerDialog", () => {
  it("selects one row in single mode and confirms it", async () => {
    const { onConfirm, onOpenChange } = renderDialog({ selectionMode: "single" });

    fireEvent.click(await screen.findByRole("radio", { name: /Alice/u }));
    fireEvent.click(screen.getByRole("radio", { name: /Bob/u }));
    fireEvent.click(screen.getByRole("button", { name: "Confirm" }));

    expect(onConfirm).toHaveBeenCalledTimes(1);
    expect(onConfirm.mock.calls[0]?.[0]).toEqual([users[1]]);
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("keeps every picked row in multiple mode", async () => {
    const { onConfirm } = renderDialog({ selectionMode: "multiple" });

    fireEvent.click(await screen.findByRole("checkbox", { name: /Alice/u }));
    fireEvent.click(screen.getByRole("checkbox", { name: /Bob/u }));
    fireEvent.click(screen.getByRole("button", { name: "Confirm (2)" }));

    expect(onConfirm.mock.calls[0]?.[0]).toEqual(users);
  });

  it("does not let a row that is already assigned be picked", async () => {
    const { onConfirm } = renderDialog({ disabledUserIds: ["user-1"], selectionMode: "multiple" });

    // The row's accessible name now carries why it is inert, so a screen-reader
    // user learns the reason instead of meeting a silently dead control.
    const alreadyAdded = (await screen.findAllByRole("checkbox")).find(
      (row) => row.getAttribute("aria-label")?.startsWith("Alice") === true,
    );
    expect(alreadyAdded).toBeTruthy();
    expect(alreadyAdded?.getAttribute("aria-label")).toContain("Already added");
    expect(alreadyAdded.getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(alreadyAdded);
    expect(alreadyAdded.getAttribute("aria-checked")).toBe("false");

    fireEvent.click(screen.getByRole("checkbox", { name: /Bob/u }));
    fireEvent.click(screen.getByRole("button", { name: "Confirm (1)" }));
    expect(onConfirm.mock.calls[0]?.[0]).toEqual([users[1]]);
  });

  // The in-dialog create flow is what lets an operator add a person who is not
  // in the directory yet without leaving the picker; the created row has to be
  // selected immediately or the action would be pointless.
  it("creates a person from inside the dialog and selects it", async () => {
    const created: SdkworkIamUserPickerUser = { displayName: "Carol", id: "user-3", username: "carol" };
    const createUser = vi.fn().mockResolvedValue(created);
    const { onConfirm } = renderDialog({ createUser, selectionMode: "multiple" });

    fireEvent.click(await screen.findByRole("button", { name: "New user" }));
    fireEvent.click(await screen.findByRole("button", { name: "Create" }));

    expect(await screen.findByText("Enter a display name.")).toBeTruthy();
    expect(screen.getByText("Enter a username.")).toBeTruthy();
    expect(createUser).not.toHaveBeenCalled();

    fireEvent.change(screen.getByLabelText(/Display name/u), { target: { value: "Carol" } });
    fireEvent.change(screen.getByLabelText(/Username/u), { target: { value: "carol" } });
    fireEvent.change(screen.getByLabelText(/Email/u), { target: { value: "carol@sdkwork.com" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));

    await waitFor(() => expect(createUser).toHaveBeenCalledWith({
      displayName: "Carol",
      username: "carol",
      email: "carol@sdkwork.com",
    }));
    fireEvent.click(await screen.findByRole("button", { name: "Confirm (1)" }));
    expect(onConfirm.mock.calls[0]?.[0]).toEqual([created]);
  });

  it("pages the server list through the injected loader", async () => {
    const loadUsers = vi.fn().mockResolvedValue({
      items: users,
      pageInfo: { mode: "offset", page: 1, pageSize: 20, totalItems: 42, totalPages: 3 },
    });
    renderDialog({ loadUsers });

    await screen.findByRole("checkbox", { name: /Alice/u });
    fireEvent.click(screen.getByRole("button", { name: "Next" }));

    await waitFor(() => expect(loadUsers).toHaveBeenLastCalledWith({ page: 2, pageSize: 20, q: "" }));
  });

  // The pager is part of the pinned footer, not the end of the scrolling body:
  // a full page of members used to push the pager below the fold, so the page
  // controls sat inside the scroll area while the confirm action stayed pinned.
  it("renders the pager inside the dialog footer", async () => {
    renderDialog({
      loadUsers: vi.fn().mockResolvedValue({
        items: users,
        pageInfo: { mode: "offset", page: 1, pageSize: 20, totalItems: 42, totalPages: 3 },
      }),
    });

    await screen.findByRole("checkbox", { name: /Alice/u });

    const footer = document.querySelector('[data-slot="picker-dialog-footer"]');
    const body = document.querySelector('[data-slot="picker-dialog-body"]');
    expect(footer).toBeTruthy();
    expect(body).toBeTruthy();

    expect(footer?.querySelector('[data-sdk-region="user-picker-footer-pager"]')).toBeTruthy();
    expect(footer?.querySelector('[data-sdk-pattern="picker-selection-footer"]')).toBeTruthy();
    // The pager must not be part of the scrollable body anymore.
    expect(body?.querySelector('[data-sdk-region="user-picker-footer-pager"]')).toBeNull();
  });

  // Clearing is part of the footer band; it must drop the selection without
  // closing the dialog or resetting the page the operator is on.
  it("clears the selection from the footer", async () => {
    const { onConfirm, onOpenChange } = renderDialog({ selectionMode: "multiple" });

    fireEvent.click(await screen.findByRole("checkbox", { name: /Alice/u }));
    expect(screen.getByRole("button", { name: "Confirm (1)" })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Clear" }));

    expect(screen.getByRole("button", { name: "Confirm" })).toBeTruthy();
    expect(onConfirm).not.toHaveBeenCalled();
    expect(onOpenChange).not.toHaveBeenCalledWith(false);
  });

  // A created account only gets a password credential when one is issued, and a
  // passwordless account can only sign in with an email/phone verification code.
  // The form therefore refuses a draft that has neither.
  it("requires a login path and forwards the issued password", async () => {
    const created: SdkworkIamUserPickerUser = { displayName: "Carol", id: "user-3", username: "carol" };
    const createUser = vi.fn().mockResolvedValue(created);
    renderDialog({ createUser, selectionMode: "multiple" });

    fireEvent.click(await screen.findByRole("button", { name: "New user" }));
    fireEvent.change(screen.getByLabelText(/Display name/u), { target: { value: "Carol" } });
    fireEvent.change(screen.getByLabelText(/Username/u), { target: { value: "carol" } });

    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    expect(await screen.findByText(copy.loginCapabilityRequired)).toBeTruthy();
    expect(createUser).not.toHaveBeenCalled();

    fireEvent.change(screen.getByLabelText(/Initial password/u), { target: { value: "Passw0rd!" } });
    fireEvent.change(screen.getByLabelText(/Confirm password/u), { target: { value: "Passw0rd?" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    expect(await screen.findByText(copy.passwordMismatch)).toBeTruthy();
    expect(createUser).not.toHaveBeenCalled();

    fireEvent.change(screen.getByLabelText(/Confirm password/u), { target: { value: "Passw0rd!" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));

    await waitFor(() => expect(createUser).toHaveBeenCalledWith({
     displayName: "Carol",
     initialPassword: "Passw0rd!",
     username: "carol",
   }));
 });

  // Blocked rows are shown with their reason by default: a member who silently
  // vanished would read as "not in the organization" rather than "already here".
  // The toggle is the opt-in for an operator who wants a shortlist.
  it("keeps unavailable rows visible with their reason and can hide them on demand", async () => {

    renderDialog({
      selectionMode: "multiple",
      unavailableReasons: { "user-1": "Already in this department" },
    });

    const alice = await screen.findByRole("checkbox", { name: /Already in this department/u });
    expect(alice.getAttribute("aria-disabled")).toBe("true");
    expect(screen.getByText("Already in this department")).toBeTruthy();

    fireEvent.click(screen.getByRole("checkbox", { name: /Hide 1 unavailable/u }));

    await waitFor(() => {
      expect(screen.queryByRole("checkbox", { name: /Already in this department/u })).toBeNull();
    });
    expect(screen.getByRole("checkbox", { name: /Bob/u })).toBeTruthy();
  });

  // The list is server-paged, so typing must not issue one request per keystroke.
  // Search-as-you-type is debounced, and Escape restores the unfiltered list
  // without the operator having to reach for the reset control.
  it("debounces search-as-you-type and restores the list on Escape", async () => {
    const loadUsers = vi.fn().mockResolvedValue({
      items: users,
      pageInfo: { mode: "offset", page: 1, pageSize: 20, totalItems: 2, totalPages: 1 },
    });
    renderDialog({ loadUsers });

    await screen.findByRole("checkbox", { name: /Alice/u });
    expect(loadUsers).toHaveBeenCalledTimes(1);

    const search = screen.getByLabelText(copy.searchLabel);
    fireEvent.change(search, { target: { value: "ali" } });
    // Still inside the debounce window: no extra request yet.
    expect(loadUsers).toHaveBeenCalledTimes(1);

    await waitFor(() => expect(loadUsers).toHaveBeenLastCalledWith({ page: 1, pageSize: 20, q: "ali" }));

    fireEvent.keyDown(search, { key: "Escape" });

    await waitFor(() => expect(loadUsers).toHaveBeenLastCalledWith({ page: 1, pageSize: 20, q: "" }));
    expect((search as HTMLInputElement).value).toBe("");
  });

  // Selection has to survive paging and searching: an operator who picks
  // somebody on page 1 and then pages to 3 must still see them picked. The
  // picked summary in the footer is what makes this observable (and undoable).
  it("keeps a selection made on another page and shows it in the footer summary", async () => {
    const pageOne = [{ displayName: "Alice", id: "user-1" }];
    const pageTwo = [{ displayName: "Dana", id: "user-9" }];
    let current = pageOne;
    const loadUsers = vi.fn(async ({ page }) => {
      current = page === 2 ? pageTwo : pageOne;
      return {
        items: current,
        pageInfo: { mode: "offset", page, pageSize: 1, totalItems: 2, totalPages: 2 },
      };
    });
    const { onConfirm } = renderDialog({ loadUsers, pageSize: 1, selectionMode: "multiple" });

    fireEvent.click(await screen.findByRole("checkbox", { name: /Alice/u }));
    expect(screen.getByRole("button", { name: "Confirm (1)" })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    await screen.findByRole("checkbox", { name: /Dana/u });

    // Alice is off-screen now, but still listed as picked.
    const picked = document.querySelector('[data-sdk-region="user-picker-selected"]');
    expect(picked?.textContent).toContain("Alice");
    expect(screen.getByRole("button", { name: "Confirm (1)" })).toBeTruthy();

    fireEvent.click(screen.getByRole("checkbox", { name: /Dana/u }));
    fireEvent.click(screen.getByRole("button", { name: "Confirm (2)" }));

    // Both identities are delivered, in selection order.
    expect(onConfirm.mock.calls[0]?.[0]).toEqual([
      { displayName: "Alice", id: "user-1" },
      { displayName: "Dana", id: "user-9" },
    ]);
  });

  it("keeps the dialog open and shows the rejection while an async save retries", async () => {
    let rejectSave: ((error: Error) => void) | undefined;
    const onConfirm = vi
      .fn()
      .mockImplementationOnce(() => new Promise<void>((_, reject) => { rejectSave = reject; }))
      .mockResolvedValue(undefined);
    const { onOpenChange } = renderDialog({ onConfirm, selectionMode: "single" });

    fireEvent.click(await screen.findByRole("radio", { name: /Alice/u }));
    fireEvent.click(screen.getByRole("button", { name: "Confirm" }));
    expect(onOpenChange).not.toHaveBeenCalledWith(false);

    rejectSave?.(new Error("The super administrator could not be set."));
    expect(await screen.findByRole("alert")).toBeTruthy();
    expect(screen.getByText("The super administrator could not be set.")).toBeTruthy();
    expect(onOpenChange).not.toHaveBeenCalledWith(false);

    fireEvent.click(screen.getByRole("button", { name: "Confirm" }));
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
  });

  // The form used to accept any string in any field: an email pasted into the
  // phone box was submitted as a phone number and the account was created
  // unreachable.
  it("rejects a malformed identity before submitting", async () => {
    // The resolved user is not optional: after a successful submit the dialog
    // inserts the created row and selects it, so a mock that resolves
    // `undefined` throws inside the state updater and only shows up as an
    // unhandled exception rather than a failing assertion.
    const createUser = vi.fn().mockResolvedValue({
      displayName: "Carol",
      id: "user-10",
      username: "carol",
    });
    renderDialog({ createUser, selectionMode: "multiple" });

    fireEvent.click(await screen.findByRole("button", { name: "New user" }));
    fireEvent.change(screen.getByLabelText(/Display name/u), { target: { value: "Carol" } });
    fireEvent.change(screen.getByLabelText(/Username/u), { target: { value: "carol" } });
    fireEvent.change(screen.getByLabelText(/Phone/u), { target: { value: "carol@example.com" } });

    // The invalid phone is reported while typing, not on submit.
    expect(await screen.findByText("Enter a valid phone number")).toBeTruthy();

    const submit = screen.getByRole("button", { name: "Create" }) as HTMLButtonElement;
    expect(submit.disabled).toBe(true);
    fireEvent.click(submit);
    expect(createUser).not.toHaveBeenCalled();

    fireEvent.change(screen.getByLabelText(/Phone/u), { target: { value: "13800138000" } });
    fireEvent.change(screen.getByLabelText(/Initial password/u), { target: { value: "Passw0rd!" } });
    fireEvent.change(screen.getByLabelText(/Confirm password/u), { target: { value: "Passw0rd!" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));

    await waitFor(() => expect(createUser).toHaveBeenCalledWith({
      displayName: "Carol",
      initialPassword: "Passw0rd!",
      phone: "13800138000",
      username: "carol",
    }));
  });

  // A taken username must be reported on the field before the operator submits,
  // so a clash never becomes a silent "reuse the existing account".
  it("blocks submit when the host reports a taken identity", async () => {
    const createUser = vi.fn();
    const checkIdentity = vi.fn().mockResolvedValue({ field: "username", message: "This username is taken" });
    renderDialog({ checkIdentity, createUser, selectionMode: "multiple" });

    fireEvent.click(await screen.findByRole("button", { name: "New user" }));
    fireEvent.change(screen.getByLabelText(/Display name/u), { target: { value: "Carol" } });
    fireEvent.change(screen.getByLabelText(/Username/u), { target: { value: "carol" } });
    fireEvent.change(screen.getByLabelText(/Initial password/u), { target: { value: "Passw0rd!" } });
    fireEvent.change(screen.getByLabelText(/Confirm password/u), { target: { value: "Passw0rd!" } });

    expect(await screen.findByText("This username is taken")).toBeTruthy();

    // The reported clash is already spelled out under the field, so the action
    // must not look live: an enabled button that silently refuses to submit
    // reads as a broken form.
    const submit = screen.getByRole("button", { name: "Create" }) as HTMLButtonElement;
    expect(submit.disabled).toBe(true);
    fireEvent.click(submit);
    expect(createUser).not.toHaveBeenCalled();
  });

  // The dialog owns no i18n catalog. Without a host describer an unexpected
  // backend failure reaches a zh-CN operator as the server's English detail.
  it("shows the host's localized wording for an unclassified create failure", async () => {
    const createUser = vi.fn().mockRejectedValue(Object.assign(new Error("Forbidden"), { code: 40301 }));
    const describeCreateError = vi.fn().mockReturnValue("没有创建成员的权限");
    renderDialog({ createUser, describeCreateError, selectionMode: "multiple" });

    fireEvent.click(await screen.findByRole("button", { name: "New user" }));
    fireEvent.change(screen.getByLabelText(/Display name/u), { target: { value: "Carol" } });
    fireEvent.change(screen.getByLabelText(/Username/u), { target: { value: "carol" } });
    fireEvent.change(screen.getByLabelText(/Initial password/u), { target: { value: "Passw0rd!" } });
    fireEvent.change(screen.getByLabelText(/Confirm password/u), { target: { value: "Passw0rd!" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));

    expect(await screen.findByText("没有创建成员的权限")).toBeTruthy();
    expect(describeCreateError).toHaveBeenCalled();
  });
  // A verdict that arrives after the field changed must be discarded.
  //
  // The debounced check used to keep matching the previous run, so clearing the
  // username after a slow "already taken" answer left that error attached to an
  // empty field — and the submit button stayed disabled for a value the operator
  // had already removed.
  it("discards a duplicate verdict that arrives after the field is cleared", async () => {
    let release: ((issue: { field: "username"; message: string } | undefined) => void) | undefined;
    const checkIdentity = vi.fn().mockImplementation(() => new Promise((resolve) => {
      release = resolve;
    }));
    renderDialog({ checkIdentity, createUser: vi.fn(), selectionMode: "multiple" });

    fireEvent.click(await screen.findByRole("button", { name: "New user" }));
    fireEvent.change(screen.getByLabelText(/Display name/u), { target: { value: "Carol" } });
    fireEvent.change(screen.getByLabelText(/Initial password/u), { target: { value: "Passw0rd!" } });
    fireEvent.change(screen.getByLabelText(/Confirm password/u), { target: { value: "Passw0rd!" } });
    fireEvent.change(screen.getByLabelText(/Username/u), { target: { value: "carol" } });

    // Wait for the debounce to fire, then clear the field while the call hangs.
    await waitFor(() => expect(checkIdentity).toHaveBeenCalled());
    fireEvent.change(screen.getByLabelText(/Username/u), { target: { value: "" } });
    await waitFor(() => expect(screen.queryByText("This username is taken")).toBeNull());

    // The stale answer lands now; it must not resurrect the error.
    release?.({ field: "username", message: "This username is taken" });
    await new Promise((resolve) => setTimeout(resolve, 50));

    expect(screen.queryByText("This username is taken")).toBeNull();
  });

  // The roster is the point of the dialog, so it has to claim a taller share of
  // the screen than the kernel's 80% default: at 80% the list read as a
  // compressed strip between the header and the pinned footer.
  it("claims a taller, viewport-relative share of the screen", async () => {
    renderDialog({ selectionMode: "multiple" });

    const content = await waitFor(() => {
      const element = document.querySelector('[data-sdk-region="picker-dialog-content"]');
      expect(element).toBeTruthy();
      return element as HTMLElement;
    });

    // A share of the viewport, not a pixel height: the dialog has to keep
    // scaling with the display it is opened on.
    expect(content.style.height).toBe("90vh");
    expect(content.style.maxHeight).toBe("90vh");
    // The kernel still owns the horizontal share and the chrome.
    expect(content.style.width).toBe("80vw");
  });
});
