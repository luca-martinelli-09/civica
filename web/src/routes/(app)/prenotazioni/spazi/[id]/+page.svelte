<script lang="ts">
	import { untrack } from 'svelte';
	import { resolve } from '$app/paths';
	import ArrowUpIcon from '@lucide/svelte/icons/arrow-up';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import SearchChoice from '#lib/components/app/search-choice.svelte';
	import FormBuilder from '#lib/components/participation/form-builder.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { payMethods, spaceKinds, spaceStatusItems } from '#lib/booking.js';
	import { emptyForm, withKeys } from '#lib/participation.js';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { slug } from '#lib/slug.js';
	import PeriodDialog from '../period-dialog.svelte';
	import type { PageProps } from './$types';

	/** Prenotabilità di uno spazio: chi prenota, posti, orari di apertura, regole e tariffe per fascia. */
	let { data }: PageProps = $props();

	const KEYS = ['mo', 'tu', 'we', 'th', 'fr', 'sa', 'su'];
	const dayLong = (i: number) => {
		const name = new Intl.DateTimeFormat(getLocale(), { weekday: 'long' }).format(
			new Date(2024, 0, 1 + i)
		);
		return name.charAt(0).toUpperCase() + name.slice(1);
	};
	type Day = { open: boolean; bands: { from: string; to: string }[] };
	type RateRow = {
		label: string;
		mode: string;
		euros: number;
		from: string;
		to: string;
		members: boolean;
		/** Condizione diversa da "solo soci", scritta nel file di configurazione: resta com'è. */
		other: unknown;
		formula: string;
		cap: number | null;
	};
	const MEMBERS = { field: 'booking.member', op: 'eq', value: true };
	const isMembers = (c: unknown) => JSON.stringify(c) === JSON.stringify(MEMBERS);
	const newRate = (): RateRow => ({
		label: '',
		mode: 'per_slot',
		euros: 0,
		from: '',
		to: '',
		members: false,
		other: null,
		formula: '',
		cap: null
	});
	/** La condizione che la pagina sa scrivere: iscritti a un'offerta. Le altre restano com'erano. */
	const enrolledIn = (c: unknown): string | null => {
		const x = c as { field?: string; op?: string; value?: unknown } | null;
		return x?.field === 'person.enrolled_offers' &&
			x.op === 'contains' &&
			typeof x.value === 'string'
			? x.value
			: null;
	};

	// lo stato del modulo nasce dalle impostazioni caricate e poi vive per conto suo
	const s = untrack(() => data.settings);
	const hours = (s.opening_hours ?? {}) as Record<string, [string, string][]>;
	const known = enrolledIn(s.condition);
	let info = $state({
		status: s.status ?? 'draft',
		kind: s.kind ?? 'room',
		description: s.description ?? '',
		location: s.location ?? '',
		tags: (s.tags ?? []).join(', ')
	});
	let party = $state({ min: s.party_min ?? null, max: s.party_max ?? null });
	let days = $state<Day[]>(
		KEYS.map((k) => ({
			open: !!hours[k]?.length,
			bands: hours[k]?.length
				? hours[k].map(([from, to]) => ({ from, to }))
				: [{ from: '16:00', to: '22:00' }]
		}))
	);
	let rules = $state<Schemas['BookingRules']>({
		slot_minutes: 60,
		hold_minutes: 10,
		advance_days: 30,
		cancel_hours: 24,
		max_slots: 1,
		run_pricing: 'each',
		default_status: 'confirmed',
		payment_methods: ['online'],
		waitlist: false,
		min_advance_hours: 0,
		running: false,
		...s.booking_rules
	});
	let rates = $state<RateRow[]>(
		(s.rates ?? []).map((r) => ({
			label: r.label,
			mode: r.pricing_mode,
			euros: r.amount_cents / 100,
			from: r.from_time?.slice(0, 5) ?? '',
			to: r.to_time?.slice(0, 5) ?? '',
			members: isMembers(r.condition),
			other: isMembers(r.condition) ? null : (r.condition ?? null),
			formula: r.formula ?? '',
			cap: r.max_amount_cents != null ? r.max_amount_cents / 100 : null
		}))
	);
	let participation = $state(s.form ?? emptyForm());
	let access = $state({
		who: s.access ?? 'registered',
		enrolledIn: known ?? '',
		other: (s.condition && known === null ? s.condition : null) as unknown
	});
	let shared = $state<number | null>(s.shared_capacity ?? null);
	let priceList = $state(s.price_list ?? '');
	let periods = $state<Schemas['SpacePeriod'][]>(s.periods ?? []);
	let holidays = $state(s.closed_on_holidays ?? false);
	let perPerson = $state(s.codes_per_person ?? false);

	let periodOpen = $state(false);
	let periodKind = $state<'open' | 'closed'>('open');
	let periodAt = $state<number | null>(null);
	function editPeriod(at: number | null, kind: 'open' | 'closed' = 'open') {
		periodAt = at;
		periodKind = kind;
		periodOpen = true;
	}
	function savePeriod(p: Schemas['SpacePeriod']) {
		if (periodAt === null) {
			let code = p.code;
			for (let n = 2; periods.some((x) => x.code === code); n++) code = `${p.code}-${n}`;
			periods.push({ ...p, code });
		} else periods[periodAt] = { ...p, code: periods[periodAt].code };
	}
	function movePeriod(i: number, by: number) {
		const [p] = periods.splice(i, 1);
		periods.splice(i + by, 0, p);
	}
	const shortDate = (iso: string, yearly: boolean) =>
		new Date(`${iso}T12:00:00`).toLocaleDateString(getLocale(), {
			day: 'numeric',
			month: 'short',
			...(yearly ? {} : { year: 'numeric' })
		});
	const periodColumns: Column<Schemas['SpacePeriod']>[] = [
		{ label: m.org_name(), cell: periodName, primary: true },
		{ label: m.economics_kind(), cell: periodKind_, from: 'lg' },
		{ label: m.period_col_dates(), cell: periodDates }
	];

	const back = resolve('/(app)/prenotazioni/spazi');
	const save = () =>
		api(`/spaces/${data.space.id}/booking-settings`, {
			method: 'PUT',
			body: {
				status: info.status,
				kind: info.kind,
				description: info.description || null,
				location: info.location || null,
				tags: info.tags
					.split(',')
					.map((t) => t.trim())
					.filter(Boolean),
				party_min: party.min || null,
				party_max: party.max || null,
				opening_hours: Object.fromEntries(
					KEYS.flatMap((k, i) =>
						days[i].open ? [[k, days[i].bands.map((b) => [b.from, b.to])]] : []
					)
				) as Schemas['BookingSettings']['opening_hours'],
				booking_rules: rules,
				rates: rates.map((r) => ({
					code: slug(r.label) || 'tariffa',
					label: r.label,
					pricing_mode: r.mode,
					amount_cents: Math.round(r.euros * 100),
					from_time: r.from ? `${r.from}:00` : null,
					to_time: r.to ? `${r.to}:00` : null,
					condition: (r.members ? MEMBERS : r.other) as Schemas['Rate']['condition'],
					formula: r.mode === 'formula' ? r.formula : null,
					max_amount_cents: r.cap ? Math.round(r.cap * 100) : null,
					version: 0
				})),
				form: withKeys(participation),
				access: access.who,
				condition: (access.enrolledIn
					? { field: 'person.enrolled_offers', op: 'contains', value: access.enrolledIn }
					: (access.other ?? null)) as Schemas['BookingSettings']['condition'],
				shared_capacity: shared || null,
				price_list: priceList || null,
				periods,
				closed_on_holidays: holidays,
				codes_per_person: perPerson
			} satisfies Schemas['BookingSettings']
		});
</script>

{#snippet periodName(p: Schemas['SpacePeriod'])}<span class="font-medium">{p.name}</span>{/snippet}
{#snippet periodKind_(p: Schemas['SpacePeriod'])}
	<Badge variant={p.kind === 'open' ? 'secondary' : 'outline'}>
		{p.kind === 'open' ? m.period_kind_open() : m.period_kind_closed()}
	</Badge>
{/snippet}
{#snippet periodDates(p: Schemas['SpacePeriod'])}
	{shortDate(p.starts_on, !!p.yearly)} – {shortDate(p.ends_on, !!p.yearly)}{p.yearly
		? ` · ${m.period_yearly()}`
		: ''}
{/snippet}
{#snippet periodMenu(p: Schemas['SpacePeriod'])}
	{@const i = periods.indexOf(p)}
	<RowMenu
		name={p.name}
		actions={[
			{ label: m.edit(), onselect: () => editPeriod(i) },
			{ label: m.period_up(), disabled: i === 0, onselect: () => movePeriod(i, -1) },
			{
				label: m.period_down(),
				disabled: i === periods.length - 1,
				onselect: () => movePeriod(i, 1)
			},
			{ label: m.events_remove(), onselect: () => periods.splice(i, 1) }
		]}
	/>
{/snippet}

<svelte:head>
	<title>{m.booking_settings_title({ name: data.space.name })} · {m.app_name()}</title>
</svelte:head>

<PageHeader
	back={{ href: back, label: m.nav_bookable() }}
	title={m.booking_settings_title({ name: data.space.name })}
/>

<FormPage sections cancelHref={back} doneHref={back} onsubmit={save}>
	<PageSection title={m.booking_section_general()}>
		<div class="grid max-w-3xl gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="bk-state">{m.space_status()}</Field.FieldLabel>
				<Choice id="bk-state" items={spaceStatusItems(info.kind)} bind:value={info.status} />
				<Field.FieldDescription>{m.space_status_hint()}</Field.FieldDescription>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bk-kind">{m.space_kind()}</Field.FieldLabel>
				<Choice
					id="bk-kind"
					items={Object.entries(spaceKinds).map(([value, label]) => ({ value, label: label() }))}
					bind:value={info.kind}
				/>
			</Field.Field>
		</div>
		<Field.Field class="max-w-3xl">
			<Field.FieldLabel for="bk-description">{m.space_description()}</Field.FieldLabel>
			<Textarea id="bk-description" rows={3} bind:value={info.description} />
		</Field.Field>
		<div class="grid max-w-3xl gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="bk-location">{m.space_location()}</Field.FieldLabel>
				<Input id="bk-location" bind:value={info.location} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bk-tags">{m.space_tags()}</Field.FieldLabel>
				<Input id="bk-tags" autocomplete="off" bind:value={info.tags} />
				<Field.FieldDescription>{m.space_tags_hint()}</Field.FieldDescription>
			</Field.Field>
		</div>
	</PageSection>

	<PageSection title={m.booking_section_access()}>
		{#snippet description()}{m.booking_settings_access_hint()}{/snippet}
		<div class="grid max-w-3xl gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="bk-access">{m.events_access()}</Field.FieldLabel>
				<Choice
					id="bk-access"
					items={[
						{ value: 'public', label: m.events_access_public() },
						{ value: 'registered', label: m.events_access_registered() },
						{ value: 'members', label: m.events_access_members() }
					]}
					bind:value={access.who}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bk-enrolled">{m.events_enrolled_in()}</Field.FieldLabel>
				<SearchChoice
					id="bk-enrolled"
					placeholder={m.events_enrolled_any()}
					items={data.offers.flatMap((o) =>
						o.code ? [{ value: o.code, label: o.name, hint: o.code }] : []
					)}
					bind:value={access.enrolledIn}
				/>
			</Field.Field>
		</div>
	</PageSection>

	<PageSection title={m.booking_section_party()}>
		{#snippet description()}{m.booking_settings_shared_hint()}{/snippet}
		<div class="grid max-w-xl grid-cols-3 gap-4">
			<Field.Field>
				<Field.FieldLabel for="bk-min">{m.booking_settings_party_min()}</Field.FieldLabel>
				<Input id="bk-min" type="number" min="1" bind:value={party.min} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bk-max">{m.booking_settings_party_max()}</Field.FieldLabel>
				<Input id="bk-max" type="number" min="1" bind:value={party.max} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bk-shared">{m.booking_settings_shared()}</Field.FieldLabel>
				<Input id="bk-shared" type="number" min="1" bind:value={shared} />
			</Field.Field>
		</div>
	</PageSection>

	<PageSection title={m.booking_settings_hours()}>
		{#snippet description()}{m.booking_section_hours_hint()}{/snippet}
		<div class="flex max-w-xl flex-col divide-y">
			{#each days as d, i (i)}
				<div class="grid grid-cols-[8.5rem_1fr] items-start gap-x-4 py-1.5">
					<label class="flex h-9 items-center gap-2.5 text-sm font-medium">
						<Checkbox bind:checked={d.open} />
						{dayLong(i)}
					</label>
					{#if d.open}
						<div class="flex flex-col gap-1.5">
							{#each d.bands as b, j (j)}
								<div class="flex items-center gap-2">
									<Input
										type="time"
										class="w-28"
										aria-label={`${dayLong(i)} ${m.spaces_close_from()}`}
										required
										bind:value={b.from}
									/>
									<span class="text-muted-foreground" aria-hidden="true">–</span>
									<Input
										type="time"
										class="w-28"
										aria-label={`${dayLong(i)} ${m.spaces_close_to()}`}
										required
										bind:value={b.to}
									/>
									{#if j > 0}
										<Button
											variant="ghost"
											size="icon"
											aria-label={m.booking_settings_band_remove()}
											onclick={() => d.bands.splice(j, 1)}
										>
											<XIcon />
										</Button>
									{:else}
										<Button
											variant="ghost"
											size="icon"
											aria-label={m.booking_settings_band_add()}
											title={m.booking_settings_band_add()}
											onclick={() => d.bands.push({ from: '', to: '' })}
										>
											<PlusIcon />
										</Button>
									{/if}
								</div>
							{/each}
						</div>
					{:else}
						<span class="flex h-9 items-center text-sm text-muted-foreground">
							{m.booking_closed_day()}
						</span>
					{/if}
				</div>
			{/each}
		</div>
		<Field.FieldGroup class="max-w-3xl">
			<Field.Field orientation="horizontal">
				<Switch id="bk-holidays" bind:checked={holidays} />
				<Field.FieldLabel for="bk-holidays">{m.booking_settings_holidays()}</Field.FieldLabel>
			</Field.Field>
		</Field.FieldGroup>
	</PageSection>

	<PageSection title={m.period_title()}>
		{#snippet description()}{m.period_hint()}{/snippet}
		{#snippet action()}
			<Button variant="outline" size="sm" onclick={() => editPeriod(null, 'open')}>
				<PlusIcon data-icon="inline-start" />
				{m.period_add_open()}
			</Button>
			<Button variant="outline" size="sm" onclick={() => editPeriod(null, 'closed')}>
				<PlusIcon data-icon="inline-start" />
				{m.period_add_closed()}
			</Button>
		{/snippet}
		{#if periods.length}
			<DataTable
				rows={periods}
				key={(p) => p.code}
				name={(p) => p.name}
				label={m.period_title()}
				columns={periodColumns}
				menu={periodMenu}
			/>
		{/if}
	</PageSection>

	<PageSection title={m.booking_section_rules()}>
		{#snippet description()}{m.booking_settings_rules_hint()}{/snippet}
		<div class="grid max-w-5xl grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-4">
			<Field.Field>
				<Field.FieldLabel for="bk-slot">{m.booking_settings_slot()}</Field.FieldLabel>
				<Input id="bk-slot" type="number" min="15" bind:value={rules.slot_minutes} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bk-run">{m.booking_settings_max_slots()}</Field.FieldLabel>
				<Input id="bk-run" type="number" min="1" bind:value={rules.max_slots} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bk-hold">{m.booking_settings_hold()}</Field.FieldLabel>
				<Input id="bk-hold" type="number" min="1" bind:value={rules.hold_minutes} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bk-advance">{m.booking_settings_advance()}</Field.FieldLabel>
				<Input id="bk-advance" type="number" min="1" bind:value={rules.advance_days} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bk-min-advance">{m.booking_settings_min_advance()}</Field.FieldLabel>
				<Input id="bk-min-advance" type="number" min="0" bind:value={rules.min_advance_hours} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bk-cancel">{m.booking_settings_cancel()}</Field.FieldLabel>
				<Input id="bk-cancel" type="number" min="0" bind:value={rules.cancel_hours} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bk-reschedule">{m.booking_settings_reschedule()}</Field.FieldLabel>
				<Input
					id="bk-reschedule"
					type="number"
					min="0"
					placeholder={m.booking_settings_reschedule_off()}
					value={rules.reschedule_hours ?? ''}
					oninput={(e) =>
						(rules.reschedule_hours =
							e.currentTarget.value === '' ? null : Number(e.currentTarget.value))}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bk-per-person"
					>{m.booking_settings_per_person_max()}</Field.FieldLabel
				>
				<Input
					id="bk-per-person"
					type="number"
					min="1"
					placeholder={m.booking_settings_no_limit()}
					value={rules.max_per_person ?? ''}
					oninput={(e) => (rules.max_per_person = Number(e.currentTarget.value) || null)}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bk-status">{m.booking_settings_default_status()}</Field.FieldLabel>
				<Choice
					id="bk-status"
					items={[
						{ value: 'confirmed', label: m.booking_settings_status_confirmed() },
						{ value: 'pending', label: m.booking_settings_status_pending() }
					]}
					bind:value={rules.default_status}
				/>
			</Field.Field>
		</div>
		<Field.FieldGroup class="max-w-3xl">
			<Field.Field orientation="horizontal">
				<Switch id="bk-running" bind:checked={rules.running} />
				<Field.FieldLabel for="bk-running">{m.booking_settings_running()}</Field.FieldLabel>
			</Field.Field>
			<Field.Field orientation="horizontal">
				<Switch id="bk-waitlist" bind:checked={rules.waitlist} />
				<Field.FieldLabel for="bk-waitlist">{m.booking_settings_waitlist()}</Field.FieldLabel>
			</Field.Field>
			<Field.Field orientation="horizontal">
				<Switch id="bk-per-person-codes" bind:checked={perPerson} />
				<Field.FieldLabel for="bk-per-person-codes">
					{m.booking_settings_per_person_codes()}
				</Field.FieldLabel>
			</Field.Field>
		</Field.FieldGroup>
	</PageSection>

	<PageSection title={m.booking_section_payment()}>
		<div class="grid max-w-3xl gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="bk-run-pricing">{m.booking_settings_run_pricing()}</Field.FieldLabel>
				<Choice
					id="bk-run-pricing"
					items={[
						{ value: 'each', label: m.booking_settings_run_each() },
						{ value: 'once', label: m.booking_settings_run_once() },
						{ value: 'formula', label: m.booking_settings_formula() }
					]}
					bind:value={rules.run_pricing}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bk-price-list">{m.booking_settings_price_list()}</Field.FieldLabel>
				<Choice
					id="bk-price-list"
					items={[
						{ value: '', label: m.booking_settings_price_list_none() },
						...data.lists.map((l) => ({ value: l.code, label: l.name }))
					]}
					bind:value={priceList}
				/>
				<Field.FieldDescription>{m.booking_settings_price_list_hint()}</Field.FieldDescription>
			</Field.Field>
		</div>
		{#if rules.run_pricing === 'formula'}
			<Field.Field class="max-w-3xl">
				<Field.FieldLabel for="bk-run-formula">{m.booking_settings_formula()}</Field.FieldLabel>
				<Input
					id="bk-run-formula"
					class="font-mono"
					placeholder="base * (0.9 if booking.slots >= 3 else 1)"
					value={rules.run_formula ?? ''}
					oninput={(e) => (rules.run_formula = e.currentTarget.value)}
				/>
				<Field.FieldDescription>{m.booking_settings_run_formula_hint()}</Field.FieldDescription>
			</Field.Field>
		{/if}
		<Field.FieldSet class="max-w-3xl">
			<Field.FieldLegend variant="label">{m.booking_settings_methods()}</Field.FieldLegend>
			<div class="flex flex-wrap gap-x-6">
				{#each ['online', 'on_site'] as x (x)}
					<label class="flex min-h-9 items-center gap-2 text-sm">
						<Checkbox
							checked={(rules.payment_methods ?? []).includes(x)}
							onCheckedChange={(on) =>
								(rules.payment_methods = on
									? [...(rules.payment_methods ?? []), x]
									: (rules.payment_methods ?? []).filter((y) => y !== x))}
						/>
						{payMethods[x]()}
					</label>
				{/each}
			</div>
			<Field.FieldDescription>{m.booking_settings_methods_hint()}</Field.FieldDescription>
		</Field.FieldSet>
	</PageSection>

	<PageSection title={m.booking_settings_rates()}>
		{#snippet description()}{m.booking_settings_rates_hint()}{/snippet}
		{#snippet action()}
			<Button variant="outline" size="sm" onclick={() => rates.push(newRate())}>
				<PlusIcon data-icon="inline-start" />
				{m.booking_settings_rate_add()}
			</Button>
		{/snippet}
		{#each rates as r, i (i)}
			<div
				class="grid max-w-5xl grid-cols-2 items-center gap-2 rounded-md border p-3 sm:grid-cols-[1fr_9rem_7rem_7rem_7rem_auto_auto]"
			>
				<Input aria-label={m.org_name()} placeholder={m.org_name()} required bind:value={r.label} />
				<Choice
					aria-label={m.booking_settings_mode()}
					items={[
						{ value: 'per_slot', label: m.booking_settings_per_slot() },
						{ value: 'per_person', label: m.booking_settings_per_person() },
						{ value: 'formula', label: m.booking_settings_formula() }
					]}
					bind:value={r.mode}
				/>
				<Input
					type="number"
					min="0"
					step="0.01"
					aria-label={m.invoice_price()}
					placeholder={m.invoice_price()}
					required
					bind:value={r.euros}
				/>
				<Input type="time" aria-label={m.booking_settings_rate_from()} bind:value={r.from} />
				<Input type="time" aria-label={m.booking_settings_rate_to()} bind:value={r.to} />
				<Button
					variant="ghost"
					size="icon"
					aria-label={m.booking_settings_rate_up()}
					disabled={i === 0}
					onclick={() => ([rates[i - 1], rates[i]] = [rates[i], rates[i - 1]])}
				>
					<ArrowUpIcon />
				</Button>
				<Button
					variant="ghost"
					size="icon"
					aria-label={m.booking_settings_rate_remove()}
					onclick={() => rates.splice(i, 1)}
				>
					<Trash2Icon />
				</Button>
				{#if r.mode === 'formula'}
					<Input
						class="col-span-2 font-mono sm:col-span-5"
						aria-label={m.booking_settings_formula()}
						placeholder="base + max(0, booking.people - 4) * 500"
						required
						bind:value={r.formula}
					/>
				{/if}
				<label class="col-span-1 flex min-h-9 items-center gap-2 text-sm sm:col-span-2">
					<Checkbox bind:checked={r.members} />
					{m.booking_settings_members()}
				</label>
				<Input
					type="number"
					min="0"
					step="0.01"
					aria-label={m.booking_settings_cap()}
					placeholder={m.booking_settings_cap()}
					bind:value={r.cap}
				/>
			</div>
		{/each}
	</PageSection>

	<PageSection title={m.pform_title()} class="border-b-0">
		{#snippet description()}{m.pform_hint()}{/snippet}
		<div class="max-w-3xl">
			<FormBuilder id="bk-form" bind:form={participation} />
		</div>
	</PageSection>
</FormPage>

<PeriodDialog
	bind:open={periodOpen}
	period={periodAt === null ? null : periods[periodAt]}
	kind={periodKind}
	shared={!!shared}
	lists={data.lists}
	onsave={savePeriod}
/>
