import { m } from '#lib/paraglide/messages.js';

/** I motivi per cui una condizione non è valida, per codice dell'API. */
export const reasons: Record<string, () => string> = {
	shape: m.rules_error_shape,
	field_unknown: m.rules_error_field,
	op_not_allowed: m.rules_error_op,
	value_type: m.rules_error_value,
	param_missing: m.rules_error_param,
	param_unknown: m.rules_error_param_unknown
};

/** Le operazioni in cui un controllo può intervenire. */
export const operations: Record<string, () => string> = {
	enrollment: m.op_enrollment,
	attendance: m.op_attendance,
	booking: m.op_booking,
	payment: m.op_payment,
	refund: m.op_refund,
	register: m.op_register,
	document: m.op_document
};
