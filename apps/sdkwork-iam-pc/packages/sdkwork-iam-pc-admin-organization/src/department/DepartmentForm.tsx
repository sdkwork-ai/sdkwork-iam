import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";

import { Input } from "@sdkwork/ui-pc-react";

import type { SdkworkIamDepartment, SdkworkIamDepartmentDraft } from "../types/organization-admin-types";
import {
  resolveSdkworkIamDepartmentCreatePath,
  resolveSdkworkIamDepartmentEditPath,
  type SdkworkIamDepartmentPathNode,
} from "./department-path";
import { SdkworkIamDepartmentPathBreadcrumb } from "./DepartmentPathBreadcrumb";
import {
  SdkworkIamDepartmentParentPicker,
  type SdkworkIamDepartmentParentPickerCopy,
} from "./DepartmentParentPicker";

export type SdkworkIamDepartmentFormMode = "create" | "edit";

/** Validation message ids; the host maps them to its own copy. */
export type SdkworkIamDepartmentFormErrorKey =
  | "codeInvalid"
  | "codeRequired"
  | "nameRequired";

export interface SdkworkIamDepartmentFormCopy {
  /** Hint under the code field while creating. */
  codeHint?: string;
  codeLabel: string;
  codePlaceholder?: string;
  /** Validation message for a missing code while creating. */
  codeRequired: string;
  /** Validation message for a code that violates the backend pattern. */
  codeInvalid: string;
  /** Accessible name for the path breadcrumb. */
  pathAriaLabel?: string;
  /** Node name for the organization root. */
  pathRootLabel: string;
  /**
   * Final breadcrumb node while creating, used until the operator types a name.
   *
   * The typed name always wins: the node exists to show the department being
   * created, so a fixed label must not hide what the operator just entered.
   */
  pathPlaceholder?: string;
  /**
   * Copy for the interactive parent picker.
   *
   * Supplying it (together with `onParentChange`) turns the breadcrumb into the
   * control that picks where the department lands.
   */
  parentPicker?: SdkworkIamDepartmentParentPickerCopy;
  nameLabel: string;
  namePlaceholder?: string;
  nameRequired: string;
}

export interface SdkworkIamDepartmentFormProps {
  mode: SdkworkIamDepartmentFormMode;
  /** Draft the form edits; the host owns it so submit and reset stay in one place. */
  draft: SdkworkIamDepartmentDraft;
  onDraftChange: (draft: SdkworkIamDepartmentDraft) => void;
  /** Department being edited; required for `mode="edit"`. */
  editingDepartment?: SdkworkIamDepartment;
  /**
   * Every department of the organization.
   *
   * The path above the form is resolved from this list, so it must contain the
   * ancestors of `draft.parentDepartmentId` (or of `editingDepartment`). A parent
   * missing here terminates the chain rather than inventing a level.
   */
  departments: readonly SdkworkIamDepartment[];
  copy: SdkworkIamDepartmentFormCopy;
  /**
   * Controlled path override.
   *
   * Hosts that know the exact landing position (for example a tree row action
   * that always creates under one node) can pass it directly; omitting it lets
   * the form derive the chain from `departments` and the draft.
   */
  pathNodes?: readonly SdkworkIamDepartmentPathNode[];
  /**
   * Called when the operator picks a different parent for a department being
   * created.
   *
   * With this handler (and `copy.parentPicker`) the breadcrumb is the parent
   * selector: clicking it opens a chooser instead of rendering a second control
   * below the fields.
   */
  onParentChange?: (parentDepartmentId: string) => void;
  /** Rendered after the code field, for fields this form does not own. */
  children?: ReactNode;
  /** Reports the first validation failure, or `undefined` once the form is valid. */
  onValidationChange?: (error: SdkworkIamDepartmentFormErrorKey | undefined) => void;
  /** Prevents the code field from auto-seeding while the host is still loading. */
  disabled?: boolean;
  /** Marks the fields that failed validation after a submit attempt. */
  submitAttempted?: boolean;
}

/**
 * Department create/edit fields shared by every surface that manages departments.
 *
 * The form owns the one thing that must not diverge between callers: the
 * breadcrumb showing where the department will land, resolved from the
 * organization's department list. Field rendering, the required-field rules the
 * backend enforces, and inline error reporting live here too, so a new caller
 * gets the same behaviour without copying it.
 *
 * The dialog chrome (drawer vs modal), the submit/cancel buttons, and the
 * extra fields a surface needs are deliberately left to the host: those are the
 * parts that legitimately differ, and keeping them out keeps this component
 * usable from both.
 */
export function SdkworkIamDepartmentForm({
  mode,
  draft,
  onDraftChange,
  editingDepartment,
  departments,
  copy,
  pathNodes,
  onParentChange,
  children,
  onValidationChange,
  disabled,
  submitAttempted,
}: SdkworkIamDepartmentFormProps) {
  // A field reports its required violation only after the operator left it or
  // pressed submit, so a pristine form never opens in red.
  const [touchedFields, setTouchedFields] = useState<{ code?: boolean; name?: boolean }>({});

  useEffect(() => {
    setTouchedFields({});
  }, [mode, editingDepartment?.departmentId]);

  const nameMissing = draft.name.trim().length === 0;
  const codeMissing = mode === "create" && (draft.code ?? "").trim().length === 0;
  const codeInvalid = mode === "create" && !codeMissing && !isValidDepartmentCode(draft.code ?? "");

  const validationError: SdkworkIamDepartmentFormErrorKey | undefined = nameMissing
    ? "nameRequired"
    : codeMissing
      ? "codeRequired"
      : codeInvalid
        ? "codeInvalid"
        : undefined;

  useEffect(() => {
    onValidationChange?.(validationError);
  }, [onValidationChange, validationError]);

  const resolvedPathNodes = useMemo(() => {
    if (pathNodes) {
      return pathNodes;
    }
    const placeholder = draft.name.trim() || copy.pathPlaceholder || copy.nameLabel;
    return mode === "edit"
      ? resolveSdkworkIamDepartmentEditPath(departments, editingDepartment, copy.pathRootLabel)
      : resolveSdkworkIamDepartmentCreatePath(
          departments,
          draft.parentDepartmentId,
          copy.pathRootLabel,
          placeholder,
        );
  }, [
    copy.nameLabel,
    copy.pathPlaceholder,
    copy.pathRootLabel,
    departments,
    draft.name,
    draft.parentDepartmentId,
    editingDepartment,
    mode,
    pathNodes,
  ]);

  const nameError = (submitAttempted || touchedFields.name) && nameMissing
    ? copy.nameRequired
    : undefined;
  const codeError = submitAttempted || touchedFields.code
    ? codeMissing
      ? copy.codeRequired
      : codeInvalid
        ? copy.codeInvalid
        : undefined
    : undefined;

  return (
    <div className="space-y-4" data-sdkwork-department-form={mode}>
      {/*
       * Where the department lands is one fact, so it has one control: the
       * breadcrumb itself opens the parent chooser, and the pencil signals that
       * the position is editable. A second parent field below the name would ask
       * the same question twice and let the two answers drift apart.
       */}
      {mode === "create" && onParentChange && copy.parentPicker ? (
        <SdkworkIamDepartmentParentPicker
          copy={copy.parentPicker}
          departments={departments}
          onChange={onParentChange}
          pathNodes={resolvedPathNodes}
          rootLabel={copy.pathRootLabel}
          value={draft.parentDepartmentId ?? ""}
        />
      ) : (
        <SdkworkIamDepartmentPathBreadcrumb
          ariaLabel={copy.pathAriaLabel}
          nodes={resolvedPathNodes}
        />
      )}

      <label className="block space-y-1.5 text-sm">
        <span className="flex items-center gap-1 font-medium text-[var(--sdk-color-text-primary)]">
          {copy.nameLabel}
          <span aria-hidden="true" className="text-[var(--sdk-color-state-danger)]">*</span>
        </span>
        <Input
          aria-invalid={nameError ? true : undefined}
          aria-required={true}
          autoFocus
          disabled={disabled}
          maxLength={64}
          onBlur={() => setTouchedFields((current) => ({ ...current, name: true }))}
          onChange={(event) => onDraftChange({ ...draft, name: event.target.value })}
          placeholder={copy.namePlaceholder}
          value={draft.name}
        />
        {nameError ? (
          <span className="block text-xs text-[var(--sdk-color-state-danger)]" role="alert">
            {nameError}
          </span>
        ) : null}
      </label>

      <label className="block space-y-1.5 text-sm">
        <span className="flex items-center gap-1 font-medium text-[var(--sdk-color-text-primary)]">
          {copy.codeLabel}
          {mode === "create" ? (
            <span aria-hidden="true" className="text-[var(--sdk-color-state-danger)]">*</span>
          ) : null}
        </span>
        <Input
          aria-invalid={codeError ? true : undefined}
          aria-required={mode === "create" ? true : undefined}
          disabled={disabled}
          maxLength={64}
          onBlur={() => setTouchedFields((current) => ({ ...current, code: true }))}
          onChange={(event) => onDraftChange({ ...draft, code: event.target.value.toLowerCase() })}
          placeholder={copy.codePlaceholder}
          value={draft.code ?? ""}
        />
        {codeError
          ? <span className="block text-xs text-[var(--sdk-color-state-danger)]" role="alert">{codeError}</span>
          : copy.codeHint ? <span className="block text-xs text-[var(--sdk-color-text-muted)]">{copy.codeHint}</span> : null}
      </label>

      {children}
    </div>
  );
}

/**
 * The pattern `POST /backend/v3/api/iam/departments` accepts for `code`.
 *
 * Kept here so every surface rejects a malformed code before dispatching a
 * request the server would answer with 400.
 */
export const SDKWORK_IAM_DEPARTMENT_CODE_PATTERN = /^[a-z0-9][a-z0-9_-]{1,63}$/;

export function isValidDepartmentCode(code: string): boolean {
  return SDKWORK_IAM_DEPARTMENT_CODE_PATTERN.test(code.trim());
}
