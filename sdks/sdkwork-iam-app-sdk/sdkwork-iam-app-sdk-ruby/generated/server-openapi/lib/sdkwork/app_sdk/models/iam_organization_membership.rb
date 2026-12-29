module Sdkwork
  module AppSdk
    module Models
      class IamOrganizationMembership
              attr_accessor :id, :user_id, :membership_id, :organization_id, :tenant_id, :membership_kind, :status, :username, :display_name, :email, :phone

              def initialize(attributes = {})
                attributes = (attributes || {}).transform_keys(&:to_s)
                @id = attributes['id']
                @user_id = attributes['userId']
                @membership_id = attributes['membershipId']
                @organization_id = attributes['organizationId']
                @tenant_id = attributes['tenantId']
                @membership_kind = attributes['membershipKind']
                @status = attributes['status']
                @username = attributes['username']
                @display_name = attributes['displayName']
                @email = attributes['email']
                @phone = attributes['phone']
              end

              def self.from_hash(data)
                return nil if data.nil?

                new(data)
              end

              def to_hash
                {
                  'id' => @id,
                  'userId' => @user_id,
                  'membershipId' => @membership_id,
                  'organizationId' => @organization_id,
                  'tenantId' => @tenant_id,
                  'membershipKind' => @membership_kind,
                  'status' => @status,
                  'username' => @username,
                  'displayName' => @display_name,
                  'email' => @email,
                  'phone' => @phone,
                }
              end
            end
    end
  end
end
