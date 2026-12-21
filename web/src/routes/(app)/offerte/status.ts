import { m } from '#lib/paraglide/messages.js';

export const offerStatus: Record<string, () => string> = {
	draft: m.offer_status_draft,
	published: m.offer_status_published,
	closed: m.offer_status_closed,
	archived: m.offer_status_archived
};

export const enrollmentStatus: Record<string, () => string> = {
	active: m.enrollment_status_active,
	waitlisted: m.enrollment_status_waitlisted,
	place_offered: m.enrollment_status_place_offered,
	pending_approval: m.enrollment_status_pending_approval,
	pending_payment: m.enrollment_status_pending_payment,
	pending_signature: m.enrollment_status_pending_signature,
	trial: m.enrollment_status_trial,
	suspended: m.enrollment_status_suspended,
	withdrawn: m.enrollment_status_withdrawn,
	transferred: m.enrollment_status_transferred,
	rejected: m.enrollment_status_rejected,
	completed: m.enrollment_status_completed
};
