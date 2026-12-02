import { m } from '#lib/paraglide/messages.js';

export const alertLabel: Record<string, () => string> = {
	overdue: m.loan_alert_overdue,
	left_course: m.loan_alert_left_course,
	not_member: m.loan_alert_not_member,
	missing_accessories: m.loan_alert_missing_accessories
};
