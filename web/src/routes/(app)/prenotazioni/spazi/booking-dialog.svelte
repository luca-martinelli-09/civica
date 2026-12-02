<script lang="ts">
	import ArrowDownIcon from '@lucide/svelte/icons/arrow-down';
	import ArrowUpIcon from '@lucide/svelte/icons/arrow-up';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import SearchChoice from '#lib/components/app/search-choice.svelte';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import FormBuilder from '#lib/components/participation/form-builder.svelte';
	import { emptyForm, withKeys } from '#lib/participation.js';
	import { slug } from '#lib/slug.js';
	import { dayName } from '#lib/weekdays.js';
	import { payMethods, spaceKinds, spaceStatusItems } from '#lib/booking.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import PeriodDialog from './period-dialog.svelte';

	/** Prenotabilità di uno spazio: chi prenota, posti, orari di apertura, regole e tariffe per fascia. */
	let { space = $bindable() }: { space: Schemas['Space'] | null } = $props();

	const KEYS = ['mo', 'tu', 'we', 'th', 'fr', 'sa', 'su'];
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
	/** La condizione che il dialogo sa scrivere: iscritti a un'offerta. Le altre restano com'erano. */
	const enrolledIn = (c: unknown): string | null => {
		const x = c as { field?: string; op?: string; value?: unknown } | null;
		return x?.field === 'person.enrolled_offers' &&
			x.op === 'contains' &&
			typeof x.value === 'string'
			? x.value
			: null;
	};
	let open = $state(false);
	// come appare: stato, tipologia (solo per mostrarlo), descrizione, luogo e tag
	let info = $state({ status: 'draft', kind: 'room', description: '', location: '', tags: '' });
	let party = $state({ min: null as number | null, max: null as number | null });
	let days = $state<Day[]>([]);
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
		running: false
	});
	let rates = $state<RateRow[]>([]);
	let participation = $state(emptyForm());
	let access = $state({ who: 'registered', enrolledIn: '', other: null as unknown });
	let shared = $state<number | null>(null);
	let priceList = $state('');
	let periods = $state<Schemas['SpacePeriod'][]>([]);
	let holidays = $state(false);
	let perPerson = $state(false);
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
	let lists = $state<Schemas['PriceList'][]>([]);
	let offers = $state<Schemas['Offer'][]>([]);

	$effect(() => {
		if (!space) return;
		const id = space.id;
		if (offers.length === 0) api<Schemas['Offer'][]>('/offers').then((list) => (offers = list));
		api<Schemas['PriceList'][]>('/price-lists').then((list) => (lists = list));
		api<Schemas['BookingSettings']>(`/spaces/${id}/booking-settings`).then((s) => {
			const hours = (s.opening_hours ?? {}) as Record<string, [string, string][]>;
			info = {
				status: s.status ?? 'draft',
				kind: s.kind ?? 'room',
				description: s.description ?? '',
				location: s.location ?? '',
				tags: (s.tags ?? []).join(', ')
			};
			party = { min: s.party_min ?? null, max: s.party_max ?? null };
			days = KEYS.map((k) => ({
				open: !!hours[k]?.length,
				bands: hours[k]?.length
					? hours[k].map(([from, to]) => ({ from, to }))
					: [{ from: '16:00', to: '22:00' }]
			}));
			rules = {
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
			};
			participation = s.form ?? emptyForm();
			const known = enrolledIn(s.condition);
			access = {
				who: s.access ?? 'registered',
				enrolledIn: known ?? '',
				other: s.condition && known === null ? s.condition : null
			};
			shared = s.shared_capacity ?? null;
			priceList = s.price_list ?? '';
			periods = s.periods ?? [];
			holidays = s.closed_on_holidays ?? false;
			perPerson = s.codes_per_person ?? false;
			rates = (s.rates ?? []).map((r) => ({
				label: r.label,
				mode: r.pricing_mode,
				euros: r.amount_cents / 100,
				from: r.from_time?.slice(0, 5) ?? '',
				to: r.to_time?.slice(0, 5) ?? '',
				members: isMembers(r.condition),
				other: isMembers(r.condition) ? null : (r.condition ?? null),
				formula: r.formula ?? '',
				cap: r.max_amount_cents != null ? r.max_amount_cents / 100 : null
			}));
			open = true;
		});
	});
	$effect(() => {
		if (!open) space = null;
	});

	const save = () =>
		api(`/spaces/${space!.id}/booking-settings`, {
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

<FormDialog bind:open title={m.booking_settings_title({ name: space?.name ?? '' })} onsubmit={save}>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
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
		<Field.Field>
			<Field.FieldLabel for="bk-description">{m.space_description()}</Field.FieldLabel>
			<Textarea id="bk-description" rows={3} bind:value={info.description} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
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
		<div class="grid gap-4 sm:grid-cols-2">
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
					items={offers.flatMap((o) =>
						o.code ? [{ value: o.code, label: o.name, hint: o.code }] : []
					)}
					bind:value={access.enrolledIn}
				/>
			</Field.Field>
		</div>
		<Field.FieldDescription>{m.booking_settings_access_hint()}</Field.FieldDescription>
		<div class="grid grid-cols-2 gap-4 sm:grid-cols-3">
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
		<Field.FieldDescription>{m.booking_settings_shared_hint()}</Field.FieldDescription>
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.booking_settings_hours()}</Field.FieldLegend>
			{#each days as d, i (i)}
				<div class="grid grid-cols-[6rem_1fr] items-start gap-2">
					<label class="flex min-h-11 items-center gap-2 text-sm">
						<Checkbox bind:checked={d.open} />
						{dayName(i)}
					</label>
					<div class="flex flex-col gap-2">
						{#each d.bands as b, j (j)}
							<div class="grid grid-cols-[1fr_1fr_2.75rem] items-center gap-2">
								<Input
									type="time"
									aria-label={`${dayName(i)} ${m.spaces_close_from()}`}
									disabled={!d.open}
									required={d.open}
									bind:value={b.from}
								/>
								<Input
									type="time"
									aria-label={`${dayName(i)} ${m.spaces_close_to()}`}
									disabled={!d.open}
									required={d.open}
									bind:value={b.to}
								/>
								{#if j > 0}
									<Button
										variant="ghost"
										size="icon"
										aria-label={m.booking_settings_band_remove()}
										disabled={!d.open}
										onclick={() => d.bands.splice(j, 1)}
									>
										<XIcon />
									</Button>
								{/if}
							</div>
						{/each}
						{#if d.open}
							<Button
								variant="ghost"
								size="sm"
								class="self-start"
								onclick={() => d.bands.push({ from: '', to: '' })}
							>
								<PlusIcon data-icon="inline-start" />
								{m.booking_settings_band_add()}
							</Button>
						{/if}
					</div>
				</div>
			{/each}
		</Field.FieldSet>
		<Field.Field orientation="horizontal">
			<Switch id="bk-holidays" bind:checked={holidays} />
			<Field.FieldLabel for="bk-holidays">{m.booking_settings_holidays()}</Field.FieldLabel>
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Switch id="bk-per-person-codes" bind:checked={perPerson} />
			<Field.FieldLabel for="bk-per-person-codes"
				>{m.booking_settings_per_person_codes()}</Field.FieldLabel
			>
		</Field.Field>
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.period_title()}</Field.FieldLegend>
			<Field.FieldDescription>{m.period_hint()}</Field.FieldDescription>
			{#if periods.length}
				<ul class="flex flex-col divide-y rounded-md border">
					{#each periods as p, i (p.code)}
						<li class="flex flex-wrap items-center gap-2 px-2 py-1.5 text-sm">
							<Button
								variant="ghost"
								size="icon"
								aria-label={m.period_up()}
								disabled={i === 0}
								onclick={() => movePeriod(i, -1)}
							>
								<ArrowUpIcon />
							</Button>
							<Button
								variant="ghost"
								size="icon"
								aria-label={m.period_down()}
								disabled={i === periods.length - 1}
								onclick={() => movePeriod(i, 1)}
							>
								<ArrowDownIcon />
							</Button>
							<Badge variant={p.kind === 'open' ? 'secondary' : 'outline'}>
								{p.kind === 'open' ? m.period_kind_open() : m.period_kind_closed()}
							</Badge>
							<span class="flex-1">
								{p.name} · {shortDate(p.starts_on, !!p.yearly)} – {shortDate(
									p.ends_on,
									!!p.yearly
								)}{p.yearly ? ` · ${m.period_yearly()}` : ''}
							</span>
							<Button
								variant="ghost"
								size="icon"
								aria-label={m.edit()}
								onclick={() => editPeriod(i)}
							>
								<PencilIcon />
							</Button>
							<Button
								variant="ghost"
								size="icon"
								aria-label={m.events_remove()}
								onclick={() => periods.splice(i, 1)}
							>
								<XIcon />
							</Button>
						</li>
					{/each}
				</ul>
			{/if}
			<div class="flex flex-wrap gap-2">
				<Button variant="outline" size="sm" onclick={() => editPeriod(null, 'open')}>
					<PlusIcon data-icon="inline-start" />
					{m.period_add_open()}
				</Button>
				<Button variant="outline" size="sm" onclick={() => editPeriod(null, 'closed')}>
					<PlusIcon data-icon="inline-start" />
					{m.period_add_closed()}
				</Button>
			</div>
		</Field.FieldSet>
		<div class="grid grid-cols-2 items-end gap-4 sm:grid-cols-5">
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
				<Field.FieldLabel for="bk-cancel">{m.booking_settings_cancel()}</Field.FieldLabel>
				<Input id="bk-cancel" type="number" min="0" bind:value={rules.cancel_hours} />
			</Field.Field>
		</div>
		<div class="grid gap-4 sm:grid-cols-2">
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
				{#if rules.run_pricing === 'formula'}
					<Input
						id="bk-run-formula"
						class="font-mono"
						aria-label={m.booking_settings_formula()}
						placeholder="base * (0.9 if booking.slots >= 3 else 1)"
						value={rules.run_formula ?? ''}
						oninput={(e) => (rules.run_formula = e.currentTarget.value)}
					/>
					<Field.FieldDescription>{m.booking_settings_run_formula_hint()}</Field.FieldDescription>
				{/if}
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
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.booking_settings_methods()}</Field.FieldLegend>
			<div class="flex flex-wrap gap-x-6">
				{#each ['online', 'on_site'] as x (x)}
					<label class="flex min-h-11 items-center gap-2 text-sm">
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
		<Field.Field orientation="horizontal">
			<Field.FieldLabel for="bk-waitlist">{m.booking_settings_waitlist()}</Field.FieldLabel>
			<Switch id="bk-waitlist" bind:checked={rules.waitlist} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-3">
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
				<Field.FieldLabel for="bk-min-advance">{m.booking_settings_min_advance()}</Field.FieldLabel>
				<Input id="bk-min-advance" type="number" min="0" bind:value={rules.min_advance_hours} />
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
		</div>
		<Field.FieldDescription>{m.booking_settings_rules_hint()}</Field.FieldDescription>
		<Field.Field orientation="horizontal">
			<Field.FieldLabel for="bk-running">{m.booking_settings_running()}</Field.FieldLabel>
			<Switch id="bk-running" bind:checked={rules.running} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="bk-price-list">{m.booking_settings_price_list()}</Field.FieldLabel>
			<Choice
				id="bk-price-list"
				items={[
					{ value: '', label: m.booking_settings_price_list_none() },
					...lists.map((l) => ({ value: l.code, label: l.name }))
				]}
				bind:value={priceList}
			/>
			<Field.FieldDescription>{m.booking_settings_price_list_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.booking_settings_rates()}</Field.FieldLegend>
			<Field.FieldDescription>{m.booking_settings_rates_hint()}</Field.FieldDescription>
			{#each rates as r, i (i)}
				<div
					class="grid grid-cols-2 gap-2 rounded-md border p-2 sm:grid-cols-[1fr_8rem_6rem_auto_auto]"
				>
					<Input
						aria-label={m.org_name()}
						placeholder={m.org_name()}
						required
						bind:value={r.label}
					/>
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
						required
						bind:value={r.euros}
					/>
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
					<Input type="time" aria-label={m.booking_settings_rate_from()} bind:value={r.from} />
					<Input type="time" aria-label={m.booking_settings_rate_to()} bind:value={r.to} />
					{#if r.mode === 'formula'}
						<Input
							class="col-span-2 font-mono sm:col-span-4"
							aria-label={m.booking_settings_formula()}
							placeholder="base + max(0, booking.people - 4) * 500"
							required
							bind:value={r.formula}
						/>
					{/if}
					<label class="flex min-h-11 items-center gap-2 text-sm">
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
			<Button variant="ghost" size="sm" class="self-start" onclick={() => rates.push(newRate())}>
				<PlusIcon data-icon="inline-start" />
				{m.booking_settings_rate_add()}
			</Button>
		</Field.FieldSet>
		<FormBuilder id="bk-form" bind:form={participation} />
	</Field.FieldGroup>
</FormDialog>

<PeriodDialog
	bind:open={periodOpen}
	period={periodAt === null ? null : periods[periodAt]}
	kind={periodKind}
	shared={!!shared}
	{lists}
	onsave={savePeriod}
/>
