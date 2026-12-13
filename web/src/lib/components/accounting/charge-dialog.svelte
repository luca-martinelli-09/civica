<script lang="ts">
	import { toCents } from '#lib/revenue.js';
	import { today as localDay } from '#lib/format.js';
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import Choice, { type ChoiceItem } from '#lib/components/app/choice.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Addebito fatto a mano a una persona: quella data, o una da cercare in anagrafica. */
	let {
		open = $bindable(false),
		person,
		organization = false
	}: {
		open?: boolean;
		/** Il soggetto già scelto: una persona, o un'organizzazione con `organization`. */
		person?: string;
		organization?: boolean;
	} = $props();

	let entities = $state<{ id: string; name: string }[]>([]);
	let revenueItems = $state<ChoiceItem[]>([]);
	let picked = $state<Schemas['PersonRow'] | null>(null);
	let loadError = $state<string | null>(null);
	const today = localDay();
	let manual = $state({
		entity: '',
		description: '',
		euros: null as number | null,
		revenue: '',
		due: today
	});

	// a ogni apertura: entità e nature dell'entrata, modulo vuoto
	$effect(() => {
		if (!open) return;
		picked = null;
		loadError = null;
		Promise.all([
			api<Schemas['Branding'][]>('/branding'),
			api<Schemas['RevenueCategory'][]>('/revenue-categories'),
			api<Schemas['RevenueNature'][]>('/revenue-natures')
		])
			.then(([branding, categories, natures]) => {
				entities = branding.map((b) => ({ id: b.legal_entity_id, name: b.name }));
				revenueItems = [
					...categories
						.filter((c) => c.active)
						.map((c) => ({ value: `c:${c.code}`, label: c.name, group: m.revenue_categories() })),
					...natures.map((n) => ({
						value: `n:${n.code}`,
						label: n.name,
						group: m.revenue_natures()
					}))
				];
				manual = {
					entity: entities[0]?.id ?? '',
					description: '',
					euros: null,
					revenue:
						revenueItems.find((r) => r.value === 'n:specific_consideration')?.value ??
						revenueItems[0]?.value ??
						'',
					due: today
				};
			})
			.catch((e) => (loadError = e instanceof ApiError ? e.message : m.error_internal()));
	});

	function save() {
		const who = person ?? picked?.id;
		if (!who) throw new UserError(m.charge_pick_person());
		return api(organization ? `/organizations/${who}/charges` : `/persons/${who}/charges`, {
			method: 'POST',
			body: {
				legal_entity_id: manual.entity,
				description: manual.description,
				amount_cents: toCents(manual.euros),
				revenue_category: manual.revenue.startsWith('c:') ? manual.revenue.slice(2) : null,
				revenue_nature: manual.revenue.startsWith('n:') ? manual.revenue.slice(2) : null,
				due_on: manual.due
			} satisfies Schemas['ManualCharge']
		});
	}
</script>

<FormDialog
	bind:open
	title={m.charge_manual_new()}
	description={m.charge_manual_hint()}
	onsubmit={save}
>
	{#if loadError}<ErrorAlert message={loadError} />{/if}
	<Field.FieldGroup>
		{#if !person}
			<PersonPicker id="manual-person" label={m.charge_person()} bind:person={picked} />
		{/if}
		{#if entities.length > 1}
			<Field.Field>
				<Field.FieldLabel for="manual-entity">{m.ms_entity()}</Field.FieldLabel>
				<Choice
					id="manual-entity"
					items={entities.map((e) => ({ value: e.id, label: e.name }))}
					bind:value={manual.entity}
				/>
			</Field.Field>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="manual-what">{m.charge_manual_description()}</Field.FieldLabel>
			<Input id="manual-what" required maxlength={200} bind:value={manual.description} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="manual-amount">{m.prices_amount()}</Field.FieldLabel>
				<Input
					id="manual-amount"
					type="number"
					min="0.01"
					step="0.01"
					required
					bind:value={manual.euros}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="manual-due">{m.charge_manual_due()}</Field.FieldLabel>
				<DatePicker id="manual-due" required bind:value={manual.due} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="manual-revenue">{m.revenue_nature()}</Field.FieldLabel>
			<Choice id="manual-revenue" items={revenueItems} bind:value={manual.revenue} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
