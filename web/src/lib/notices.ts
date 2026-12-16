import { m } from '#lib/paraglide/messages.js';
import type { Schemas } from '#lib/api.js';

/** Tipi di informativa, nell'ordine in cui compaiono. */
export const noticeKinds: Record<string, () => string> = {
	privacy: m.notice_kind_privacy,
	images: m.notice_kind_images,
	regulation: m.notice_kind_regulation,
	marketing: m.notice_kind_marketing,
	code_of_conduct: m.notice_kind_code_of_conduct
};

/** Nome di un tipo di consenso: quello dell'ente, altrimenti lo standard, altrimenti il codice. */
export function kindName(
	kinds: Pick<Schemas['ConsentKind'], 'code' | 'name'>[],
	code: string
): string {
	return kinds.find((k) => k.code === code)?.name ?? noticeKinds[code]?.() ?? code;
}
