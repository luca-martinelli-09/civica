import { m } from '#lib/paraglide/messages.js';

/** Tipi di informativa, nell'ordine in cui compaiono. */
export const noticeKinds: Record<string, () => string> = {
	privacy: m.notice_kind_privacy,
	images: m.notice_kind_images,
	regulation: m.notice_kind_regulation,
	marketing: m.notice_kind_marketing,
	code_of_conduct: m.notice_kind_code_of_conduct
};
