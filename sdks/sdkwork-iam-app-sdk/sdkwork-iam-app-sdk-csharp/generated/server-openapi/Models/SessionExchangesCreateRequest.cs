using System;
using System.Collections.Generic;
using System.Text.Json.Serialization;

namespace SDKWork.Iam.AppSdk.Models
{
    public class SessionExchangesCreateRequest
    {
        public string ClientId { get; set; }
        public string AuthorizationCode { get; set; }
        public string? CodeVerifier { get; set; }
        public string RedirectUri { get; set; }
        public string? Surface { get; set; }
        public string? ClientSecret { get; set; }
        public string? DeviceId { get; set; }
    }
}
