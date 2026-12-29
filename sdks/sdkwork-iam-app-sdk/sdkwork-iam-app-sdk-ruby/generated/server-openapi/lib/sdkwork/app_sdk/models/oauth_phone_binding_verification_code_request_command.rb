module Sdkwork
  module AppSdk
    module Models
      class OauthPhoneBindingVerificationCodeRequestCommand
              # Requests the ownership-proof verification code for a pending OAuth account association. Unlike `auth/verification_code_requests` the caller is not yet authenticated; the pending-binding ticket is the authorization. `channel` selects the configured contact channel; the endpoint name retains `phone_binding_sessions` for wire compatibility.
              attr_accessor :continuation_token, :channel, :phone, :email

              def initialize(attributes = {})
                attributes = (attributes || {}).transform_keys(&:to_s)
                @continuation_token = attributes['continuationToken']
                @channel = attributes['channel']
                @phone = attributes['phone']
                @email = attributes['email']
              end

              def self.from_hash(data)
                return nil if data.nil?

                new(data)
              end

              def to_hash
                {
                  'continuationToken' => @continuation_token,
                  'channel' => @channel,
                  'phone' => @phone,
                  'email' => @email,
                }
              end
            end
    end
  end
end
