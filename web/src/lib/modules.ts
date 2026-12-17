import { m } from '#lib/paraglide/messages.js';

/**
 * Moduli che un ente può togliere dal menu se non li usa (lo stesso elenco di
 * `families::MODULES` nel backend). Ogni modulo nasconde le sue voci; le pagine restano raggiungibili.
 */
export const modules: { key: string; routes: string[]; label: () => string }[] = [
	{
		key: 'members',
		routes: ['/(app)/soci', '/(app)/organi', '/(app)/tessere', '/(app)/impostazioni/tesseramento'],
		label: () => [m.nav_members(), m.nav_governance(), m.nav_cards()].join(', ')
	},
	// il Registro delle attività sportive dilettantistiche serve solo agli enti sportivi
	{ key: 'rasd', routes: ['/(app)/rasd'], label: m.nav_rasd },
	{ key: 'groups', routes: ['/(app)/gruppi'], label: m.nav_groups },
	{ key: 'register', routes: ['/(app)/registro'], label: m.nav_register },
	{
		key: 'bookings',
		routes: [
			'/(app)/prenotazioni',
			'/(app)/prenotazioni/spazi',
			'/(app)/prenotazioni/tariffari',
			'/(app)/prenotazioni/ingresso'
		],
		label: m.nav_bookings
	},
	{ key: 'inventory', routes: ['/(app)/inventario'], label: m.nav_inventory },
	{ key: 'staff', routes: ['/(app)/staff'], label: m.nav_staff },
	{ key: 'safeguarding', routes: ['/(app)/tutela'], label: m.nav_safeguarding },
	{ key: 'dunning', routes: ['/(app)/scadenze'], label: m.nav_due },
	{ key: 'bank', routes: ['/(app)/banca'], label: m.nav_bank },
	{ key: 'cash', routes: ['/(app)/cassa'], label: m.nav_cash },
	{ key: 'section_revenue', routes: ['/(app)/incassi-sezioni'], label: m.nav_section_revenue },
	{
		key: 'invoicing',
		routes: ['/(app)/pratiche'],
		label: m.nav_practices
	},
	{
		key: 'projects',
		routes: ['/(app)/progetti', '/(app)/progetti/[id]', '/(app)/cose-da-fare'],
		label: () => [m.nav_projects(), m.nav_my_tasks()].join(', ')
	},
	{
		key: 'integrations',
		routes: [
			'/(app)/impostazioni/domini',
			'/(app)/impostazioni/widget',
			'/(app)/impostazioni/webhook',
			'/(app)/impostazioni/api',
			'/(app)/impostazioni/mcp',
			'/(app)/impostazioni/configurazione',
			'/(app)/impostazioni/import'
		],
		label: () =>
			[
				m.nav_domains(),
				m.nav_widgets(),
				m.nav_webhooks(),
				m.nav_api_keys(),
				m.nav_mcp(),
				m.nav_config(),
				m.nav_import()
			].join(', ')
	}
];

/** La voce del menu va mostrata, con questi moduli nascosti? */
export function shown(route: string, hidden: string[]) {
	return !modules.some((mod) => hidden.includes(mod.key) && mod.routes.includes(route));
}

/**
 * `needs`: i permessi senza i quali la pagina risponde con un rifiuto o, nelle impostazioni, non si
 * può cambiare niente. Servono tutti; `a|b` vuol dire uno dei due.
 */
type Tab = { route: string; label: () => string; advanced?: boolean; needs?: string[] };

/**
 * Le voci del menu. Una voce con più pagine le mostra come schede in cima a ognuna; la voce porta
 * alla prima scheda dei moduli accesi e sparisce se sono tutte spente.
 */
/** `also`: altre pagine della voce, che la tengono evidenziata senza essere schede. */
export const sections: { label: () => string; tabs: Tab[]; also?: string[] }[] = [
	{ label: m.nav_home, tabs: [{ route: '/(app)', label: m.nav_home }] },
	{
		label: m.nav_parties,
		tabs: [
			{ route: '/(app)/anagrafica', label: m.nav_parties, needs: ['person.read'] },
			{ route: '/(app)/persone/doppioni', label: m.dup_title, needs: ['person.merge'] },
			{ route: '/(app)/richieste', label: m.nav_requests, needs: ['person.read'] }
		],
		// le schede di persone e organizzazioni e le loro pagine stanno sotto Anagrafica
		also: ['/(app)/persone', '/(app)/organizzazioni']
	},
	{
		label: m.nav_members,
		tabs: [
			{ route: '/(app)/soci', label: m.nav_members, needs: ['person.read'] },
			{ route: '/(app)/tessere', label: m.nav_cards, needs: ['person.read'] },
			{ route: '/(app)/organi', label: m.nav_governance, needs: ['person.read'] },
			{ route: '/(app)/rasd', label: m.nav_rasd, needs: ['person.read'] }
		]
	},
	{
		label: m.nav_activities,
		tabs: [
			{ route: '/(app)/offerte', label: m.nav_offers, needs: ['person.read|offer.read'] },
			{ route: '/(app)/iscritti', label: m.nav_enrolled, needs: ['person.read'] },
			{ route: '/(app)/gruppi', label: m.nav_groups, needs: ['person.read'] },
			{
				route: '/(app)/registro',
				label: m.nav_register,
				needs: ['person.read|offer.read|occurrence.record|recovery.grant']
			},
			{ route: '/(app)/infortuni', label: m.nav_injuries, needs: ['injury.manage'] }
		]
	},
	{
		label: m.nav_booking_office,
		tabs: [
			{ route: '/(app)/prenotazioni', label: m.nav_bookings, needs: ['payment.record'] },
			{ route: '/(app)/prenotazioni/spazi', label: m.nav_bookable, needs: ['person.read'] },
			{ route: '/(app)/prenotazioni/tariffari', label: m.nav_price_lists, needs: ['person.read'] },
			{ route: '/(app)/prenotazioni/ingresso', label: m.booking_entry, needs: ['person.read'] }
		]
	},
	{
		label: m.nav_announcements,
		tabs: [{ route: '/(app)/avvisi', label: m.nav_announcements, needs: ['communication.send'] }]
	},
	{
		label: m.nav_inventory,
		tabs: [{ route: '/(app)/inventario', label: m.nav_inventory, needs: ['person.read'] }]
	},
	{
		label: m.nav_staff,
		tabs: [
			{ route: '/(app)/staff', label: m.nav_staff, needs: ['person.read'] },
			{ route: '/(app)/tutela', label: m.nav_safeguarding, needs: ['safeguarding.manage'] }
		]
	},
	{
		label: m.nav_accounting,
		tabs: [
			{ route: '/(app)/contabilita', label: m.nav_ledger, needs: ['person.read', 'ledger.manage'] },
			{
				route: '/(app)/contabilita/incassi',
				label: m.nav_payments,
				needs: ['person.read', 'ledger.manage']
			},
			{ route: '/(app)/contabilita/documenti', label: m.nav_documents, needs: ['person.read'] },
			{
				route: '/(app)/contabilita/commercialista',
				label: m.nav_accountant,
				needs: ['person.read', 'payment.record']
			},
			{
				route: '/(app)/contabilita/rendiconti',
				label: m.nav_statements,
				needs: ['person.read', 'ledger.manage']
			},
			{ route: '/(app)/scadenze', label: m.nav_due, needs: ['person.read'] },
			{ route: '/(app)/banca', label: m.nav_bank, needs: ['person.read', 'payment.record'] },
			{ route: '/(app)/cassa', label: m.nav_cash, needs: ['person.read', 'payment.record'] },
			{ route: '/(app)/pratiche', label: m.nav_practices, needs: ['practice.manage'] },
			{
				route: '/(app)/incassi-sezioni',
				label: m.nav_section_revenue,
				needs: ['person.read', 'payment.record']
			}
		]
	},
	{
		label: m.nav_projects,
		tabs: [
			{ route: '/(app)/progetti', label: m.nav_projects, needs: ['project.read'] },
			{ route: '/(app)/cose-da-fare', label: m.nav_my_tasks }
		]
	},
	{
		label: m.nav_exports,
		tabs: [{ route: '/(app)/esportazioni', label: m.nav_exports, needs: ['person.read'] }]
	},
	{
		label: m.nav_settings,
		tabs: [
			{
				route: '/(app)/impostazioni/organizzazione',
				label: m.nav_organization,
				needs: ['person.read', 'structure.manage']
			},
			{
				route: '/(app)/impostazioni/registrazione',
				label: m.nav_family_signup,
				needs: ['structure.manage']
			},
			{
				route: '/(app)/impostazioni/campi',
				label: m.nav_fields,
				needs: ['person.read', 'structure.manage']
			},
			{
				route: '/(app)/impostazioni/tesseramento',
				label: m.nav_membership,
				needs: ['person.read', 'structure.manage']
			},
			{
				route: '/(app)/impostazioni/regole',
				label: m.nav_rules,
				needs: ['person.read', 'structure.manage']
			},
			{
				route: '/(app)/impostazioni/modelli',
				label: m.nav_templates,
				needs: ['person.read', 'template.edit|template.code']
			},
			{
				route: '/(app)/impostazioni/informative',
				label: m.nav_notices,
				needs: ['person.read', 'structure.manage']
			},
			{
				route: '/(app)/impostazioni/entrate',
				label: m.nav_revenue,
				needs: ['person.read', 'structure.manage|offer.manage']
			},
			{
				route: '/(app)/impostazioni/metodi-pagamento',
				label: m.pm_title,
				needs: ['structure.manage']
			},
			{ route: '/(app)/impostazioni/ruoli', label: m.nav_roles, needs: ['role.manage'] },
			{
				route: '/(app)/impostazioni/promemoria',
				label: m.nav_reminders,
				needs: ['person.read', 'structure.manage']
			},
			{
				route: '/(app)/impostazioni/server-posta',
				label: m.mail_server_title,
				needs: ['role.manage']
			},
			{
				route: '/(app)/impostazioni/email-inviate',
				label: m.nav_sent_emails,
				needs: ['email_log.manage']
			},
			{
				route: '/(app)/impostazioni/configurazione',
				label: m.nav_config,
				needs: ['person.read', 'config.export|config.import'],
				advanced: true
			},
			{
				route: '/(app)/impostazioni/import',
				label: m.nav_import,
				needs: ['data.import'],
				advanced: true
			},
			{
				route: '/(app)/impostazioni/domini',
				label: m.nav_domains,
				needs: ['domain.manage'],
				advanced: true
			},
			{
				route: '/(app)/impostazioni/widget',
				label: m.nav_widgets,
				needs: ['domain.manage'],
				advanced: true
			},
			{
				route: '/(app)/impostazioni/webhook',
				label: m.nav_webhooks,
				needs: ['person.read', 'webhook.manage'],
				advanced: true
			},
			{
				route: '/(app)/impostazioni/api',
				label: m.nav_api_keys,
				needs: ['api_key.manage'],
				advanced: true
			},
			{
				route: '/(app)/impostazioni/mcp',
				label: m.nav_mcp,
				needs: ['api_key.manage'],
				advanced: true
			}
		]
	}
];

type Viewer = { hidden_modules: string[]; permissions: string[] };

/** Le schede di una voce che l'utente può aprire, senza quelle dei moduli nascosti dell'ente. */
export const visibleTabs = (tabs: Tab[], me: Viewer | undefined) =>
	tabs.filter(
		(t) =>
			shown(t.route, me?.hidden_modules ?? []) &&
			(t.needs ?? []).every((n) => n.split('|').some((p) => me?.permissions.includes(p)))
	);

/** Questa pagina del menu è fra quelle che l'utente può aprire? */
export const opens = (route: string, me: Viewer | undefined) =>
	sections.some((s) => visibleTabs(s.tabs, me).some((t) => t.route === route));

/**
 * I gruppi del menu laterale, per la prima scheda di ogni voce; il primo è senza etichetta. Le
 * impostazioni stanno a parte, in fondo. Una voce che manca qui finisce nell'ultimo gruppo.
 */
export const menuGroups: { label?: () => string; keys: string[] }[] = [
	{ keys: ['/(app)'] },
	{ label: m.nav_group_registry, keys: ['/(app)/anagrafica', '/(app)/soci'] },
	{
		label: m.nav_group_activities,
		keys: ['/(app)/offerte', '/(app)/prenotazioni', '/(app)/avvisi', '/(app)/progetti']
	},
	{ label: m.nav_group_resources, keys: ['/(app)/inventario', '/(app)/staff'] },
	{ label: m.nav_group_admin, keys: ['/(app)/contabilita', '/(app)/esportazioni'] }
];
export const SETTINGS = '/(app)/impostazioni/organizzazione';
