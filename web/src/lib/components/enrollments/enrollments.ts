import { toCents } from '#lib/revenue.js';
import { m } from '#lib/paraglide/messages.js';
import { time } from '#lib/format.js';
import { dayName, daysOf } from '#lib/weekdays.js';

/** Gli stati del filtro «Stato», raggruppati come li legge la segreteria. */
export const STATUS_GROUPS: Record<string, string[]> = {
	active: ['active', 'trial', 'suspended'],
	pending: ['pending_approval', 'pending_payment', 'pending_signature'],
	waitlist: ['waitlisted', 'place_offered'],
	ended: ['withdrawn', 'rejected', 'transferred', 'completed']
};

export const statusGroupLabels = (): Record<string, string> => ({
	active: m.enrolled_seg_active(),
	pending: m.enrolled_seg_pending(),
	waitlist: m.enrolled_seg_waitlist(),
	ended: m.enrolled_seg_ended()
});

/** Iscrizione ancora in corso (non ritirata, rifiutata o trasferita). */
export const alive = (status: string) => !STATUS_GROUPS.ended.includes(status);

export const statusVariant = (s: string) =>
	s === 'active'
		? 'secondary'
		: s === 'waitlisted' || s.startsWith('pending')
			? 'default'
			: 'outline';

export const channelLabels = (): Record<string, string> => ({
	online: m.enrollments_channel_online(),
	desk: m.enrollments_channel_desk(),
	import: m.enrollments_channel_import()
});

export const missingLabels = (): Record<string, string> => ({
	certificate: m.enrolled_missing_certificate(),
	consents: m.enrolled_missing_consents(),
	kit: m.enrolled_missing_kit(),
	signature: m.enrolled_missing_signature()
});

/** I giorni della settimana del filtro, dal lunedì (1) alla domenica (7). */
export const weekdayOptions = () =>
	[1, 2, 3, 4, 5, 6, 7].map((d) => ({ value: String(d), label: dayName(d - 1) }));

type Lesson = {
	lesson_at?: string | null;
	lesson_minutes?: number | null;
	lesson_rrule?: string | null;
	weekdays: number[];
};

/** «lun 16:00 · 30 min» per l'assegnazione, o i giorni degli orari dell'offerta. */
export function lessonText(r: Lesson): string {
	if (r.lesson_at) {
		const days = daysOf(r.lesson_rrule);
		const day = days.length ? days.join(', ') : dayName((new Date(r.lesson_at).getDay() + 6) % 7);
		const minutes = r.lesson_minutes
			? ` · ${m.enrolled_minutes({ minutes: r.lesson_minutes })}`
			: '';
		return `${day} ${time(r.lesson_at)}${minutes}`;
	}
	// senza l'orario restano i giorni: per esteso, «mar» da solo non si legge
	return r.weekdays.map((d) => dayName(d - 1, 'long')).join(', ');
}

import BabyIcon from '@lucide/svelte/icons/baby';
import BadgeCheckIcon from '@lucide/svelte/icons/badge-check';
import CalendarIcon from '@lucide/svelte/icons/calendar';
import CalendarDaysIcon from '@lucide/svelte/icons/calendar-days';
import CircleDotIcon from '@lucide/svelte/icons/circle-dot';
import EuroIcon from '@lucide/svelte/icons/euro';
import GlobeIcon from '@lucide/svelte/icons/globe';
import GraduationCapIcon from '@lucide/svelte/icons/graduation-cap';
import ListChecksIcon from '@lucide/svelte/icons/list-checks';
import MapPinIcon from '@lucide/svelte/icons/map-pin';
import PuzzleIcon from '@lucide/svelte/icons/puzzle';
import TagIcon from '@lucide/svelte/icons/tag';
import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
import WalletIcon from '@lucide/svelte/icons/wallet';
import {
	emptyParams,
	NONE,
	passes,
	type FilterField,
	type FilterOption,
	type Params
} from '#lib/filters.js';

const opts = (labels: Record<string, string>): FilterOption[] =>
	Object.entries(labels).map(([value, label]) => ({ value, label }));

/**
 * I campi del Filtro delle iscrizioni, uguali in Iscritti e nell'offerta; le opzioni che vengono
 * dai dati (insegnanti, scelte, categorie, comuni) le passa chi chiama.
 */
export function enrollmentFields(o: {
	teachers: FilterOption[];
	categories: string[];
	cities: string[];
	statusDefault?: string;
}): FilterField[] {
	const g = {
		enrollment: m.enrolled_group_enrollment(),
		lessons: m.enrolled_group_lessons(),
		payments: m.enrolled_group_payments(),
		person: m.enrolled_group_person()
	};
	const fields: FilterField[] = [
		{
			key: 'stato',
			label: m.enrolled_status(),
			icon: CircleDotIcon,
			group: g.enrollment,
			kind: 'select',
			// con un valore predefinito, «Tutte» (`tutti`) toglie il filtro senza tornare al predefinito
			options: [
				...opts(statusGroupLabels()),
				...(o.statusDefault ? [{ value: 'tutti', label: m.enrolled_seg_all() }] : [])
			],
			...(o.statusDefault ? { default: [o.statusDefault] } : {})
		},
		{
			key: 'canale',
			label: m.enrolled_channel(),
			icon: GlobeIcon,
			group: g.enrollment,
			kind: 'select',
			options: opts(channelLabels())
		},
		{
			key: 'iscritto',
			label: m.enrolled_col_since(),
			icon: CalendarIcon,
			group: g.enrollment,
			kind: 'date-range',
			params: ['dal', 'al']
		},
		...(o.teachers.length
			? [
					{
						key: 'insegnante',
						label: m.enrolled_teacher(),
						icon: GraduationCapIcon,
						group: g.lessons,
						kind: 'select',
						nullable: true,
						options: o.teachers
					} satisfies FilterField
				]
			: []),
		{
			key: 'giorno',
			label: m.enrolled_weekday(),
			icon: CalendarDaysIcon,
			group: g.lessons,
			kind: 'select',
			nullable: true,
			options: weekdayOptions()
		},
		{
			key: 'pagamento',
			label: m.enrolled_payment(),
			icon: WalletIcon,
			group: g.payments,
			kind: 'select',
			options: opts({
				settled: m.enrolled_pay_settled(),
				open: m.enrolled_pay_open(),
				overdue: m.enrolled_pay_overdue()
			})
		},
		{
			key: 'residuo',
			label: m.pay_sum_open(),
			icon: EuroIcon,
			group: g.payments,
			kind: 'amount-range'
		},
		{
			key: 'minorenne',
			label: m.enrolled_minor(),
			icon: BabyIcon,
			group: g.person,
			kind: 'bool'
		},
		{
			key: 'socio',
			label: m.enrolled_member(),
			icon: BadgeCheckIcon,
			group: g.person,
			kind: 'bool'
		},
		{
			key: 'manca',
			label: m.enrolled_missing(),
			icon: TriangleAlertIcon,
			group: g.person,
			kind: 'select',
			nullable: true,
			options: opts(missingLabels())
		}
	];
	if (o.categories.length)
		fields.push({
			key: 'categoria',
			label: m.enrolled_category(),
			icon: TagIcon,
			group: g.person,
			kind: 'select',
			nullable: true,
			options: o.categories.map((c) => ({ value: c, label: c }))
		});
	if (o.cities.length)
		fields.push({
			key: 'comune',
			label: m.enrolled_city(),
			icon: MapPinIcon,
			group: g.person,
			kind: 'select',
			nullable: true,
			options: o.cities.map((c) => ({ value: c, label: c }))
		});
	return fields;
}

/** Un'opzione di un'offerta con le sue scelte, per i filtri (da `/enrollments/facets` o dall'offerta). */
type OptionFacet = {
	id?: string | null;
	label: string;
	offer_name?: string;
	choices: { id?: string | null; label: string }[];
};
/** Un add-on proposto: l'offerta add-on e il suo nome. */
type AddonFacet = { addon_offer_id: string; name: string; offer_name?: string };

// i campi delle opzioni nell'indirizzo: più scelte (`scelte_<opzione>`), una sola scelta sì/no
// (`scelta_<scelta>`), un add-on sì/no (`addon_<offerta add-on>`)
const MULTI = 'scelte_';
const SINGLE = 'scelta_';
const ADDON = 'addon_';

/**
 * I campi del gruppo «Opzioni dell'iscrizione»: un'opzione con più scelte è un elenco, con una
 * sola scelta (es. il noleggio) e un add-on sono sì/no. Con `offerName` il nome dell'offerta
 * accanto, per distinguere opzioni di offerte diverse.
 */
export function optionFields(
	options: OptionFacet[],
	addons: AddonFacet[],
	offerName = false
): FilterField[] {
	const group = m.enrolled_group_options();
	const label = (text: string, offer?: string) =>
		offerName && offer ? `${text} · ${offer}` : text;
	const fields = options.flatMap<FilterField>((o) => {
		const choices = o.choices.filter((c) => c.id);
		if (!o.id || choices.length === 0) return [];
		return choices.length === 1
			? [
					{
						key: `${SINGLE}${choices[0].id}`,
						label: label(o.label, o.offer_name),
						icon: ListChecksIcon,
						group,
						kind: 'bool'
					} satisfies FilterField
				]
			: [
					{
						key: `${MULTI}${o.id}`,
						label: label(o.label, o.offer_name),
						icon: ListChecksIcon,
						group,
						kind: 'multi',
						nullable: true,
						options: choices.map((c) => ({ value: c.id!, label: c.label }))
					} satisfies FilterField
				];
	});
	// lo stesso add-on proposto da più offerte è un campo solo
	const seen = new Set<string>();
	for (const a of addons) {
		if (seen.has(a.addon_offer_id)) continue;
		seen.add(a.addon_offer_id);
		fields.push({
			key: `${ADDON}${a.addon_offer_id}`,
			label: a.name,
			icon: PuzzleIcon,
			group,
			kind: 'bool'
		});
	}
	return fields;
}

/** I filtri delle opzioni letti dall'indirizzo. */
function optionFilters(p: Params) {
	const out = {
		groups: [] as string[][],
		/** Le opzioni chieste senza nessuna scelta. */
		none: [] as string[],
		yes: [] as string[],
		no: [] as string[],
		addonsYes: [] as string[],
		addonsNo: [] as string[]
	};
	for (const [key, value] of new URLSearchParams(p.toString())) {
		if (!value) continue;
		if (key.startsWith(MULTI) && value === NONE) out.none.push(key.slice(MULTI.length));
		else if (key.startsWith(MULTI)) out.groups.push(value.split(',').filter(Boolean));
		else if (key.startsWith(SINGLE))
			(value === '1' ? out.yes : out.no).push(key.slice(SINGLE.length));
		else if (key.startsWith(ADDON))
			(value === '1' ? out.addonsYes : out.addonsNo).push(key.slice(ADDON.length));
	}
	return out;
}

/** Euro dell'indirizzo in centesimi; vuoto se non c'è. */
export const cents = (v: string | null) =>
	v && Number.isFinite(Number(v)) ? String(toCents(v)) : '';

/** I parametri dell'API `/enrollments` dai filtri dell'indirizzo (salvo stato, offerta e pagina). */
export function apiParams(p: Params, query: URLSearchParams) {
	const map: [string, string][] = [
		['canale', 'channel'],
		['dal', 'from'],
		['al', 'to'],
		['insegnante', 'teacher'],
		['giorno', 'weekday'],
		['pagamento', 'payment'],
		['manca', 'missing'],
		['categoria', 'category'],
		['comune', 'city']
	];
	for (const [k, api] of map) if (p.get(k)) query.set(api, p.get(k)!);
	for (const [k, api] of [
		['minorenne', 'minor'],
		['socio', 'member']
	])
		if (p.get(k)) query.set(api, p.get(k) === '1' ? 'true' : 'false');
	if (cents(p.get('residuo_da'))) query.set('open_min', cents(p.get('residuo_da')));
	if (cents(p.get('residuo_a'))) query.set('open_max', cents(p.get('residuo_a')));
	const o = optionFilters(p);
	const choices = [...o.groups.flat(), ...o.yes];
	if (choices.length) query.set('choices', choices.join(','));
	if (o.none.length) query.set('empty_options', o.none.join(','));
	if (o.no.length) query.set('no_choices', o.no.join(','));
	if (o.addonsYes.length) query.set('addons', o.addonsYes.join(','));
	if (o.addonsNo.length) query.set('no_addons', o.addonsNo.join(','));
	return emptyParams(query);
}

/** Una riga con quanto serve ai filtri (dell'offerta o di Iscritti). */
type Filterable = {
	status: string;
	channel: string;
	created_at: string;
	choice_ids?: string[];
	/** I nomi degli add-on vivi. */
	addons?: string[];
	teacher_ids: string[];
	weekdays: number[];
	open_cents: number;
	overdue: boolean;
	minor: boolean;
	member: boolean;
	missing: string[];
	participant_category?: string | null;
	city?: string | null;
};

/**
 * I filtri dell'indirizzo provati su una riga già caricata (la tabella dell'offerta); gli add-on
 * della riga sono nomi, `addons` dà il nome di ogni offerta add-on, `options` le scelte di ogni
 * opzione.
 */
export function matches(
	r: Filterable,
	p: Params,
	addons: { offer_id: string; name: string }[] = [],
	options: OptionFacet[] = []
): boolean {
	const get = (k: string) => p.get(k) ?? '';
	const group = STATUS_GROUPS[get('stato')];
	const day = r.created_at.slice(0, 10);
	const pay = get('pagamento');
	const min = cents(p.get('residuo_da'));
	const max = cents(p.get('residuo_a'));
	const flag = (k: string, v: boolean) => !get(k) || (get(k) === '1') === v;
	const o = optionFilters(p);
	const has = (id: string) => !!r.choice_ids?.includes(id);
	const hasAddon = (id: string) => {
		const name = addons.find((a) => a.offer_id === id)?.name;
		return !!name && !!r.addons?.includes(name);
	};
	return (
		o.groups.every((g) => g.some(has)) &&
		o.none.every(
			(id) => !options.find((x) => x.id === id)?.choices.some((c) => !!c.id && has(c.id))
		) &&
		o.yes.every(has) &&
		!o.no.some(has) &&
		o.addonsYes.every(hasAddon) &&
		!o.addonsNo.some(hasAddon) &&
		(!group || group.includes(r.status)) &&
		(!get('canale') || r.channel === get('canale')) &&
		(!get('dal') || day >= get('dal')) &&
		(!get('al') || day <= get('al')) &&
		passes(get('insegnante'), r.teacher_ids) &&
		passes(get('giorno'), r.weekdays.map(String)) &&
		(pay !== 'settled' || r.open_cents === 0) &&
		(pay !== 'open' || r.open_cents > 0) &&
		(pay !== 'overdue' || r.overdue) &&
		(!min || r.open_cents >= Number(min)) &&
		(!max || r.open_cents <= Number(max)) &&
		flag('minorenne', r.minor) &&
		flag('socio', r.member) &&
		passes(get('manca'), r.missing) &&
		passes(get('categoria'), r.participant_category) &&
		passes(get('comune').toLowerCase(), (r.city ?? '').trim().toLowerCase())
	);
}

/** Le opzioni del filtro Insegnante dalle righe: chi è assegnato da solo ha il suo nome. */
export function teacherOptions(
	rows: { teacher_ids: string[]; teacher_name?: string | null }[],
	known: { person_id: string; name: string }[] = []
): FilterOption[] {
	const names = new Map(known.map((t) => [t.person_id, t.name]));
	for (const r of rows)
		if (r.teacher_ids.length === 1 && r.teacher_name) names.set(r.teacher_ids[0], r.teacher_name);
	return [...names]
		.map(([value, label]) => ({ value, label }))
		.sort((a, b) => a.label.localeCompare(b.label));
}

/** I valori distinti e ordinati di un campo testuale delle righe. */
export const distinct = (values: (string | null | undefined)[]) =>
	[...new Set(values.map((v) => v?.trim()).filter((v): v is string => !!v))].sort((a, b) =>
		a.localeCompare(b)
	);
