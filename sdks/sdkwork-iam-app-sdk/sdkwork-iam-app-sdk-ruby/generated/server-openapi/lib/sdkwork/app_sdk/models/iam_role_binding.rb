module Sdkwork
  module AppSdk
    module Models
      class IamRoleBinding
              # One role binding. Tenant and organization identity come from the authenticated context; roleId is immutable after creation and delete revokes rather than removes the row.
              attr_accessor :id, :tenant_id, :organization_id, :role_id, :role_code, :principal_kind, :principal_id, :principal_display_name, :principal_username, :scope_kind, :scope_id, :effect, :status, :data_scope_kind, :effective_from, :effective_to

              def initialize(attributes = {})
                attributes = (attributes || {}).transform_keys(&:to_s)
                @id = attributes['id']
                @tenant_id = attributes['tenantId']
                @organization_id = attributes['organizationId']
                @role_id = attributes['roleId']
                @role_code = attributes['roleCode']
                @principal_kind = attributes['principalKind']
                @principal_id = attributes['principalId']
                @principal_display_name = attributes['principalDisplayName']
                @principal_username = attributes['principalUsername']
                @scope_kind = attributes['scopeKind']
                @scope_id = attributes['scopeId']
                @effect = attributes['effect']
                @status = attributes['status']
                @data_scope_kind = attributes['dataScopeKind']
                @effective_from = attributes['effectiveFrom']
                @effective_to = attributes['effectiveTo']
              end

              def self.from_hash(data)
                return nil if data.nil?

                new(data)
              end

              def to_hash
                {
                  'id' => @id,
                  'tenantId' => @tenant_id,
                  'organizationId' => @organization_id,
                  'roleId' => @role_id,
                  'roleCode' => @role_code,
                  'principalKind' => @principal_kind,
                  'principalId' => @principal_id,
                  'principalDisplayName' => @principal_display_name,
                  'principalUsername' => @principal_username,
                  'scopeKind' => @scope_kind,
                  'scopeId' => @scope_id,
                  'effect' => @effect,
                  'status' => @status,
                  'dataScopeKind' => @data_scope_kind,
                  'effectiveFrom' => @effective_from,
                  'effectiveTo' => @effective_to,
                }
              end
            end
    end
  end
end
