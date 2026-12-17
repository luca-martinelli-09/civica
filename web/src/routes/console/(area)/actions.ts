import { m } from '#lib/paraglide/messages.js';

/** I nomi delle azioni del registro degli operatori (`platform.operator_action`). */
const labels: Record<string, () => string> = {
	'tenant.create': m.console_act_tenant_create,
	'tenant.update': m.console_act_tenant_update,
	'tenant.status': m.console_act_tenant_status,
	'tenant.archive': m.console_act_tenant_archive,
	'tenant.restore': m.console_act_tenant_restore,
	'tenant.export': m.console_act_tenant_export,
	'tenant.export_download': m.console_act_tenant_export_download,
	'tenant.delete': m.console_act_tenant_delete,
	'access_recovery.open': m.console_act_recovery_open,
	'access_recovery.complete': m.console_act_recovery_complete,
	'operator.invite': m.console_act_operator_invite,
	'operator.reinvite': m.console_act_operator_reinvite,
	'operator.accept': m.console_act_operator_accept,
	'operator.update': m.console_act_operator_update,
	'operator.activate': m.console_act_operator_activate,
	'operator.deactivate': m.console_act_operator_deactivate,
	'operator.reset_2fa': m.console_act_operator_reset_2fa,
	'operator.delete': m.console_act_operator_delete,
	'profile.update': m.console_act_profile_update,
	'profile.password': m.console_act_profile_password,
	'profile.recovery_codes': m.console_act_profile_recovery_codes,
	'profile.passkey_create': m.console_act_profile_passkey_create,
	'profile.passkey_update': m.console_act_profile_passkey_update,
	'profile.passkey_delete': m.console_act_profile_passkey_delete,
	'session.revoke': m.console_act_session_revoke,
	'session.revoke_others': m.console_act_session_revoke_others,
	'session.login_without_2fa': m.console_act_login_without_2fa
};

export const actionLabel = (code: string) => labels[code]?.() ?? code;
