<script lang="ts">
	import { toCents } from '#lib/revenue.js';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import Combobox, { type ComboItem } from '#lib/components/app/combobox.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import type { Crumb } from '#lib/components/app/crumbs.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { searchParties } from '#lib/search.js';
	import { stateLabel } from './practice.js';

	/** Nuova pratica o modifica di una, su una pagina sua. */
	let {
		practice = null,
		types,
		entities,
		title,
		description,
		crumbs,
		current
	}: {
		title: string;
		description?: string;
		crumbs: Crumb[];
		current?: string;
		practice?: Schemas['Practice'] | null;
		types: Schemas['PracticeType'][];
		entities: { id: string; name: string }[];
	} = $props();

	// svelte-ignore state_referenced_locally
	const p = practice;
	// svelte-ignore state_referenced_locally
	let form = $state({
		type: p?.practice_type_id ?? types[0]?.id ?? '',
		entity: p?.legal_entity_id ?? entities[0]?.id ?? '',
		// la controparte: persona o organizzazione
		party: (p?.party_id
			? { value: p.party_id, label: p.party_name ?? '' }
			: null) as ComboItem | null,
		title: p?.title ?? '',
		state: p?.state ?? types[0]?.states[0] ?? '',
		amount: p?.amount_cents == null ? null : p.amount_cents / 100,
		due: p?.due_on ?? '',
		receivedOn: p?.received_on ?? '',
		received: p?.received_cents == null ? null : p.received_cents / 100,
		published: p?.published ?? true,
		note: p?.note ?? ''
	});
	const type = $derived(types.find((t) => t.id === form.type));
	const cents = (v: number | null) => (v == null ? null : toCents(v));
	async function save() {
		const body = {
			practice_type_id: form.type,
			legal_entity_id: form.entity,
			party_id: form.party?.value ?? null,
			title: form.title,
			state: type?.states.includes(form.state) ? form.state : null,
			amount_cents: cents(form.amount),
			due_on: form.due || null,
			received_on: form.receivedOn || null,
			received_cents: form.receivedOn ? (cents(form.received) ?? 0) : null,
			published: form.published,
			note: form.note || null
		} satisfies Schemas['PracticeInput'];
		if (practice) return api(`/practices/${practice.id}`, { method: 'PUT', body });
		const { id } = await api<Schemas['Saved']>('/practices', { method: 'POST', body });
		// la pratica non ha una scheda: la nuova apre la sua modifica, al posto del modulo vuoto
		await goto(resolve('/(app)/pratiche/[id]/modifica', { id }), {
			replaceState: true,
			invalidateAll: true
		});
	}
</script>

<FormPage
	{title}
	{description}
	{crumbs}
	{current}
	cancelHref={practice ? undefined : resolve('/(app)/pratiche')}
	value={form}
	onsubmit={save}
>
	<FormSection
		title={m.offers_section_general()}
		description={type?.public_grant ? m.practice_grant_hint() : undefined}
	>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="pr-title">{m.practice_subject()}</Field.FieldLabel>
			<Input id="pr-title" required bind:value={form.title} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="pr-type">{m.practice_type()}</Field.FieldLabel>
			<Choice
				id="pr-type"
				items={types.map((t) => ({ value: t.id, label: t.name }))}
				bind:value={form.type}
				onchange={() => (form.state = type?.states[0] ?? '')}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="pr-state">{m.practice_state()}</Field.FieldLabel>
			<Choice
				id="pr-state"
				items={(type?.states ?? []).map((s) => ({ value: s, label: stateLabel(s) }))}
				bind:value={form.state}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="pr-org">{m.practice_counterpart()}</Field.FieldLabel>
			<Combobox id="pr-org" search={searchParties} bind:value={form.party} />
		</Field.Field>
		{#if entities.length > 1}
			<Field.Field>
				<Field.FieldLabel for="pr-entity">{m.ms_entity()}</Field.FieldLabel>
				<Choice
					id="pr-entity"
					items={entities.map((e) => ({ value: e.id, label: e.name }))}
					bind:value={form.entity}
				/>
			</Field.Field>
		{/if}
		{#if type?.public_grant}
			<SwitchField
				id="pr-published"
				label={m.practice_publish()}
				bind:checked={form.published}
				class="md:col-span-2"
			/>
		{/if}
	</FormSection>

	<FormSection title={m.practice_section_amounts()}>
		<Field.Field>
			<Field.FieldLabel for="pr-amount">{m.practice_amount()}</Field.FieldLabel>
			<Input id="pr-amount" type="number" min="0" step="0.01" bind:value={form.amount} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="pr-due">{m.practice_due_on()}</Field.FieldLabel>
			<DatePicker id="pr-due" bind:value={form.due} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="pr-received-on">{m.practice_received_on()}</Field.FieldLabel>
			<DatePicker id="pr-received-on" bind:value={form.receivedOn} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="pr-received">{m.practice_received_amount()}</Field.FieldLabel>
			<Input
				id="pr-received"
				type="number"
				min="0"
				step="0.01"
				required={!!form.receivedOn}
				bind:value={form.received}
			/>
		</Field.Field>
	</FormSection>

	<FormSection title={m.practice_note()} columns={1}>
		<Field.Field>
			<Field.FieldLabel for="pr-note" class="sr-only">{m.practice_note()}</Field.FieldLabel>
			<Textarea id="pr-note" rows={3} bind:value={form.note} />
		</Field.Field>
	</FormSection>
</FormPage>
