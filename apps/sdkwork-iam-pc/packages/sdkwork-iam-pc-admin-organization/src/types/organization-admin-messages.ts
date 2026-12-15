export interface SdkworkIamOrganizationAdminMessages {
  common: {
    cancel: string;
    /** Dismiss label for read-mostly panels such as the member drawer. */
    close: string;
    create: string;
    edit: string;
    operationError: string;
    save: string;
  };
  departments: {
    create: string;
    delete: string;
    deleteDescriptionTemplate: string;
    deleteTitle: string;
    emptyDescription: string;
    emptyTitle: string;
    statuses: { active: string; disabled: string; unknown: string };
    table: { actions: string; code: string; department: string; parent: string; status: string };
    titleTemplate: string;
  };
  drawers: {
    department: {
      code: string;
      createDescription: string;
      createTitle: string;
      editDescription: string;
      editTitle: string;
      name: string;
      parentId: string;
      status: string;
    };
    membership: {
      createDescription: string;
      createTitle: string;
      editDescription: string;
      editTitle: string;
      kind: string;
      roleCode: string;
      status: string;
      userId: string;
    };
    organization: {
      address: string;
      addressPlaceholder: string;
      basicDescription: string;
      basicSection: string;
      category: string;
      categoryPlaceholder: string;
      code: string;
      codeHint: string;
      codeInvalid: string;
      codePlaceholder: string;
      codeRequired: string;
      contactEmail: string;
      contactEmailPlaceholder: string;
      contactPhone: string;
      contactPhonePlaceholder: string;
      contactSection: string;
      createDescription: string;
      createTitle: string;
      description: string;
      descriptionCountTemplate: string;
      descriptionPlaceholder: string;
      editDescription: string;
      editTitle: string;
      emailInvalid: string;
      industry: string;
      industryPlaceholder: string;
      kind: string;
      logo: string;
      logoHintTemplate: string;
      logoInvalidType: string;
      logoReadError: string;
      logoRemove: string;
      logoReplace: string;
      logoRetry: string;
      logoTooLarge: string;
      logoTooLargeTemplate: string;
      logoUnavailable: string;
      logoUpload: string;
      logoUploading: string;
      name: string;
      namePlaceholder: string;
      nameRequired: string;
      noParent: string;
      parentHint: string;
      parentId: string;
      phoneInvalid: string;
      profileDescription: string;
      profileSection: string;
      status: string;
    };
  };
  memberships: {
    add: string;
    emptyDescription: string;
    emptyTitle: string;
    membershipKinds: { employee: string; member: string; owner: string; unknown: string };
    statuses: { active: string; disabled: string; unknown: string };
    table: { actions: string; kind: string; member: string; role: string; status: string };
    titleTemplate: string;
  };
  notices: {
    departmentCreated: string;
    departmentDeleted: string;
    departmentUpdated: string;
    loadDepartmentsError: string;
    loadMembershipsError: string;
    loadOrganizationError: string;
    loadOrganizationsError: string;
    loadPositionsError: string;
    loadRoleBindingsError: string;
    membershipCreated: string;
    membershipUpdated: string;
    organizationCreated: string;
    organizationDeleted: string;
    organizationDisabled: string;
    organizationEnabled: string;
    organizationCertified: string;
    organizationCertificationRevoked: string;
    organizationLogoAttachFailed: string;
    organizationUpdated: string;
  };
  organizations: {
    applications: string;
    create: string;
    detail: string;
    delete: string;
    deleteDescriptionTemplate: string;
    deleteTitle: string;
    edit: string;
    emptyDescription: string;
    emptyTitle: string;
    manage: string;
    moreActions: string;
    rowActionsFor: string;
    organizationKinds: { enterprise: string; government: string; nonprofit: string; other: string; team: string; unknown: string };
    searchAction: string;
    searchLabel: string;
    searchPlaceholder: string;
    selectedDescriptionTemplate: string;
    selectedTitleTemplate: string;
    statuses: { active: string; disabled: string; unknown: string };
    structure: string;
    /** Row action that opens the organization super-administrator picker. */
    superAdmin: string;
    table: { actions: string; code: string; kind: string; organization: string; parent: string; status: string };
  };
  superAdmin: {
    alreadyAssigned: string;
    certificationTitle: string;
    certificationDescription: string;
    certifiedBadge: string;
    uncertifiedBadge: string;
    certify: string;
    revokeCertification: string;
    certifying: string;
    delegationNotice: string;
    handoverWarning: string;
    superAdminRequired: string;
    candidatesLabel: string;
    createAction: string;
    createDisplayName: string;
    createDisplayNamePlaceholder: string;
    createDisplayNameRequired: string;
    createEmail: string;
    createEmailInvalid: string;
    createEmailPlaceholder: string;
    createError: string;
    createPassword: string;
    createPasswordHint: string;
    createPasswordPlaceholder: string;
    createPasswordTooShort: string;
    createPhone: string;
    createPhoneInvalid: string;
    createPhonePlaceholder: string;
    createSubmit: string;
    createUsername: string;
    createUsernameInvalid: string;
    createUsernamePlaceholder: string;
    createUsernameRequired: string;
    createdNoticeTemplate: string;
    creating: string;
    currentBadge: string;
    currentTitle: string;
    descriptionTemplate: string;
    emptyCurrentNotice: string;
    inactiveBadge: string;
    modeCreate: string;
    modeLabel: string;
    modeSelect: string;
    noCandidates: string;
    replaceHint: string;
    saveError: string;
    saving: string;
    searchAction: string;
    searchError: string;
    searchLabel: string;
    searchPlaceholder: string;
    searching: string;
    selectRequired: string;
    selectedTemplate: string;
    submit: string;
    title: string;
  };
  organizationDetail: {
    address: string;
    back: string;
    contactEmail: string;
    contactPhone: string;
    definitionTitle: string;
    description: string;
    industryCategory: string;
    initializeAction: string;
    initializedTemplate: string;
    initializing: string;
    loadError: string;
    notAssigned: string;
    openRoles: string;
    organizationCategory: string;
    path: string;
    resourcesHint: string;
    resourcesTitle: string;
    superAdminTitle: string;
    tenantId: string;
  };
  pagination: {
    next: string;
    pageSize: string;
    previous: string;
    total: string;
  };
  positions: {
    emptyDescription: string;
    emptyTitle: string;
    statuses: { active: string; disabled: string; unknown: string };
    table: { department: string; position: string; status: string };
    titleTemplate: string;
  };
  roleBindings: {
    emptyDescription: string;
    emptyTitle: string;
    principalFallback: string;
    principalKinds: { group: string; organizationMembership: string; serviceAccount: string; user: string };
    scopeFallback: string;
    scopeKinds: { organization: string; tenant: string };
    statuses: { active: string; disabled: string; unknown: string };
    table: { principal: string; role: string; scope: string; status: string };
    titleTemplate: string;
  };
  structure: {
    back: string;
    organizationIdLabel: string;
    pageTitleFallback: string;
    refresh: string;
    selectDepartmentHint: string;
    /** Per-member administration drawer (departments, positions, roles). */
    memberDrawer: {
      /** Footer dismiss label. */
      close: string;
      description: string;
      sectionsLabel: string;
      operationFailed: string;
      tabDepartments: string;
      tabPositions: string;
      tabRoles: string;
      noDepartments: string;
      primaryBadge: string;
      removeDepartment: string;
      departmentRemoved: string;
      addOrMoveLabel: string;
      pickDepartment: string;
      addDepartment: string;
      departmentAdded: string;
      moveDepartment: string;
      departmentMoved: string;
      noPositions: string;
      addPositionLabel: string;
      pickPosition: string;
      addPosition: string;
      positionAdded: string;
      positionNeedsDepartment: string;
      noRoles: string;
      roleUpdated: string;
    };
    departmentDrawer: {
      code: string;
      codeHint: string;
      codeRequired: string;
      createDescription: string;
      createTitle: string;
      editDescription: string;
      editTitle: string;
      name: string;
      nameRequired: string;
      /** Behaviour note shown inside the parent picker. */
      parentHint: string;
      /** Shown inside the parent picker when the search term matches nothing. */
      parentPickerEmptyTitle: string;
      /** Placeholder and accessible name of the parent picker's search field. */
      parentPickerSearchPlaceholder: string;
      /** Heading of the parent picker. */
      parentPickerTitle: string;
      /**
       * Accessible name of the breadcrumb that opens the parent picker;
       * `{path}` is the current parent chain.
       */
      pathEditLabelTemplate: string;
      /** Label of the ancestor breadcrumb above the department form. */
      pathLabel: string;
      /** Node name used for the organization root inside the breadcrumb. */
      pathRoot: string;
      /** Final breadcrumb node while creating, before the operator names the department. */
      pathNew: string;
      /** Validation message for a department code that violates the wire pattern. */
      codeInvalid: string;
      status: string;
    };
    members: {
      actions: string;
      add: string;
      addDescriptionTemplate: string;
      addTitle: string;
      /** Clears the applied member search filter. */
      clearFilter: string;
      /** Accessible name of a member row's action menu (`{name}` is the member). */
      rowActionsFor: string;
      /** Member count badge copy (`{count}` is the number). */
      memberCount: string;
      /** Row action: drop the member from the selected department only. */
      removeFromDepartment: string;
      /** Row action: open the per-member administration drawer. */
      manageMember: string;
      /** Confirmation title for removing a member from the department. */
      removeTitle: string;
      /** Confirmation body; `{name}` is the member, `{department}` the department. */
      removeDescriptionTemplate: string;
      /** Column header for the member's department assignments. */
      departments: string;
      /** Column header for the member's contact email. */
      email: string;
      emptyDescription: string;
      emptyTitle: string;
      /** Empty state while a member search filter excludes every row. */
      filteredEmptyTitle: string;
      /** Filtered empty state detail; `{query}` is the applied term. */
      filteredEmptyDescription: string;
      /** Loading label for the roster table (never the framework default). */
      loadingLabel: string;
      /** Separator joining a multi-value cell (for example several positions). */
      listSeparator: string;
      /** Shown instead of the table when the roster read grant is missing. */
      readForbidden: string;
      /** Refuses a no-op remove when the member already left the department. */
      removeNotAssigned: string;
      isPrimary: string;
      member: string;
      noAvailableMembers: string;
      organizationMember: string;
      position: string;
      primary: string;
      searchAction: string;
      searchLabel: string;
      searchPlaceholder: string;
      setPrimary: string;
      status: string;
      statuses: { active: string; disabled: string; unknown: string };
      userId: string;
      /**
       * Copy for the reusable user picker dialog.
       *
       * The picker kernel owns no i18n source, so every string it renders —
       * including the create form and the paged footer — is injected here.
       */
      picker: {
        alreadySelected: string;
        /** Row reason: the account is not active. */
        unavailableDisabledUser: string;
        /** Toggle label hiding rows the operator cannot add (`{count}`). */
        hideUnavailable: string;
        /** Empty-state title when every result is already unavailable. */
        allUnavailableTitle: string;
        /** Empty-state body naming the department (`{name}`). */
        allUnavailableDescription: string;
        clear: string;
        confirm: string;
        confirmCount: string;
        create: string;
        createDescription: string;
        createEmail: string;
        createFailed: string;
        createName: string;
        createNameRequired: string;
        createPassword: string;
        createPasswordConfirm: string;
        createPasswordHint: string;
        createPhone: string;
        createTitle: string;
        createUsername: string;
        createUsernameRequired: string;
        /** Malformed identity values, reported while typing. */
        usernameInvalid: string;
        emailInvalid: string;
        phoneInvalid: string;
        /** Identities already owned by another account in this tenant. */
        usernameTaken: string;
        emailTaken: string;
        phoneTaken: string;
        /** Identity clash where the person is already a member of this organization. */
        usernameMemberExists: string;
        /** Identity clash where the account exists but never joined this organization. */
        usernameAccountNotJoined: string;
        /** Shown under the field while the duplicate check runs. */
        identityChecking: string;
        /** Create failures the picker cannot classify on its own. */
        createPermissionDenied: string;
        createPasswordRejected: string;
        createServiceUnavailable: string;
        descriptionTemplate: string;
        emptyDescription: string;
        emptyTitle: string;
        errorTitle: string;
        loadingLabel: string;
        loginCapabilityRequired: string;
        noSearchResultsDescription: string;
        noSearchResultsTitle: string;
        noneSelected: string;
        /** Banner over the re-selected rows after a partially failed batch. */
        partialFailureTitle: string;
        passwordMismatch: string;
        passwordOutOfRange: string;
        requiredHint: string;
        resultsSummary: string;
        searchAction: string;
        searchLabel: string;
        searchPlaceholder: string;
        searchReset: string;
        selectedSummary: string;
        /** Heading of the removable "picked so far" list. */
        selectedListTitle: string;
        /** Accessible name of the control removing one picked row. */
        removeSelection: string;
        title: string;
      };
    };
    notices: {
      assignmentCreated: string;
      assignmentUpdated: string;
      /** Success notice after removing a member from the department. */
      memberRemoved: string;
      departmentCreated: string;
      departmentDeleted: string;
      departmentUpdated: string;
      loadError: string;
      membersAddedTemplate: string;
      operationError: string;
    };
    tree: {
      addChild: string;
      createRoot: string;
      delete: string;
      deleteDescriptionTemplate: string;
      deleteTitle: string;
      edit: string;
      emptyDescription: string;
      emptyTitle: string;
      title: string;
    };
  };
  tabs: { departments: string; memberships: string; positions: string; roleBindings: string };
}
