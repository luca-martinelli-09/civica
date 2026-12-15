import { m } from '#lib/paraglide/messages.js';

/** Etichetta di un permesso `<risorsa>.<azione>` (`perm_<risorsa>_<azione>`), o il codice. */
export function permissionLabel(code: string): string {
	const key = `perm_${code.replace('.', '_')}`;
	const label = (m as unknown as Record<string, (() => string) | undefined>)[key];
	return label ? label() : code;
}

/** Cosa vede un ruolo: tutto l'ente, una sezione, un gruppo o le persone che segue. */
export const reachLabel: Record<string, () => string> = {
	all: m.role_reach_all,
	section: m.role_reach_section,
	group: m.role_reach_group,
	own: m.role_reach_own
};

export const reachHint: Record<string, () => string> = {
	all: m.role_reach_all_hint,
	section: m.role_reach_section_hint,
	group: m.role_reach_group_hint,
	own: m.role_reach_own_hint
};

/** I permessi per area, nell'ordine della pagina; quelli nuovi finiscono in «Altro». */
const AREAS: [() => string, string[]][] = [
	[
		m.perm_group_people,
		[
			'person.read',
			'person.write',
			'health_data.read',
			'injury.manage',
			'account.invite',
			'person.merge',
			'person.set_deceased',
			'person.erase'
		]
	],
	[
		m.perm_group_activities,
		[
			'offer.manage',
			'enrollment.write',
			'occurrence.record',
			'communication.send',
			'assignment.write',
			'recovery.grant',
			'rate.formula',
			'rule.script'
		]
	],
	[
		m.perm_group_money,
		[
			'payment.record',
			'credit.use',
			'refund.approve',
			'payment.void',
			'ledger.manage',
			'practice.manage'
		]
	],
	[
		m.perm_group_members,
		['membership.admit', 'membership.status_set', 'governance.manage', 'safeguarding.manage']
	],
	[m.perm_group_staff, ['staff.manage', 'payout.manage']],
	[m.perm_group_bookings, ['ticket.sell']],
	[m.perm_group_projects, ['project.read', 'project.manage']],
	[m.perm_group_inventory, ['inventory.manage', 'loan.manage']],
	[
		m.perm_group_settings,
		[
			'role.manage',
			'structure.manage',
			'domain.manage',
			'template.edit',
			'template.code',
			'export.manage',
			'webhook.manage',
			'email_log.manage',
			'api_key.manage',
			'config.export',
			'config.import',
			'data.export',
			'data.import',
			'network.manage',
			'trash.restore'
		]
	]
];

export function permissionAreas(catalog: string[]): { label: string; permissions: string[] }[] {
	const placed = new Set(AREAS.flatMap(([, list]) => list));
	return [
		...AREAS.map(([label, list]) => ({
			label: label(),
			permissions: list.filter((p) => catalog.includes(p))
		})),
		{ label: m.perm_group_other(), permissions: catalog.filter((p) => !placed.has(p)) }
	].filter((a) => a.permissions.length > 0);
}
