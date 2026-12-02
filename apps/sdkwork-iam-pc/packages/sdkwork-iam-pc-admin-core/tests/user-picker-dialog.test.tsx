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

    const alreadyAdded = await screen.findByRole("checkbox", { name: /Alice/u });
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
});
