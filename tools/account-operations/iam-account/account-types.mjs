/**
 * Declarative IAM account-type catalog loading, validation, and overlay merge.
 *
 * Authority: `sdkwork-specs/IAM_ACCOUNT_OPERATIONS_SPEC.md` §3.
 *
 * The catalog is data: `schemaVersion: 1` plus a map of account type names to
 * non-empty arrays of IAM role codes. An external overlay uses the same shape
 * and merges over the built-in catalog without code changes.
 */

import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const MODULE_DIR = path.dirname(fileURLToPath(import.meta.url));
const BUILTIN_CATALOG_PATH = path.join(MODULE_DIR, 'account-types.json');

const ACCOUNT_TYPE_NAME_PATTERN = /^[a-z][a-z0-9_]{1,63}$/u;
const ROLE_CODE_PATTERN = /^[a-z][a-z0-9_.-]{1,127}$/u;
const RETIRED_ACCOUNT_TYPES = new Map([
  [
    'operator',
    'The `operator` account type is retired; use `developer` for system '
      + 'development or `open_developer` for open-platform development.',
  ],
]);

export class AccountTypeCatalogError extends Error {
  constructor(message, options = {}) {
    super(message);
    this.name = 'AccountTypeCatalogError';
    this.code = options.code ?? 'IAM_ACCOUNT_TYPE_CATALOG_INVALID';
    this.path = options.path ?? '';
  }
}

function requireRecord(value, label) {
  if (!value || typeof value !== 'object' || Array.isArray(value)) {
    throw new AccountTypeCatalogError(`${label} must be a JSON object.`, { path: label });
  }
  return value;
}

function readAccountTypesMap(catalog, sourceLabel) {
  const record = requireRecord(catalog, sourceLabel);
  if (record.schemaVersion !== 1) {
    throw new AccountTypeCatalogError(
      `${sourceLabel} must declare schemaVersion: 1.`,
      { path: `${sourceLabel}.schemaVersion` },
    );
  }
  const rawTypes = record.accountTypes ?? record.types;
  if (!rawTypes || typeof rawTypes !== 'object' || Array.isArray(rawTypes)) {
    throw new AccountTypeCatalogError(
      `${sourceLabel} must declare an accountTypes object mapping account type names to role codes.`,
      { path: `${sourceLabel}.accountTypes` },
    );
  }
  const entries = Object.entries(rawTypes);
  if (entries.length === 0) {
    throw new AccountTypeCatalogError(
      `${sourceLabel} must declare at least one account type.`,
      { path: `${sourceLabel}.accountTypes` },
    );
  }
  const normalized = {};
  for (const [rawName, rawRoles] of entries) {
    const name = String(rawName).trim();
    if (!ACCOUNT_TYPE_NAME_PATTERN.test(name)) {
      throw new AccountTypeCatalogError(
        `${sourceLabel} account type "${rawName}" is not a valid name `
          + '(lowercase letters, digits, underscore; 2-64 characters).',
        { path: `${sourceLabel}.accountTypes.${rawName}` },
      );
    }
    const retired = RETIRED_ACCOUNT_TYPES.get(name);
    if (retired) {
      throw new AccountTypeCatalogError(retired, {
        code: 'IAM_ACCOUNT_TYPE_RETIRED',
        path: `${sourceLabel}.accountTypes.${name}`,
      });
    }
    if (!Array.isArray(rawRoles) || rawRoles.length === 0) {
      throw new AccountTypeCatalogError(
        `${sourceLabel} account type "${name}" must map to a non-empty array of role codes.`,
        { path: `${sourceLabel}.accountTypes.${name}` },
      );
    }
    const roles = [];
    for (const [index, rawRole] of rawRoles.entries()) {
      if (typeof rawRole !== 'string') {
        throw new AccountTypeCatalogError(
          `${sourceLabel} account type "${name}" role at index ${index} must be a string.`,
          { path: `${sourceLabel}.accountTypes.${name}[${index}]` },
        );
      }
      const role = rawRole.trim();
      if (!ROLE_CODE_PATTERN.test(role)) {
        throw new AccountTypeCatalogError(
          `${sourceLabel} account type "${name}" role "${rawRole}" is not a valid IAM role code.`,
          { path: `${sourceLabel}.accountTypes.${name}[${index}]` },
        );
      }
      if (!roles.includes(role)) roles.push(role);
    }
    normalized[name] = roles;
  }
  return normalized;
}

function readCatalogFile(filePath, sourceLabel) {
  let text;
  try {
    text = readFileSync(filePath, 'utf8');
  } catch (error) {
    throw new AccountTypeCatalogError(
      `Unable to read ${sourceLabel} at ${filePath}: `
        + `${error instanceof Error ? error.message : String(error)}`,
      { code: 'IAM_ACCOUNT_TYPE_CATALOG_UNREADABLE' },
    );
  }
  let parsed;
  try {
    parsed = JSON.parse(text);
  } catch (error) {
    throw new AccountTypeCatalogError(
      `${sourceLabel} at ${filePath} is not valid JSON: `
        + `${error instanceof Error ? error.message : String(error)}`,
      { code: 'IAM_ACCOUNT_TYPE_CATALOG_INVALID' },
    );
  }
  return readAccountTypesMap(parsed, sourceLabel);
}

/**
 * Load and validate the effective account-type catalog.
 * @param {object} [options]
 * @param {string | null} [options.overlayPath] - optional external JSON overlay
 * @param {string | null} [options.builtinPath] - test seam for the built-in file
 * @returns {{ schemaVersion: number, accountTypes: Record<string, string[]> }}
 */
export function loadAccountTypeCatalog(options = {}) {
  const builtinPath = options.builtinPath || BUILTIN_CATALOG_PATH;
  const builtin = readCatalogFile(builtinPath, 'built-in account type catalog');
  let merged = { ...builtin };
  const overlayPath = String(options.overlayPath ?? '').trim();
  if (overlayPath) {
    const overlay = readCatalogFile(overlayPath, 'account type catalog overlay');
    merged = { ...merged, ...overlay };
  }
  return {
    schemaVersion: 1,
    accountTypes: Object.fromEntries(
      Object.entries(merged).map(([name, roles]) => [name, [...roles]]),
    ),
  };
}

/**
 * Resolve the role codes for one account type.
 * @param {{ accountTypes: Record<string, string[]> }} catalog
 * @param {string} accountType
 * @returns {string[]}
 */
export function resolveAccountTypeRoles(catalog, accountType) {
  const name = String(accountType ?? '').trim();
  if (!name) {
    throw new AccountTypeCatalogError('An account type is required.', {
      code: 'IAM_ACCOUNT_TYPE_REQUIRED',
    });
  }
  const retired = RETIRED_ACCOUNT_TYPES.get(name);
  if (retired) {
    throw new AccountTypeCatalogError(retired, { code: 'IAM_ACCOUNT_TYPE_RETIRED' });
  }
  const roles = catalog.accountTypes?.[name];
  if (!roles) {
    const known = Object.keys(catalog.accountTypes ?? {}).sort().join(', ');
    throw new AccountTypeCatalogError(
      `Unknown account type "${name}" (known: ${known}).`,
      { code: 'IAM_ACCOUNT_TYPE_UNKNOWN' },
    );
  }
  return [...roles];
}

export function isValidRoleCode(roleCode) {
  return ROLE_CODE_PATTERN.test(String(roleCode ?? '').trim());
}

export { BUILTIN_CATALOG_PATH };
