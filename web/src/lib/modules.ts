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
			'/(app)/impostazioni/configurazione',
			'/(app)/impostazioni/import',
			'/(app)/impostazioni/rete'
		],
		label: () =>
			[
				m.nav_domains(),
				m.nav_widgets(),
				m.nav_webhooks(),
				m.nav_api_keys(),
				m.nav_config(),
				m.nav_import(),
				m.nav_network()
			].join(', ')
	}
];

/** La voce del menu va mostrata, con questi moduli nascosti? */
export function shown(route: string, hidden: string[]) {
	return !modules.some((mod) => hidden.includes(mod.key) && mod.routes.includes(route));
}

type Tab = { route: string; label: () => string; advanced?: boolean };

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
			{ route: '/(app)/anagrafica', label: m.nav_parties },
			{ route: '/(app)/persone/doppioni', label: m.dup_title },
			{ route: '/(app)/richieste', label: m.nav_requests }
		],
		// le schede di persone e organizzazioni e le loro pagine stanno sotto Anagrafica
		also: ['/(app)/persone', '/(app)/organizzazioni']
	},
	{
		label: m.nav_members,
		tabs: [
			{ route: '/(app)/soci', label: m.nav_members },
			{ route: '/(app)/tessere', label: m.nav_cards },
			{ route: '/(app)/organi', label: m.nav_governance },
			{ route: '/(app)/rasd', label: m.nav_rasd }
		]
	},
	{
		label: m.nav_activities,
		tabs: [
			{ route: '/(app)/offerte', label: m.nav_offers },
			{ route: '/(app)/iscritti', label: m.nav_enrolled },
			{ route: '/(app)/gruppi', label: m.nav_groups },
			{ route: '/(app)/registro', label: m.nav_register },
			{ route: '/(app)/infortuni', label: m.nav_injuries }
		]
	},
	{
		label: m.nav_booking_office,
		tabs: [
			{ route: '/(app)/prenotazioni', label: m.nav_bookings },
			{ route: '/(app)/prenotazioni/spazi', label: m.nav_bookable },
			{ route: '/(app)/prenotazioni/tariffari', label: m.nav_price_lists },
			{ route: '/(app)/prenotazioni/ingresso', label: m.booking_entry }
		]
	},
	{ label: m.nav_announcements, tabs: [{ route: '/(app)/avvisi', label: m.nav_announcements }] },
	{ label: m.nav_inventory, tabs: [{ route: '/(app)/inventario', label: m.nav_inventory }] },
	{
		label: m.nav_staff,
		tabs: [
			{ route: '/(app)/staff', label: m.nav_staff },
			{ route: '/(app)/tutela', label: m.nav_safeguarding }
		]
	},
	{
		label: m.nav_accounting,
		tabs: [
			{ route: '/(app)/contabilita', label: m.nav_ledger },
			{ route: '/(app)/contabilita/documenti', label: m.nav_documents },
			{ route: '/(app)/contabilita/commercialista', label: m.nav_accountant },
			{ route: '/(app)/contabilita/rendiconti', label: m.nav_statements },
			{ route: '/(app)/scadenze', label: m.nav_due },
			{ route: '/(app)/banca', label: m.nav_bank },
			{ route: '/(app)/cassa', label: m.nav_cash },
			{ route: '/(app)/pratiche', label: m.nav_practices },
			{ route: '/(app)/incassi-sezioni', label: m.nav_section_revenue }
		]
	},
	{
		label: m.nav_projects,
		tabs: [
			{ route: '/(app)/progetti', label: m.nav_projects },
			{ route: '/(app)/cose-da-fare', label: m.nav_my_tasks }
		]
	},
	{ label: m.nav_exports, tabs: [{ route: '/(app)/esportazioni', label: m.nav_exports }] },
	{
		label: m.nav_settings,
		tabs: [
			{ route: '/(app)/impostazioni/organizzazione', label: m.nav_organization },
			{ route: '/(app)/impostazioni/registrazione', label: m.nav_family_signup },
			{ route: '/(app)/impostazioni/campi', label: m.nav_fields },
			{ route: '/(app)/impostazioni/tesseramento', label: m.nav_membership },
			{ route: '/(app)/impostazioni/regole', label: m.nav_rules },
			{ route: '/(app)/impostazioni/modelli', label: m.nav_templates },
			{ route: '/(app)/impostazioni/informative', label: m.nav_notices },
			{ route: '/(app)/impostazioni/entrate', label: m.nav_revenue },
			{ route: '/(app)/impostazioni/metodi-pagamento', label: m.pm_title },
			{ route: '/(app)/impostazioni/ruoli', label: m.nav_roles },
			{ route: '/(app)/impostazioni/promemoria', label: m.nav_reminders },
			{ route: '/(app)/impostazioni/email-inviate', label: m.nav_sent_emails },
			{ route: '/(app)/impostazioni/configurazione', label: m.nav_config, advanced: true },
			{ route: '/(app)/impostazioni/import', label: m.nav_import, advanced: true },
			{ route: '/(app)/impostazioni/domini', label: m.nav_domains, advanced: true },
			{ route: '/(app)/impostazioni/widget', label: m.nav_widgets, advanced: true },
			{ route: '/(app)/impostazioni/webhook', label: m.nav_webhooks, advanced: true },
			{ route: '/(app)/impostazioni/api', label: m.nav_api_keys, advanced: true },
			{ route: '/(app)/impostazioni/rete', label: m.nav_network, advanced: true }
		]
	}
];

/** Le schede visibili di una voce, con questi moduli nascosti. */
export const visibleTabs = (tabs: Tab[], hidden: string[]) =>
	tabs.filter((t) => shown(t.route, hidden));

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
