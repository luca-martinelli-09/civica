import { m } from '#lib/paraglide/messages.js';

export const kindLabel: Record<string, () => string> = {
	layout: m.tpl_kind_layout,
	email_layout: m.tpl_kind_email_layout,
	email: m.tpl_kind_email,
	receipt: m.tpl_kind_receipt,
	membership_card: m.tpl_kind_membership_card,
	ticket: m.tpl_kind_ticket,
	letter: m.tpl_kind_letter,
	loan: m.tpl_kind_loan,
	certificate: m.tpl_kind_certificate,
	tax_summary: m.tpl_kind_tax_summary,
	enrollment_summary: m.tpl_kind_enrollment_summary
};

export const paperLabel: Record<string, () => string> = {
	a4: m.tpl_paper_a4,
	a6: m.tpl_paper_a6,
	cr80: m.tpl_paper_cr80
};

/** Il formato che una pagina avrà: il suo, o il primo salendo per i template che estende. */
export function inheritedPaper(
	all: { code: string; paper?: string | null; parent_code?: string | null }[],
	parent: string | null | undefined
): string | null {
	const seen = new Set<string>();
	let code = parent;
	while (code && !seen.has(code)) {
		seen.add(code);
		const t = all.find((x) => x.code === code);
		if (t?.paper) return t.paper;
		code = t?.parent_code;
	}
	return null;
}
