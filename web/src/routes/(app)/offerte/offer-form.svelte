<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import FormPage from '#lib/components/app/form-page.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { NumberField } from '#lib/components/ui/number-field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import MethodChoice from '#lib/components/app/method-choice.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import type { Crumb } from '#lib/components/app/crumbs.svelte';
	import { isSimple, windowDays, withDays, type EnrollmentWindow } from '#lib/enrollment-window.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';
	import { offerStatus } from './status.js';

	/** Nuova offerta o modifica di una, su una pagina sua. */
	let {
		offer = null,
		types,
		units,
		seasons,
		title,
		crumbs,
		current
	}: {
		title: string;
		crumbs: Crumb[];
		current?: string;
		offer?: Schemas['Offer'] | null;
		types: Schemas['OfferType'][];
		units: Schemas['Unit'][];
		seasons: Schemas['Season'][];
	} = $props();

	const windows = $derived((offer?.enrollment_windows ?? []) as EnrollmentWindow[]);
	// svelte-ignore state_referenced_locally
	let codeTouched = $state(!!offer);
	let form = $state(start());

	function blank() {
		return {
			code: '',
			name: '',
			offer_type_id: '',
			section_id: '',
			season_id: '',
			capacity: '',
			waitlist_enabled: true,
			waitlist_offer_hours: null as number | null,
			requires_approval: false,
			status: 'draft',
			starts_on: '',
			ends_on: '',
			opens_on: '',
			closes_on: '',
			guardian_signature_rule: '',
			payment_methods: [] as string[],
			featured: false,
			price_hidden: false,
			price_label: ''
		};
	}

	// il modulo parte dall'offerta (o vuoto)
	function start() {
		return offer
			? {
					code: offer.code ?? '',
					name: offer.name,
					offer_type_id: offer.offer_type_id ?? '',
					section_id: offer.section_id,
					season_id: offer.season_id ?? '',
					capacity: offer.capacity?.toString() ?? '',
					waitlist_enabled: offer.waitlist_enabled,
					waitlist_offer_hours: offer.waitlist_offer_hours ?? null,
					requires_approval: offer.requires_approval,
					status: offer.status,
					starts_on: offer.starts_on ?? '',
					ends_on: offer.ends_on ?? '',
					...windowDays(windows),
					guardian_signature_rule: offer.guardian_signature_rule ?? '',
					payment_methods: offer.payment_methods,
					featured: offer.featured,
					price_hidden: offer.price_hidden,
					price_label: offer.price_label ?? ''
				}
			: {
					...blank(),
					offer_type_id: types[0]?.id ?? '',
					section_id: units[0]?.id ?? '',
					// una nuova offerta va nella stagione aperta più recente
					season_id: seasons.find((s) => s.status === 'open')?.id ?? ''
				};
	}

	async function save() {
		const { opens_on, closes_on, ...fields } = form;
		const body = {
			...fields,
			capacity: form.capacity ? Number(form.capacity) : null,
			waitlist_offer_hours: form.waitlist_enabled ? form.waitlist_offer_hours || null : null,
			starts_on: form.starts_on || null,
			ends_on: form.ends_on || null,
			guardian_signature_rule: form.guardian_signature_rule || null,
			season_id: form.season_id || null,
			// il contratto descrive le finestre come oggetti liberi, che in TypeScript diventano vuoti
			enrollment_windows: withDays(windows, opens_on, closes_on) as Record<string, never>[]
		} satisfies Schemas['OfferInput'];
		if (offer) return api(`/offers/${offer.id}`, { method: 'PUT', body });
		const { id } = await api<Schemas['Saved']>('/offers', { method: 'POST', body });
		// l'offerta nuova apre la sua scheda, al posto del modulo vuoto
		await goto(resolve('/(app)/offerte/[id]', { id }), { replaceState: true, invalidateAll: true });
	}
</script>

<FormPage
	{title}
	{crumbs}
	{current}
	cancelHref={offer ? undefined : resolve('/(app)/offerte')}
	value={form}
	onsubmit={save}
>
	<FormSection title={m.offers_section_general()}>
		<Field.Field>
			<Field.FieldLabel for="offer-name">{m.org_name()}</Field.FieldLabel>
			<Input
				id="offer-name"
				required
				bind:value={form.name}
				oninput={() => !codeTouched && (form.code = slug(form.name))}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="offer-code">{m.org_code()}</Field.FieldLabel>
			<Input
				id="offer-code"
				class="font-mono"
				required
				bind:value={form.code}
				oninput={() => (codeTouched = true)}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="offer-type">{m.offers_type()}</Field.FieldLabel>
			<Choice
				id="offer-type"
				required
				items={types.map((t) => ({ value: t.id, label: t.name }))}
				bind:value={form.offer_type_id}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="offer-unit">{m.offers_unit()}</Field.FieldLabel>
			<Choice
				id="offer-unit"
				required
				items={units.map((u) => ({ value: u.id, label: u.name }))}
				bind:value={form.section_id}
			/>
		</Field.Field>
		{#if seasons.length}
			<Field.Field>
				<Field.FieldLabel for="offer-season">{m.offers_season()}</Field.FieldLabel>
				<Choice
					id="offer-season"
					items={[
						{ value: '', label: m.offers_season_none() },
						...seasons.map((s) => ({ value: s.id, label: s.code }))
					]}
					bind:value={form.season_id}
				/>
				<Field.FieldDescription>{m.offers_season_hint()}</Field.FieldDescription>
			</Field.Field>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="offer-status">{m.offers_status()}</Field.FieldLabel>
			<Choice
				id="offer-status"
				items={Object.entries(offerStatus).map(([code, label]) => ({
					value: code,
					label: label()
				}))}
				bind:value={form.status}
			/>
		</Field.Field>
	</FormSection>

	<FormSection title={m.offers_section_period()} columns={1}>
		<div class="grid gap-4 md:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="offer-capacity">{m.offers_capacity()}</Field.FieldLabel>
				<NumberField id="offer-capacity" min={1} bind:value={form.capacity} />
				<Field.FieldDescription>{m.offers_capacity_hint()}</Field.FieldDescription>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="offer-starts">{m.offers_starts()}</Field.FieldLabel>
				<DatePicker id="offer-starts" bind:value={form.starts_on} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="offer-ends">{m.offers_ends()}</Field.FieldLabel>
				<DatePicker id="offer-ends" bind:value={form.ends_on} />
			</Field.Field>
		</div>
	</FormSection>

	<FormSection title={m.offers_section_enrollment()}>
		{#if isSimple(windows)}
			<Field.Field>
				<Field.FieldLabel for="offer-opens">{m.offers_enrollment_opens()}</Field.FieldLabel>
				<DatePicker id="offer-opens" max={form.closes_on} bind:value={form.opens_on} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="offer-closes">{m.offers_enrollment_closes()}</Field.FieldLabel>
				<DatePicker id="offer-closes" min={form.opens_on} bind:value={form.closes_on} />
			</Field.Field>
			<Field.FieldDescription class="md:col-span-2">
				{m.offers_enrollment_dates_hint()}
			</Field.FieldDescription>
		{:else}
			<Field.FieldDescription class="md:col-span-2">
				{m.offers_enrollment_windows_kept()}
			</Field.FieldDescription>
		{/if}
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="offer-signatures">{m.signature_rule()}</Field.FieldLabel>
			<Choice
				id="offer-signatures"
				items={[
					{ value: '', label: m.signature_rule_inherit() },
					{ value: 'one', label: m.signature_rule_one() },
					{ value: 'one_with_declaration', label: m.signature_rule_one_with_declaration() },
					{ value: 'both', label: m.signature_rule_both() }
				]}
				bind:value={form.guardian_signature_rule}
			/>
		</Field.Field>
		<SwitchField
			id="offer-waitlist"
			label={m.offers_waitlist()}
			bind:checked={form.waitlist_enabled}
			class="md:col-span-2"
		/>
		{#if form.waitlist_enabled}
			<Field.Field class="md:col-span-2">
				<Field.FieldLabel for="offer-waitlist-hours">{m.offers_waitlist_hours()}</Field.FieldLabel>
				<Input
					id="offer-waitlist-hours"
					type="number"
					min="1"
					bind:value={form.waitlist_offer_hours}
				/>
				<Field.FieldDescription>{m.offers_waitlist_hours_hint()}</Field.FieldDescription>
			</Field.Field>
		{/if}
		<SwitchField
			id="offer-approval"
			label={m.offers_approval()}
			bind:checked={form.requires_approval}
			class="md:col-span-2"
		/>
		<SwitchField
			id="offer-featured"
			label={m.featured_switch()}
			description={m.featured_switch_hint()}
			bind:checked={form.featured}
			class="md:col-span-2"
		/>
		<SwitchField
			id="offer-price-hidden"
			label={m.offers_price_hidden()}
			description={m.offers_price_hidden_hint()}
			bind:checked={form.price_hidden}
			class="md:col-span-2"
		/>
		{#if !form.price_hidden}
			<Field.Field class="md:col-span-2">
				<Field.FieldLabel for="offer-price-label">{m.offers_price_label()}</Field.FieldLabel>
				<Input id="offer-price-label" maxlength={60} bind:value={form.price_label} />
				<Field.FieldDescription>{m.offers_price_label_hint()}</Field.FieldDescription>
			</Field.Field>
		{/if}
		<MethodChoice id="offer-methods" bind:value={form.payment_methods} class="md:col-span-2" />
	</FormSection>
</FormPage>
