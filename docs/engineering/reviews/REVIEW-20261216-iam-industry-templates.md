# REVIEW-20261216 IAM 行业部门与角色初始化模板

## 背景

组织与成员页已在前端硬编码 19 个部门模板；角色管理没有行业级初始化能力。本次把两类模板统一收归
`backend-api` 维护，持久化在 IAM 数据库，并给平台后台提供模板维护页。

## 数据模型（迁移 `0078_iam_industry_directory_role_templates`）

| 表 | 用途 |
| --- | --- |
| `iam_industry` | 行业目录（code / 中英文名 / 排序）。15 个行业：通用、互联网、制造、零售、医疗、专业服务、金融、教育、建筑地产、物流、酒店文旅、文化传媒、能源环保、农业、科研。 |
| `iam_department_template` | 部门模板头（code、行业、中英文名/说明、状态、排序、版本、内置标记）。 |
| `iam_department_template_node` | 部门模板的规范化有序树（`template_id`、`parent_id`、`name`/`name_en`、`sort_order`，模板删除级联）。 |
| `iam_role_template` | 角色模板头（同上字段）。 |
| `iam_role_template_item` | 角色规划项：`role_code`、中英文名/说明、`permission_patterns`（JSONB 数组，如 `commerce.*`、`iam.users.read`）。 |

设计要点：

- 模板属于**平台目录内容**（与 `iam_permission_resource` 同类）：不带 tenant/org 归属；任意已认证租户可读，
  写操作统一要求 `ensure_platform_catalog_access`（默认平台租户）。
- `permission_patterns` 保存通配模式而不是权限 id；应用角色模板时才按**当前**权限目录展开，未来模块新增的
  能力会被已有模式自动覆盖，不需要改模板。
- 内置模板种子写在同一迁移中（`ON CONFLICT DO NOTHING`），种子源为
  `tools/generators/iam-industry-template-catalog.mjs`：15 个行业、19 个部门模板（250 个节点）、19 个角色模板
  （187 个角色项，62 个角色定义）。可在后续版本用同一脚本生成增量种子迁移。
- 迁移已通过 `tools/fold-migration-into-baseline.mjs` 折叠进基线，并登记到
  `tests/static/governance/iam-database-init-standard.test.mjs` 的 `FOLDED_BLOCK_ORDER`；数据库契约已由
  `db:materialize:contract` 重新生成（95 张表）。

## API（backend-api，tag `iam`）

| operationId | 方法与路径 | 权限映射 |
| --- | --- | --- |
| `departmentTemplates.list` | `GET /backend/v3/api/iam/department_templates` | `iam.departments.read` |
| `departmentTemplates.create` | `POST …/department_templates` | `iam.departments.create` |
| `departmentTemplates.retrieve` | `GET …/department_templates/{templateId}` | `iam.departments.read` |
| `departmentTemplates.update` | `PATCH …/department_templates/{templateId}` | `iam.departments.update` |
| `departmentTemplates.delete` | `DELETE …/department_templates/{templateId}` | `iam.departments.delete` |
| `roleTemplates.list` | `GET …/role_templates` | `iam.roles.read` |
| `roleTemplates.create` | `POST …/role_templates` | `iam.roles.create` |
| `roleTemplates.retrieve` | `GET …/role_templates/{templateId}` | `iam.roles.read` |
| `roleTemplates.update` | `PATCH …/role_templates/{templateId}` | `iam.roles.update` |
| `roleTemplates.delete` | `DELETE …/role_templates/{templateId}` | `iam.roles.delete` |
| `roleTemplates.apply` | `POST …/role_templates/{templateId}/apply` | `iam.roles.create` |

实现位置：`crates/sdkwork-routes-iam-backend-api/src/template_catalog.rs`。清单路由、OpenAPI、
`operation_permissions.rs`、`tools/generators/iam-backend-operation-permissions.mjs` 已同步；SDK 已经
canonical generator 重新生成（`iam-backend-sdk` 新增 `iam.departmentTemplates` / `iam.roleTemplates` 命名空间）。

### 维护校验

- 模板 code：`^[a-z][a-z0-9-]{1,63}$`；角色项 `roleCode`：`^[a-z][a-z0-9_]{1,63}$`。
- 部门模板必须恰好一个根节点、深度 ≤ 8、节点 ≤ 300；角色模板至少一项、最多 100 项，权限模式至少一个且
  仅允许字母数字与 `. _ * -`。
- 内置模板可编辑/停用，但不可删除（删除返回 409，提示改为停用），避免平台失去种子回退能力。
- 维护写操作记录后端审计（`iam_department_template.*` / `iam_role_template.*`）。

### 应用角色模板（server-side）

`POST …/role_templates/{templateId}/apply`：

1. 目标组织解析与 `roles.create` 一致：组织会话强制写本组织；租户会话可用 body `organizationId` 指定组织，
   否则落到租户级 `organization_id='0'`；跨组织返回 403；组织不存在/停用返回 400。
2. 读取启用模板与角色项；按 `iam_permission` 当前 active 目录用 `expand_permission_patterns` 展开模式。
3. 单事务内按 `role_code` 幂等创建或复用角色：新建时写 `iam_role`、`zh-CN`/`en-US` 两行
   `iam_role_translation`，再 `INSERT … ON CONFLICT DO NOTHING` 写入 `iam_role_permission`（复用角色也会补齐缺失授权）。
4. 写入审计并一次性返回 `created` / `existing` / `permissionGrants`。唯一约束冲突映射为 409
   `iam_role_template_apply_conflict`，整个事务回滚。

部门模板由组织控制台读取后，仍逐节点调用 `departments.create`（保持既有的进度与逐节点错误体验），
模板内容不再打包进前端。

## 前端

- **企业端 `enterprise-admin`**：
  - `enterpriseAdminOrganizationService` 增加 `departmentTemplates.list` 端口方法；组织与成员页的部门模板库
    改为打开时从后端加载（loading / empty / error+retry），`data/departmentTemplates.ts` 只剩纯树工具与类型，
    `DEPARTMENT_TEMPLATES` 常量已移除。
  - `EnterpriseAdminIamService` 增加 `listRoleTemplates()` / `applyRoleTemplate()`；角色管理页新增「初始化角色」
    入口与 `RoleTemplatesDialog`（行业筛选、搜索、模板卡片、角色+权限模式预览、应用结果摘要）。应用成功后
    刷新角色列表。服务层解析与校验在服务内完成；页面文案 en-US / zh-CN 同步。
- **`sdkwork-iam` 平台后台**：`@sdkwork/iam-pc-admin-permission` 新增
  `SdkworkIamTemplateCatalogWorkspace`（部门/角色两个标签页，列表、创建/编辑抽屉、JSON 结构编辑与后端校验、
  删除确认；内置模板只读删除）。`@sdkwork/iam-service` 与 `@sdkwork/iam-sdk-ports` 增加
  `departmentTemplates.*` / `roleTemplates.*` 门面与端口（都落在 `service.iam.*` 下）。
- **`sdkwork-cloudrouter`**：IAM 管理区新增菜单/路由 `/admin/iam/templates`（`iam/roles.read` 权限提示），
  `CloudRouterIamTemplateCatalogAdmin` 懒加载 workspace，中英文菜单键补齐。

## 验证

- `cargo check -p sdkwork-routes-iam-backend-api` 通过。
- `cargo test -p sdkwork-routes-iam-backend-api --test iam_backend_route_standard`：18/18 通过。
- `node tools/generators/materialize-iam-v3-openapi-boundaries.mjs`：backend 274 个操作；`sdk:generate:backend` 重新生成成功。
- `pnpm --filter @sdkwork/iam-pc-admin-permission typecheck` 通过。
- `sdkwork-iam-pc-common` 包（sdkwork-iam-sdk-ports、sdkwork-iam-service）类型经 admin 包 typecheck 覆盖。
- `enterprise-admin`: admin-iam / shell / core 包 typecheck own=0（app 级 own 仅剩并行线
  `admin-app-center`、`admin-payment-config` 测试文件的既有错误）。
- `enterprise-admin` 定向 vitest：`organizationMembersPage.ui.test.tsx`、`rolesMenuPreview.ui.test.tsx` 通过；
  `rolesWorkspace.ui.test.tsx` 55/57 通过，2 个失败为既有 toast `role="alert"` 断言冲突（本次未触碰 toast）。
- `sdkwork-cloudrouter`：`@sdkwork/cloudrouter-pc-admin-iam` typecheck 仅剩 16 个来自兄弟仓库的 React 类型冲突；
  PC app typecheck 的 25 个错误全部位于未改动的并行线包，我们改动的
  `cloudRouterAdminHostMount.tsx` / `iamAdminContribution.ts` / `admin-iam/src/index.tsx` 无错误。

## 已知既有问题（与本次无关）

- `tests/static/governance/iam-database-init-standard.test.mjs` 的 locale 种子 checksum 断言失败：工作区中
  `database/seeds/...` 的 0077 双语角色种子改动未同步 `seed.manifest.json` 的 checksum。
- 上述 enterprise-admin 2 个 toast `role="alert"` 断言与 cloudrouter 兄弟仓库 React 类型冲突。
