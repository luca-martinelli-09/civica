import ArchiveIcon from '@lucide/svelte/icons/archive';
import BadgeCheckIcon from '@lucide/svelte/icons/badge-check';
import CakeIcon from '@lucide/svelte/icons/cake';
import CalendarPlusIcon from '@lucide/svelte/icons/calendar-plus';
import CalendarClockIcon from '@lucide/svelte/icons/calendar-clock';
import ClipboardCheckIcon from '@lucide/svelte/icons/clipboard-check';
import HistoryIcon from '@lucide/svelte/icons/file-clock';
import IdCardIcon from '@lucide/svelte/icons/id-card';
import LayersIcon from '@lucide/svelte/icons/layers';
import MailXIcon from '@lucide/svelte/icons/mail-x';
import MapPinIcon from '@lucide/svelte/icons/map-pin';
import PhoneOffIcon from '@lucide/svelte/icons/phone-off';
import ShapesIcon from '@lucide/svelte/icons/shapes';
import ShieldCheckIcon from '@lucide/svelte/icons/shield-check';
import ShieldXIcon from '@lucide/svelte/icons/shield-x';
import SlidersHorizontalIcon from '@lucide/svelte/icons/sliders-horizontal';
import TagIcon from '@lucide/svelte/icons/tag';
import UsersIcon from '@lucide/svelte/icons/users';
import WalletIcon from '@lucide/svelte/icons/wallet';
import type { Schemas } from '#lib/api.js';
import { emptyParams, NONE, type FilterField } from '#lib/filters.js';
import { categoryName } from '#lib/membership.js';
import { kindName } from '#lib/notices.js';
import { m } from '#lib/paraglide/messages.js';

/** Ciò che serve per le scelte dei filtri, caricato con la pagina (vuoto senza permesso). */
export type FilterData = {
	members: Schemas['Member'][];
	types: Schemas['MembershipType'][];
	offers: Schemas['Offer'][];
	groups: Schemas['StandingGroup'][];
	kinds: Schemas['ConsentKind'][];
	fieldGroups: Schemas['FieldGroup'][];
	lists: Schemas['OptionList'][];
	cities: string[];
	/** I tag delle persone in uso. */
	tags: Schemas['TagCount'][];
	/** L'elenco è quello delle persone: c'è anche il filtro delle archiviate. */
	persons: boolean;
};

/** Il prefisso dei campi personalizzati nell'indirizzo: `cf_<chiave>`. */
const CF = 'cf_';

/** I campi personalizzati che si filtrano: a scelta e sì/no, comuni a tutti. */
const filterable = (d: FilterData) =>
	d.fieldGroups.flatMap((g) =>
		g.fields.filter(
			(f) =>
				f.active &&
				f.privacy_class !== 'special' &&
				(f.type === 'choice' || f.type === 'multi_choice' || f.type === 'boolean')
		)
	);

const unique = <T>(items: [string, T][]) => [...new Map(items).entries()];

/** I campi del Filtro dell'anagrafica, a gruppi. */
export function partyFields(d: FilterData): FilterField[] {
	const g = {
		who: m.parties_filter_group_who(),
		members: m.person_tab_membership(),
		activities: m.nav_activities(),
		money: m.person_tab_payments(),
		privacy: m.consents_title(),
		dates: m.parties_filter_group_dates(),
		custom: m.person_tab_custom()
	};
	const active = d.members.filter((x) => !x.ended_on);
	const yesNo = [
		{ value: 'true', label: m.filters_yes() },
		{ value: 'false', label: m.filters_no() }
	];
	const kinds = d.kinds
		.filter((k) => !k.archived)
		.map((k) => ({ value: k.code, label: kindName(d.kinds, k.code) }));
	const fields: FilterField[] = [
		{
			key: 'tipo',
			label: m.parties_kind(),
			icon: ShapesIcon,
			group: g.who,
			kind: 'select',
			options: [
				{ value: 'persone', label: m.nav_people() },
				{ value: 'organizzazioni', label: m.nav_organizations() }
			]
		},
		{
			key: 'eta',
			label: m.parties_filter_age(),
			icon: CakeIcon,
			group: g.who,
			kind: 'select',
			nullable: true,
			options: [
				{ value: 'minorenni', label: m.parties_filter_minors() },
				{ value: 'maggiorenni', label: m.parties_filter_adults() }
			]
		},
		...(d.cities.length > 0
			? [
					{
						key: 'comune',
						label: m.people_city(),
						icon: MapPinIcon,
						group: g.who,
						kind: 'select' as const,
						nullable: true,
						options: d.cities.map((c) => ({ value: c, label: c }))
					}
				]
			: []),
		...(d.tags.length > 0
			? [
					{
						key: 'tag',
						label: m.parties_filter_tag(),
						icon: TagIcon,
						group: g.who,
						kind: 'select' as const,
						nullable: true,
						options: d.tags.map((t) => ({ value: t.tag, label: `${t.tag} (${t.people})` }))
					}
				]
			: []),
		...(d.persons
			? [
					{
						key: 'archiviate',
						label: m.parties_filter_archived(),
						icon: ArchiveIcon,
						group: g.who,
						kind: 'bool' as const
					},
					{
						key: 'revisione_dati',
						label: m.parties_filter_data_review(),
						icon: ClipboardCheckIcon,
						group: g.privacy,
						kind: 'bool' as const
					}
				]
			: []),
		{
			key: 'senza_email',
			label: m.parties_filter_no_email(),
			icon: MailXIcon,
			group: g.who,
			kind: 'bool'
		},
		{
			key: 'senza_telefono',
			label: m.parties_filter_no_phone(),
			icon: PhoneOffIcon,
			group: g.who,
			kind: 'bool'
		},
		{
			key: 'socio',
			label: m.parties_filter_member(),
			icon: IdCardIcon,
			group: g.members,
			kind: 'bool'
		},
		...(active.length > 0
			? [
					{
						key: 'stato_socio',
						label: m.members_status(),
						icon: BadgeCheckIcon,
						group: g.members,
						kind: 'select' as const,
						nullable: true,
						options: unique(
							active.flatMap((x) =>
								x.status_code ? [[x.status_code, x.status_label ?? x.status_code]] : []
							)
						).map(([value, label]) => ({ value, label }))
					},
					{
						key: 'categoria',
						label: m.members_category(),
						icon: LayersIcon,
						group: g.members,
						kind: 'select' as const,
						nullable: true,
						options: unique(
							active.map((x) => [
								x.category,
								categoryName(d.types, x.category, x.membership_type_id)
							])
						).map(([value, label]) => ({ value, label }))
					}
				]
			: []),
		...(d.offers.length > 0
			? [
					{
						key: 'attivita',
						label: m.parties_filter_offer(),
						icon: CalendarClockIcon,
						group: g.activities,
						kind: 'select' as const,
						nullable: true,
						options: d.offers
							.filter((o) => o.status !== 'archived')
							.map((o) => ({ value: o.id, label: o.name }))
					}
				]
			: []),
		...(d.groups.length > 0
			? [
					{
						key: 'gruppo',
						label: m.parties_filter_group(),
						icon: UsersIcon,
						group: g.activities,
						kind: 'select' as const,
						nullable: true,
						options: d.groups.filter((x) => x.active).map((x) => ({ value: x.id, label: x.name }))
					}
				]
			: []),
		{
			key: 'da_pagare',
			label: m.parties_filter_balance(),
			icon: WalletIcon,
			group: g.money,
			kind: 'bool'
		},
		...(kinds.length > 0
			? [
					{
						key: 'consenso',
						label: m.parties_filter_consent_given(),
						icon: ShieldCheckIcon,
						group: g.privacy,
						kind: 'select' as const,
						options: kinds
					},
					{
						key: 'senza_consenso',
						label: m.parties_filter_consent_missing(),
						icon: ShieldXIcon,
						group: g.privacy,
						kind: 'select' as const,
						options: kinds
					}
				]
			: []),
		{
			key: 'inserito',
			label: m.parties_filter_created(),
			icon: CalendarPlusIcon,
			group: g.dates,
			kind: 'date-range',
			params: ['inserito_dal', 'inserito_al']
		},
		{
			key: 'modificato',
			label: m.parties_filter_changed(),
			icon: HistoryIcon,
			group: g.dates,
			kind: 'date-range',
			params: ['modificato_dal', 'modificato_al']
		}
	];
	for (const f of filterable(d)) {
		const list = d.lists.find((l) => l.id === f.option_list_id);
		fields.push({
			key: `${CF}${f.key}`,
			label: f.label,
			icon: f.type === 'boolean' ? SlidersHorizontalIcon : TagIcon,
			group: g.custom,
			kind: 'select',
			nullable: true,
			options:
				f.type === 'boolean'
					? yesNo
					: (list?.items ?? [])
							.filter((i) => i.active !== false)
							.map((i) => ({ value: i.code, label: i.label }))
		});
	}
	return fields;
}

/** Dall'indirizzo della pagina ai parametri dell'API dei filtri (comuni ai tre elenchi). */
export function apiFilters(url: URL): URLSearchParams {
	const q = url.searchParams;
	const out = new URLSearchParams();
	const copy = (from: string, to: string, map = (v: string) => v) => {
		const v = q.get(from);
		if (v) out.set(to, map(v));
	};
	const bool = (v: string) => (v === '1' ? 'true' : 'false');
	copy('q', 'q');
	copy('eta', 'age', (v) => ({ minorenni: 'minor', maggiorenni: 'adult' })[v] ?? v);
	copy('comune', 'city');
	copy('tag', 'tag');
	// solo l'elenco delle persone ha le archiviate
	if (q.get('tipo') === 'persone' && q.get('archiviate') === '1') out.set('archived', 'true');
	copy('senza_email', 'without_email', bool);
	copy('senza_telefono', 'without_phone', bool);
	if (q.get('tipo') === 'persone') copy('revisione_dati', 'data_review_open', bool);
	copy('socio', 'member', bool);
	copy('stato_socio', 'member_status');
	copy('categoria', 'member_category');
	copy('attivita', 'offer');
	copy('gruppo', 'group');
	copy('da_pagare', 'balance_due', bool);
	copy('consenso', 'consent_given');
	copy('senza_consenso', 'consent_missing');
	copy('inserito_dal', 'created_from');
	copy('inserito_al', 'created_to');
	copy('modificato_dal', 'changed_from');
	copy('modificato_al', 'changed_to');
	const custom = [...q.entries()]
		.filter(([k, v]) => k.startsWith(CF) && v)
		.map(([k, v]) => `${k.slice(CF.length)}:${v === NONE ? '' : v}`);
	if (custom.length) out.set('custom', custom.join(','));
	return emptyParams(out);
}
