// SDKWORK-IAM-FLUTTER-ENTERPRISE-CERTIFICATION: authored copy layer.
/**
 * Copy for the Flutter certification surface.
 *
 * Mirrors the canonical keys of `@sdkwork/iam-enterprise-certification-core`. A
 * Flutter app cannot mount a JS resource bundle, so the same keys are restated
 * here; keeping the keys identical is what makes a support ticket readable
 * regardless of which client the customer used.
 */

import 'package:flutter/widgets.dart';

import '../controllers/certification_controller.dart';

const Map<String, Map<String, String>> _copy = <String, Map<String, String>>{
  'zh': <String, String>{
    'enterprise_certification.title': '企业认证',
    'enterprise_certification.loading': '正在加载企业认证信息…',
    'enterprise_certification.action.back': '上一步',
    'enterprise_certification.action.continue': '下一步',
    'enterprise_certification.action.submit': '提交认证',
    'enterprise_certification.action.resubmit': '重新提交认证',
    'enterprise_certification.action.refresh': '刷新状态',
    'enterprise_certification.action.retry': '重试',
    'enterprise_certification.action.upload': '上传文件',
    'enterprise_certification.step.jurisdiction_title': '选择注册地区',
    'enterprise_certification.step.jurisdiction_hint': '请选择企业注册地区，将按对应规则采集与核验材料。',
    'enterprise_certification.step.entity_title': '企业信息',
    'enterprise_certification.step.subject_title': '主体识别',
    'enterprise_certification.step.evidence_title': '营业执照',
    'enterprise_certification.step.representatives_title': '法人及业务管理员',
    'enterprise_certification.step.review_title': '确认并提交',
    'enterprise_certification.step.review_hint': '请确认以下信息无误，提交后将进入人工审核。',
    'enterprise_certification.jurisdiction.cn': '中国大陆',
    'enterprise_certification.jurisdiction.overseas': '海外地区',
    'enterprise_certification.field.entity_type': '企业类型',
    'enterprise_certification.field.legal_name': '企业全称',
    'enterprise_certification.field.subject_id': '统一社会信用代码',
    'enterprise_certification.field.registered_address': '注册地址',
    'enterprise_certification.field.registration_country': '注册国家或地区',
    'enterprise_certification.field.representative_name': '姓名',
    'enterprise_certification.field.phone': '手机号码',
    'enterprise_certification.field.attestation':
        '本人确认上述信息属实，并同意平台按隐私政策处理该信息用于企业认证。',
    'enterprise_certification.representative_role.legal_representative': '法定代表人',
    'enterprise_certification.representative_role.business_administrator': '业务管理员',
    'enterprise_certification.status.unverified_title': '未完成企业认证',
    'enterprise_certification.status.pending_title': '审核中',
    'enterprise_certification.status.pending_description': '认证材料已提交，审核通常在 1 个工作日内完成。',
    'enterprise_certification.status.verified_title': '已完成企业认证',
    'enterprise_certification.status.rejected_title': '认证未通过',
    'enterprise_certification.status.expired_title': '认证已过期',
    'enterprise_certification.status.forbidden_title': '无提交权限',
    'enterprise_certification.status.forbidden_description':
        '只有组织所有者或管理员可以提交企业认证，请联系组织管理员。',
    'enterprise_certification.error.load_failed': '企业认证信息加载失败，请稍后重试。',
    'enterprise_certification.error.unauthenticated': '登录状态已失效，请重新登录。',
    'enterprise_certification.error.forbidden': '仅组织所有者或管理员可以提交企业认证。',
    'enterprise_certification.error.unknown': '操作失败，请稍后重试。',
    'enterprise_certification.error.subject_id_checksum': '统一社会信用代码校验不通过，请核对后重新填写。',
    'enterprise_certification.error.legal_representative_id_checksum':
        '法人身份证号码校验不通过，请核对后重新填写。',
  },
  'en': <String, String>{
    'enterprise_certification.title': 'Company certification',
    'enterprise_certification.loading': 'Loading certification details…',
    'enterprise_certification.action.back': 'Back',
    'enterprise_certification.action.continue': 'Continue',
    'enterprise_certification.action.submit': 'Submit for review',
    'enterprise_certification.action.resubmit': 'Resubmit certification',
    'enterprise_certification.action.refresh': 'Refresh status',
    'enterprise_certification.action.retry': 'Retry',
    'enterprise_certification.action.upload': 'Upload file',
    'enterprise_certification.step.jurisdiction_title': 'Registration region',
    'enterprise_certification.step.jurisdiction_hint':
        'Select where the company is registered; the requirements follow that region.',
    'enterprise_certification.step.entity_title': 'Company details',
    'enterprise_certification.step.subject_title': 'Company identity',
    'enterprise_certification.step.evidence_title': 'Certificate of incorporation',
    'enterprise_certification.step.representatives_title': 'Legal representative and administrator',
    'enterprise_certification.step.review_title': 'Review and submit',
    'enterprise_certification.step.review_hint': 'Check the details below. Submission starts a manual review.',
    'enterprise_certification.jurisdiction.cn': 'Mainland China',
    'enterprise_certification.jurisdiction.overseas': 'Outside mainland China',
    'enterprise_certification.field.entity_type': 'Entity type',
    'enterprise_certification.field.legal_name': 'Legal name',
    'enterprise_certification.field.subject_id': 'Company registration number',
    'enterprise_certification.field.registered_address': 'Registered address',
    'enterprise_certification.field.registration_country': 'Registration country',
    'enterprise_certification.field.representative_name': 'Full name',
    'enterprise_certification.field.phone': 'Phone',
    'enterprise_certification.field.attestation':
        'I confirm these details are accurate and consent to their processing for company verification.',
    'enterprise_certification.representative_role.legal_representative': 'Legal representative',
    'enterprise_certification.representative_role.business_administrator': 'Business administrator',
    'enterprise_certification.status.unverified_title': 'Not certified yet',
    'enterprise_certification.status.pending_title': 'Under review',
    'enterprise_certification.status.pending_description':
        'Your documents were submitted. Review usually completes within one business day.',
    'enterprise_certification.status.verified_title': 'Company certified',
    'enterprise_certification.status.rejected_title': 'Certification rejected',
    'enterprise_certification.status.expired_title': 'Certification expired',
    'enterprise_certification.status.forbidden_title': 'No permission to submit',
    'enterprise_certification.status.forbidden_description':
        'Only an organization owner or administrator can certify the company. Ask your administrator.',
    'enterprise_certification.error.load_failed': 'The certification could not be loaded. Try again later.',
    'enterprise_certification.error.unauthenticated': 'Your session expired. Sign in again.',
    'enterprise_certification.error.forbidden':
        'Only an organization owner or administrator can certify the company.',
    'enterprise_certification.error.unknown': 'Something went wrong. Try again.',
    'enterprise_certification.error.subject_id_checksum':
        'The unified social credit code failed its check digit.',
    'enterprise_certification.error.legal_representative_id_checksum':
        'The identity number failed its check digit.',
  },
};

/// Resolves one message for a locale, falling back to the key.
String certificationCopy(String key, Locale locale) {
  final String language = locale.languageCode.toLowerCase();
  final Map<String, String> bundle = _copy[language] ?? _copy['en']!;
  return bundle[key] ?? _copy['en']![key] ?? key;
}

/// Title key for one step.
String certificationStepTitleKey(IamFlutterMobileCertificationStep step) {
  return switch (step) {
    IamFlutterMobileCertificationStep.jurisdiction =>
      'enterprise_certification.step.jurisdiction_title',
    IamFlutterMobileCertificationStep.entity => 'enterprise_certification.step.entity_title',
    IamFlutterMobileCertificationStep.subject => 'enterprise_certification.step.subject_title',
    IamFlutterMobileCertificationStep.evidence => 'enterprise_certification.step.evidence_title',
    IamFlutterMobileCertificationStep.representatives =>
      'enterprise_certification.step.representatives_title',
    IamFlutterMobileCertificationStep.review => 'enterprise_certification.step.review_title',
    IamFlutterMobileCertificationStep.submitted ||
    IamFlutterMobileCertificationStep.submitting =>
      'enterprise_certification.status.pending_title',
    IamFlutterMobileCertificationStep.verified =>
      'enterprise_certification.status.verified_title',
    IamFlutterMobileCertificationStep.rejected =>
      'enterprise_certification.status.rejected_title',
    IamFlutterMobileCertificationStep.expired =>
      'enterprise_certification.status.expired_title',
    IamFlutterMobileCertificationStep.forbidden =>
      'enterprise_certification.status.forbidden_title',
    _ => 'enterprise_certification.title',
  };
}
