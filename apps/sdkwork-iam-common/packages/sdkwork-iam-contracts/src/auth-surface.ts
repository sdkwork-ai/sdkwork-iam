/**
 * Surface-level policy projection.
 *
 * Kept as a public subpath so browser, mini-program, and host runtimes can
 * import the pure policy kernel without loading the full IAM contracts index.
 */
export * from "./auth-account-scope.ts";
