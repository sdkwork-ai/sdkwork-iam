import { useCallback, useEffect, useMemo, useState } from "react";
import { Button, ConfirmDialog, Drawer, DrawerBody, DrawerContent, DrawerDescription, DrawerFooter, DrawerHeader, DrawerTitle, Input, StatusBadge, StatusNotice } from "@sdkwork/ui-pc-react";

import type { SdkworkIamService } from "@sdkwork/iam-service";

/** Department template node as served by the IAM backend catalog. */
export interface IamDepartmentTemplateNode {
  readonly id?: string;
  readonly name: string;
  readonly nameEn?: string;
  readonly sortOrder?: number;
  readonly children?: readonly IamDepartmentTemplateNode[];
}

export interface IamDepartmentTemplate {
  readonly id: string;
  readonly code: string;
  readonly industryCode: string;
  readonly industryName: string;
  readonly industryNameEn?: string;
  readonly name: string;
  readonly nameEn?: string;
  readonly description?: string;
  readonly descriptionEn?: string;
  readonly status: string;
  readonly sortOrder: number;
  readonly builtIn: boolean;
  readonly root: IamDepartmentTemplateNode | null;
}

export interface IamRoleTemplateItem {
  readonly roleCode: string;
  readonly name: string;
  readonly nameEn?: string;
  readonly description?: string;
  readonly descriptionEn?: string;
  readonly sortOrder?: number;
  readonly permissionPatterns: readonly string[];
}

export interface IamRoleTemplate {
  readonly id: string;
  readonly code: string;
  readonly industryCode: string;
  readonly industryName: string;
  readonly industryNameEn?: string;
  readonly name: string;
  readonly nameEn?: string;
  readonly description?: string;
  readonly descriptionEn?: string;
  readonly status: string;
  readonly sortOrder: number;
  readonly builtIn: boolean;
  readonly items: readonly IamRoleTemplateItem[];
}

export interface SdkworkIamTemplateCatalogWorkspaceProps {
  readonly service: SdkworkIamService;
  readonly locale?: string;
}

type TemplateKind = "department" | "role";

type EditorState =
  | { readonly kind: TemplateKind; readonly mode: "create" }
  | { readonly kind: TemplateKind; readonly mode: "edit"; readonly id: string }
  | null;

const copy = {
  "en-US": {
    title: "Initialization templates",
    description: "Maintain the platform catalog of industry department and role initialization templates. Templates are persisted in the IAM database and applied by organization consoles.",
    departmentTab: "Department templates",
    roleTab: "Role templates",
    createDepartment: "New department template",
    createRole: "New role template",
    action: "Actions",
    edit: "Edit",
    delete: "Delete",
    builtIn: "Built-in",
    name: "Name",
    code: "Code",
    industry: "Industry",
    content: "Content",
    status: "Status",
    roleCount: "{count} roles",
    nodeCount: "{count} departments",
    empty: "No templates in this catalog yet.",
    loading: "Loading templates…",
    loadFailed: "Templates could not be loaded.",
    retry: "Retry",
    save: "Save",
    saving: "Saving…",
    cancel: "Cancel",
    createTitle: "Create department template",
    createTitleRole: "Create role template",
    editTitle: "Edit department template",
    editTitleRole: "Edit role template",
    editorDescription: "The structure content is JSON validated by the IAM backend. Department root nodes accept name, nameEn and children; role items accept roleCode, name, nameEn, description, descriptionEn, sortOrder and permissionPatterns.",
    codeHint: "Lowercase letters, digits, and hyphens (2-64 characters). The code cannot be changed after creation.",
    industryCode: "Industry code",
    industryCodeHint: "For example: internet, finance, healthcare, education.",
    nameHint: "Display name in the canonical language.",
    nameEn: "English name",
    descriptionField: "Description",
    descriptionEn: "English description",
    sortOrder: "Sort order",
    definition: "Structure (JSON)",
    definitionDepartment: "Root node JSON",
    definitionRole: "Role items JSON",
    validationJson: "The structure is not valid JSON.",
    validationRequired: "Code, industry code, and name are required.",
    validationRoot: "A department template needs a root node object with a name.",
    validationItems: "A role template needs a non-empty array of role items.",
    created: "Template created",
    updated: "Template updated",
    deleted: "Template deleted",
    deleteTitle: "Delete template",
    deleteDescription: "Delete template “{name}”? Existing roles or departments created from it stay untouched.",
    deleteBuiltIn: "Built-in templates cannot be deleted; disable the template instead.",
    operationFailed: "Operation failed",
    loadMore: "Templates are listed by catalog order.",
  },
  "zh-CN": {
    title: "初始化模板",
    description: "维护行业部门与角色初始化模板的平台目录。模板保存在 IAM 数据库中，由组织控制台选择并应用。",
    departmentTab: "部门模板",
    roleTab: "角色模板",
    createDepartment: "新建部门模板",
    createRole: "新建角色模板",
    action: "操作",
    edit: "编辑",
    delete: "删除",
    builtIn: "内置",
    name: "名称",
    code: "编码",
    industry: "行业",
    content: "内容",
    status: "状态",
    roleCount: "{count} 个角色",
    nodeCount: "{count} 个部门",
    empty: "该目录暂无模板。",
    loading: "正在加载模板…",
    loadFailed: "模板加载失败。",
    retry: "重试",
    save: "保存",
    saving: "保存中…",
    cancel: "取消",
    createTitle: "新建部门模板",
    createTitleRole: "新建角色模板",
    editTitle: "编辑部门模板",
    editTitleRole: "编辑角色模板",
    editorDescription: "结构内容为 JSON，由 IAM 后端校验。部门根节点支持 name、nameEn 与 children；角色项支持 roleCode、name、nameEn、description、descriptionEn、sortOrder 与 permissionPatterns。",
    codeHint: "小写字母、数字与连字符（2-64 个字符），创建后不可修改。",
    industryCode: "行业编码",
    industryCodeHint: "例如：internet、finance、healthcare、education。",
    nameHint: "默认语言的展示名称。",
    nameEn: "英文名称",
    descriptionField: "说明",
    descriptionEn: "英文说明",
    sortOrder: "排序值",
    definition: "结构（JSON）",
    definitionDepartment: "根节点 JSON",
    definitionRole: "角色项 JSON",
    validationJson: "结构不是有效的 JSON。",
    validationRequired: "编码、行业编码与名称为必填项。",
    validationRoot: "部门模板需要一个包含 name 的根节点对象。",
    validationItems: "角色模板需要一个非空的角色项数组。",
    created: "模板已创建",
    updated: "模板已更新",
    deleted: "模板已删除",
    deleteTitle: "删除模板",
    deleteDescription: "确定删除模板“{name}”吗？由它创建的角色或部门不会受影响。",
    deleteBuiltIn: "内置模板不可删除，可将其停用。",
    operationFailed: "操作失败",
    loadMore: "模板按目录顺序列出。",
  },
} as const;

type Copy = (typeof copy)["en-US"] | (typeof copy)["zh-CN"];

function resolveCopy(locale: string): Copy {
  return locale === "zh-CN" ? copy["zh-CN"] : copy["en-US"];
}

function formatMessage(template: string, values: Readonly<Record<string, string | number>>): string {
  return Object.entries(values).reduce(
    (text, [key, value]) => text.replaceAll(`{${key}}`, String(value)),
    template,
  );
}

function asRecord(value: unknown): Readonly<Record<string, unknown>> | undefined {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? (value as Readonly<Record<string, unknown>>)
    : undefined;
}

function text(value: unknown): string | undefined {
  return typeof value === "string" ? value : undefined;
}

function numberOf(value: unknown, fallback = 0): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function booleanOf(value: unknown): boolean {
  return value === true;
}

function parseNodes(value: unknown): readonly IamDepartmentTemplateNode[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((entry) => {
    const record = asRecord(entry);
    if (!record) return [];
    const name = text(record.name);
    if (!name) return [];
    return [{
      ...(text(record.id) ? { id: text(record.id) } : {}),
      name,
      ...(text(record.nameEn) ? { nameEn: text(record.nameEn) } : {}),
      ...(typeof record.sortOrder === "number" ? { sortOrder: record.sortOrder } : {}),
      children: parseNodes(record.children),
    }];
  });
}

function parseDepartmentTemplate(value: unknown): IamDepartmentTemplate | undefined {
  const record = asRecord(value);
  if (!record) return undefined;
  const id = text(record.id);
  const code = text(record.code);
  if (!id || !code) return undefined;
  const rootRecord = asRecord(record.root);
  return {
    id,
    code,
    industryCode: text(record.industryCode) ?? "",
    industryName: text(record.industryName) ?? "",
    ...(text(record.industryNameEn) ? { industryNameEn: text(record.industryNameEn) } : {}),
    name: text(record.name) ?? code,
    ...(text(record.nameEn) ? { nameEn: text(record.nameEn) } : {}),
    ...(text(record.description) ? { description: text(record.description) } : {}),
    ...(text(record.descriptionEn) ? { descriptionEn: text(record.descriptionEn) } : {}),
    status: text(record.status) ?? "active",
    sortOrder: numberOf(record.sortOrder),
    builtIn: booleanOf(record.builtIn),
    root: rootRecord ? (parseNodes([rootRecord])[0] ?? null) : null,
  };
}

function parseRoleItems(value: unknown): readonly IamRoleTemplateItem[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((entry) => {
    const record = asRecord(entry);
    if (!record) return [];
    const roleCode = text(record.roleCode);
    const name = text(record.name);
    if (!roleCode || !name) return [];
    return [{
      roleCode,
      name,
      ...(text(record.nameEn) ? { nameEn: text(record.nameEn) } : {}),
      ...(text(record.description) ? { description: text(record.description) } : {}),
      ...(text(record.descriptionEn) ? { descriptionEn: text(record.descriptionEn) } : {}),
      ...(typeof record.sortOrder === "number" ? { sortOrder: record.sortOrder } : {}),
      permissionPatterns: Array.isArray(record.permissionPatterns)
        ? record.permissionPatterns.filter((pattern): pattern is string => typeof pattern === "string")
        : [],
    }];
  });
}

function parseRoleTemplate(value: unknown): IamRoleTemplate | undefined {
  const record = asRecord(value);
  if (!record) return undefined;
  const id = text(record.id);
  const code = text(record.code);
  if (!id || !code) return undefined;
  return {
    id,
    code,
    industryCode: text(record.industryCode) ?? "",
    industryName: text(record.industryName) ?? "",
    ...(text(record.industryNameEn) ? { industryNameEn: text(record.industryNameEn) } : {}),
    name: text(record.name) ?? code,
    ...(text(record.nameEn) ? { nameEn: text(record.nameEn) } : {}),
    ...(text(record.description) ? { description: text(record.description) } : {}),
    ...(text(record.descriptionEn) ? { descriptionEn: text(record.descriptionEn) } : {}),
    status: text(record.status) ?? "active",
    sortOrder: numberOf(record.sortOrder),
    builtIn: booleanOf(record.builtIn),
    items: parseRoleItems(record.items),
  };
}

function parsePageItems(payload: unknown): readonly unknown[] {
  const record = asRecord(payload);
  return record && Array.isArray(record.items) ? record.items : [];
}

function errorMessage(reason: unknown): string | undefined {
  const record = asRecord(reason);
  if (!record) return typeof reason === "string" ? reason : undefined;
  return text(record.message) ?? text(record.detail) ?? text(record.title);
}

const cellClass = "px-3 py-2 text-left align-top text-sm";
const headCellClass = "px-3 py-2 text-left text-xs font-medium uppercase tracking-wide text-[var(--sdk-color-text-muted)]";
const inputClass = "w-full rounded-[0.5rem] border border-[var(--sdk-color-border-default)] bg-transparent px-3 py-2 text-sm";

interface EditorDraft {
  readonly code: string;
  readonly industryCode: string;
  readonly name: string;
  readonly nameEn: string;
  readonly description: string;
  readonly descriptionEn: string;
  readonly sortOrder: string;
  readonly status: string;
  readonly definition: string;
}

/**
 * Platform maintenance console for the IAM industry initialization template
 * catalog. Department and role templates are stored by the backend; this page
 * only edits and validates their JSON structure before sending it.
 */
export function SdkworkIamTemplateCatalogWorkspace({ service, locale = "en-US" }: SdkworkIamTemplateCatalogWorkspaceProps) {
  const c = resolveCopy(locale);
  const [tab, setTab] = useState<TemplateKind>("department");
  const [departmentTemplates, setDepartmentTemplates] = useState<readonly IamDepartmentTemplate[] | null>(null);
  const [roleTemplates, setRoleTemplates] = useState<readonly IamRoleTemplate[] | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadFailed, setLoadFailed] = useState(false);
  const [error, setError] = useState<string | undefined>();
  const [notice, setNotice] = useState<string | undefined>();
  const [busy, setBusy] = useState(false);
  const [editor, setEditor] = useState<EditorState>(null);
  const [draft, setDraft] = useState<EditorDraft | null>(null);
  const [formError, setFormError] = useState<string | undefined>();
  const [deleteTarget, setDeleteTarget] = useState<{ readonly kind: TemplateKind; readonly id: string; readonly name: string } | null>(null);

  const refresh = useCallback(async (): Promise<void> => {
    setLoading(true);
    setLoadFailed(false);
    try {
      const [departmentPayload, rolePayload] = await Promise.all([
        service.iam.departmentTemplates.list({ page: 1, pageSize: 200 }),
        service.iam.roleTemplates.list({ page: 1, pageSize: 200 }),
      ]);
      setDepartmentTemplates(parsePageItems(departmentPayload).map(parseDepartmentTemplate).filter((item): item is IamDepartmentTemplate => item !== undefined));
      setRoleTemplates(parsePageItems(rolePayload).map(parseRoleTemplate).filter((item): item is IamRoleTemplate => item !== undefined));
    } catch {
      setLoadFailed(true);
    } finally {
      setLoading(false);
    }
  }, [service]);

  useEffect(() => { void refresh(); }, [refresh]);

  const openCreate = (): void => {
    setError(undefined);
    setNotice(undefined);
    setFormError(undefined);
    setEditor({ kind: tab, mode: "create" });
    setDraft({
      code: "",
      industryCode: "",
      name: "",
      nameEn: "",
      description: "",
      descriptionEn: "",
      sortOrder: "10",
      status: "active",
      definition: tab === "department"
        ? JSON.stringify({ name: "公司总部", nameEn: "Head Office", children: [] }, null, 2)
        : JSON.stringify([{ roleCode: "general_manager", name: "总经理", nameEn: "General Manager", permissionPatterns: ["iam:self"] }], null, 2),
    });
  };

  const openEditDepartment = (template: IamDepartmentTemplate): void => {
    setError(undefined);
    setNotice(undefined);
    setFormError(undefined);
    setEditor({ kind: "department", mode: "edit", id: template.id });
    setDraft({
      code: template.code,
      industryCode: template.industryCode,
      name: template.name,
      nameEn: template.nameEn ?? "",
      description: template.description ?? "",
      descriptionEn: template.descriptionEn ?? "",
      sortOrder: String(template.sortOrder),
      status: template.status,
      definition: JSON.stringify(template.root ?? {}, null, 2),
    });
  };

  const openEditRole = (template: IamRoleTemplate): void => {
    setError(undefined);
    setNotice(undefined);
    setFormError(undefined);
    setEditor({ kind: "role", mode: "edit", id: template.id });
    setDraft({
      code: template.code,
      industryCode: template.industryCode,
      name: template.name,
      nameEn: template.nameEn ?? "",
      description: template.description ?? "",
      descriptionEn: template.descriptionEn ?? "",
      sortOrder: String(template.sortOrder),
      status: template.status,
      definition: JSON.stringify(template.items, null, 2),
    });
  };

  const closeEditor = (): void => {
    if (busy) return;
    setEditor(null);
    setDraft(null);
    setFormError(undefined);
  };

  const save = async (): Promise<void> => {
    if (!editor || !draft || busy) return;
    setFormError(undefined);
    if (draft.code.trim().length === 0 || draft.industryCode.trim().length === 0 || draft.name.trim().length === 0) {
      setFormError(c.validationRequired);
      return;
    }
    let definition: unknown;
    try {
      definition = JSON.parse(draft.definition);
    } catch {
      setFormError(c.validationJson);
      return;
    }
    const common = {
      industryCode: draft.industryCode.trim(),
      name: draft.name.trim(),
      ...(draft.nameEn.trim().length > 0 ? { nameEn: draft.nameEn.trim() } : {}),
      ...(draft.description.trim().length > 0 ? { description: draft.description.trim() } : {}),
      ...(draft.descriptionEn.trim().length > 0 ? { descriptionEn: draft.descriptionEn.trim() } : {}),
      sortOrder: Number(draft.sortOrder) || 0,
      status: draft.status === "disabled" ? "disabled" : "active",
    };
    setBusy(true);
    try {
      if (editor.kind === "department") {
        const root = asRecord(definition);
        if (!root || typeof root.name !== "string" || root.name.trim().length === 0) {
          setFormError(c.validationRoot);
          return;
        }
        if (editor.mode === "create") {
          await service.iam.departmentTemplates.create({ ...common, code: draft.code.trim(), root: definition });
        } else {
          await service.iam.departmentTemplates.update(editor.id, { ...common, root: definition });
        }
      } else {
        if (!Array.isArray(definition) || definition.length === 0) {
          setFormError(c.validationItems);
          return;
        }
        if (editor.mode === "create") {
          await service.iam.roleTemplates.create({ ...common, code: draft.code.trim(), items: definition });
        } else {
          await service.iam.roleTemplates.update(editor.id, { ...common, items: definition });
        }
      }
      setEditor(null);
      setDraft(null);
      setNotice(editor.mode === "create" ? c.created : c.updated);
      await refresh();
    } catch (reason) {
      setError(errorMessage(reason) ?? c.operationFailed);
      setFormError(errorMessage(reason) ?? c.operationFailed);
    } finally {
      setBusy(false);
    }
  };

  const confirmDelete = async (): Promise<void> => {
    if (deleteTarget === null || busy) return;
    setBusy(true);
    try {
      if (deleteTarget.kind === "department") await service.iam.departmentTemplates.delete(deleteTarget.id);
      else await service.iam.roleTemplates.delete(deleteTarget.id);
      setDeleteTarget(null);
      setNotice(c.deleted);
      await refresh();
    } catch (reason) {
      setDeleteTarget(null);
      setError(errorMessage(reason) ?? c.operationFailed);
    } finally {
      setBusy(false);
    }
  };

  const industryLabel = (template: { readonly industryName: string; readonly industryNameEn?: string }): string =>
    locale === "zh-CN" ? template.industryName : template.industryNameEn || template.industryName;

  const departmentList = departmentTemplates ?? [];
  const roleList = roleTemplates ?? [];
  const rows = useMemo(
    () => (tab === "department" ? departmentList : roleList),
    [tab, departmentList, roleList],
  );

  return (
    <div className="space-y-4 p-4">
      <header className="space-y-1">
        <h2 className="text-lg font-semibold">{c.title}</h2>
        <p className="text-sm text-[var(--sdk-color-text-muted)]">{c.description}</p>
      </header>

      {error ? <StatusNotice tone="danger">{error}</StatusNotice> : null}
      {notice ? <StatusNotice tone="success">{notice}</StatusNotice> : null}

      <div className="flex flex-wrap items-center justify-between gap-2">
        <div role="tablist" className="flex items-center gap-1 rounded-[0.75rem] border border-[var(--sdk-color-border-default)] p-1">
          <Button role="tab" aria-selected={tab === "department"} variant={tab === "department" ? "primary" : "ghost"} size="sm" onClick={() => setTab("department")}>{c.departmentTab}</Button>
          <Button role="tab" aria-selected={tab === "role"} variant={tab === "role" ? "primary" : "ghost"} size="sm" onClick={() => setTab("role")}>{c.roleTab}</Button>
        </div>
        <Button variant="primary" onClick={openCreate}>{tab === "department" ? c.createDepartment : c.createRole}</Button>
      </div>

      {loading ? (
        <div className="py-10 text-center text-sm text-[var(--sdk-color-text-muted)]" role="status">{c.loading}</div>
      ) : loadFailed ? (
        <StatusNotice tone="danger">
          <span>{c.loadFailed}</span>{" "}
          <Button size="sm" variant="ghost" onClick={() => void refresh()}>{c.retry}</Button>
        </StatusNotice>
      ) : rows.length === 0 ? (
        <div className="py-10 text-center text-sm text-[var(--sdk-color-text-muted)]">{c.empty}</div>
      ) : tab === "department" ? (
        <table className="w-full border-collapse">
          <thead>
            <tr className="border-b border-[var(--sdk-color-border-default)]">
              <th className={headCellClass}>{c.name}</th>
              <th className={headCellClass}>{c.code}</th>
              <th className={headCellClass}>{c.industry}</th>
              <th className={headCellClass}>{c.content}</th>
              <th className={headCellClass}>{c.status}</th>
              <th className={headCellClass}>{c.action}</th>
            </tr>
          </thead>
          <tbody>
            {departmentList.map((template) => (
              <tr key={template.id} className="border-b border-[var(--sdk-color-border-default)]">
                <td className={cellClass}>
                  <div className="font-medium">{template.name}</div>
                  {template.nameEn ? <div className="text-xs text-[var(--sdk-color-text-muted)]">{template.nameEn}</div> : null}
                  {template.builtIn ? <StatusBadge label={c.builtIn} status="active" /> : null}
                </td>
                <td className={cellClass}><code>{template.code}</code></td>
                <td className={cellClass}>{industryLabel(template)}</td>
                <td className={cellClass}>{formatMessage(c.nodeCount, { count: template.root ? countNodes(template.root) : 0 })}</td>
                <td className={cellClass}><StatusBadge label={template.status} status={template.status === "active" ? "active" : "disabled"} /></td>
                <td className={cellClass}>
                  <div className="flex flex-wrap gap-1">
                    <Button size="sm" variant="ghost" onClick={() => openEditDepartment(template)}>{c.edit}</Button>
                    {!template.builtIn ? (
                      <Button size="sm" variant="ghost" onClick={() => setDeleteTarget({ kind: "department", id: template.id, name: template.name })}>{c.delete}</Button>
                    ) : null}
                  </div>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        <table className="w-full border-collapse">
          <thead>
            <tr className="border-b border-[var(--sdk-color-border-default)]">
              <th className={headCellClass}>{c.name}</th>
              <th className={headCellClass}>{c.code}</th>
              <th className={headCellClass}>{c.industry}</th>
              <th className={headCellClass}>{c.content}</th>
              <th className={headCellClass}>{c.status}</th>
              <th className={headCellClass}>{c.action}</th>
            </tr>
          </thead>
          <tbody>
            {roleList.map((template) => (
              <tr key={template.id} className="border-b border-[var(--sdk-color-border-default)]">
                <td className={cellClass}>
                  <div className="font-medium">{template.name}</div>
                  {template.nameEn ? <div className="text-xs text-[var(--sdk-color-text-muted)]">{template.nameEn}</div> : null}
                  {template.builtIn ? <StatusBadge label={c.builtIn} status="active" /> : null}
                </td>
                <td className={cellClass}><code>{template.code}</code></td>
                <td className={cellClass}>{industryLabel(template)}</td>
                <td className={cellClass}>{formatMessage(c.roleCount, { count: template.items.length })}</td>
                <td className={cellClass}><StatusBadge label={template.status} status={template.status === "active" ? "active" : "disabled"} /></td>
                <td className={cellClass}>
                  <div className="flex flex-wrap gap-1">
                    <Button size="sm" variant="ghost" onClick={() => openEditRole(template)}>{c.edit}</Button>
                    {!template.builtIn ? (
                      <Button size="sm" variant="ghost" onClick={() => setDeleteTarget({ kind: "role", id: template.id, name: template.name })}>{c.delete}</Button>
                    ) : null}
                  </div>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}

      <Drawer open={editor !== null} onOpenChange={(open) => { if (!open) closeEditor(); }}>
        <DrawerContent size="xl">
          <DrawerHeader>
            <DrawerTitle>
              {editor?.kind === "department"
                ? (editor.mode === "create" ? c.createTitle : c.editTitle)
                : (editor?.mode === "create" ? c.createTitleRole : c.editTitleRole)}
            </DrawerTitle>
            <DrawerDescription>{c.editorDescription}</DrawerDescription>
          </DrawerHeader>
          {draft ? (
            <DrawerBody className="space-y-4">
              {formError ? <StatusNotice tone="danger">{formError}</StatusNotice> : null}
              <label className="block space-y-1">
                <span className="text-sm font-medium">{c.code}</span>
                <Input
                  value={draft.code}
                  disabled={editor?.mode === "edit"}
                  onChange={(event) => setDraft({ ...draft, code: event.target.value })}
                />
                <span className="block text-xs text-[var(--sdk-color-text-muted)]">{c.codeHint}</span>
              </label>
              <label className="block space-y-1">
                <span className="text-sm font-medium">{c.industryCode}</span>
                <Input value={draft.industryCode} onChange={(event) => setDraft({ ...draft, industryCode: event.target.value })} />
                <span className="block text-xs text-[var(--sdk-color-text-muted)]">{c.industryCodeHint}</span>
              </label>
              <label className="block space-y-1">
                <span className="text-sm font-medium">{c.name}</span>
                <Input value={draft.name} onChange={(event) => setDraft({ ...draft, name: event.target.value })} />
                <span className="block text-xs text-[var(--sdk-color-text-muted)]">{c.nameHint}</span>
              </label>
              <label className="block space-y-1">
                <span className="text-sm font-medium">{c.nameEn}</span>
                <Input value={draft.nameEn} onChange={(event) => setDraft({ ...draft, nameEn: event.target.value })} />
              </label>
              <label className="block space-y-1">
                <span className="text-sm font-medium">{c.descriptionField}</span>
                <Input value={draft.description} onChange={(event) => setDraft({ ...draft, description: event.target.value })} />
              </label>
              <label className="block space-y-1">
                <span className="text-sm font-medium">{c.descriptionEn}</span>
                <Input value={draft.descriptionEn} onChange={(event) => setDraft({ ...draft, descriptionEn: event.target.value })} />
              </label>
              <div className="flex flex-wrap gap-4">
                <label className="block w-32 space-y-1">
                  <span className="text-sm font-medium">{c.sortOrder}</span>
                  <Input value={draft.sortOrder} onChange={(event) => setDraft({ ...draft, sortOrder: event.target.value })} />
                </label>
                <label className="block w-40 space-y-1">
                  <span className="text-sm font-medium">{c.status}</span>
                  <select
                    className={inputClass}
                    value={draft.status}
                    onChange={(event) => setDraft({ ...draft, status: event.target.value })}
                  >
                    <option value="active">active</option>
                    <option value="disabled">disabled</option>
                  </select>
                </label>
              </div>
              <label className="block space-y-1">
                <span className="text-sm font-medium">{c.definition} · {editor?.kind === "department" ? c.definitionDepartment : c.definitionRole}</span>
                <textarea
                  className={`${inputClass} min-h-[18rem] font-mono text-xs`}
                  value={draft.definition}
                  spellCheck={false}
                  onChange={(event) => setDraft({ ...draft, definition: event.target.value })}
                />
              </label>
            </DrawerBody>
          ) : null}
          <DrawerFooter>
            <Button variant="ghost" onClick={closeEditor} disabled={busy}>{c.cancel}</Button>
            <Button variant="primary" onClick={() => void save()} disabled={busy}>{busy ? c.saving : c.save}</Button>
          </DrawerFooter>
        </DrawerContent>
      </Drawer>

      <ConfirmDialog
        closeOnConfirm={false}
        confirmLabel={c.delete}
        confirmLoading={busy}
        description={deleteTarget ? formatMessage(c.deleteDescription, { name: deleteTarget.name }) : undefined}
        onConfirm={() => void confirmDelete()}
        onOpenChange={(open) => { if (!open && !busy) setDeleteTarget(null); }}
        open={deleteTarget !== null}
        title={c.deleteTitle}
        tone="danger"
      />
    </div>
  );
}

function countNodes(node: IamDepartmentTemplateNode): number {
  return 1 + (node.children ?? []).reduce((sum, child) => sum + countNodes(child), 0);
}
