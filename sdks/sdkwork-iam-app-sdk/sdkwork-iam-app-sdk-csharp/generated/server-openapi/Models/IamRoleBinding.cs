using System;
using System.Collections.Generic;
using System.Text.Json.Serialization;

namespace SDKWork.Iam.AppSdk.Models
{
    public class IamRoleBinding
    {
        public string Id { get; set; }
        public string TenantId { get; set; }
        public string OrganizationId { get; set; }
        public string RoleId { get; set; }
        public string RoleCode { get; set; }
        public string PrincipalKind { get; set; }
        public string PrincipalId { get; set; }
        public string? PrincipalDisplayName { get; set; }
        public string? PrincipalUsername { get; set; }
        public string ScopeKind { get; set; }
        public string ScopeId { get; set; }
        public string Effect { get; set; }
        public string Status { get; set; }
        public string DataScopeKind { get; set; }
        public string EffectiveFrom { get; set; }
        public string EffectiveTo { get; set; }
    }
}
