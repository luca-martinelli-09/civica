<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { ListKey } from './keys.js';

	/** I filtri dell'elenco scelto: ogni cambio torna alla pagina, che ricarica l'anteprima. */
	let {
		list,
		params,
		structure,
		options,
		onchange
	}: {
		list: Schemas['ListInfo'];
		params: Partial<Record<ListKey, string>>;
		structure: Schemas['Structure'];
		options: {
			spaces: Schemas['Space'][];
			bodies: Schemas['AffiliationBody'][];
			accounts: Schemas['BankAccount'][];
			tags: Schemas['Tag'][];
			centers: Schemas['CostCenter'][];
			relationshipTypes: Schemas['RelationshipType'][];
		};
		onchange: (change: Partial<Record<ListKey, string>>) => void;
	} = $props();

	const required = (filter: string) => list.required.includes(filter);
	/** Le voci di una scelta, con «Tutti» davanti se il filtro non è obbligatorio. */
	const items = (filter: string, rows: { id?: string | null; name: string }[]) => [
		...(required(filter) ? [] : [{ value: '', label: m.exp_all() }]),
		...rows.filter((r) => r.id).map((r) => ({ value: r.id!, label: r.name }))
	];
	const sources: [string, () => string][] = [
		['payment', m.ledger_source_payment],
		['payment_fee', m.ledger_source_fee],
		['refund', m.ledger_source_refund],
		['compensation', m.ledger_source_compensation],
		['expense_claim', m.ledger_source_claim],
		['expense', m.ledger_source_expense],
		['cash_entry', m.ledger_source_entry],
		['cash_transfer', m.ledger_source_transfer]
	];
	const label = (text: string, filter: string) => (required(filter) ? `${text} *` : text);
</script>

{#snippet choice(
	filter: string,
	key: ListKey,
	text: string,
	rows: { id?: string | null; name: string }[]
)}
	<Field.Field>
		<Field.FieldLabel for="lf-{key}">{label(text, filter)}</Field.FieldLabel>
		<Choice
			id="lf-{key}"
			items={items(filter, rows)}
			value={params[key] ?? ''}
			onchange={(v) => onchange({ [key]: v })}
		/>
	</Field.Field>
{/snippet}

<div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
	{#each list.filters as filter (filter)}
		{#if filter === 'legal_entity'}
			{@render choice(filter, 'legal_entity_id', m.ms_entity(), structure.legal_entities)}
		{:else if filter === 'section'}
			{@render choice(filter, 'section_id', m.exp_col_section(), structure.units)}
		{:else if filter === 'season'}
			{@render choice(
				filter,
				'season_id',
				m.exp_season(),
				structure.seasons.map((s) => ({ id: s.id, name: s.code }))
			)}
		{:else if filter === 'space'}
			{@render choice(filter, 'space_id', m.exp_space(), options.spaces)}
		{:else if filter === 'affiliation_body'}
			{@render choice(filter, 'affiliation_body_id', m.exp_affiliation_body(), options.bodies)}
		{:else if filter === 'cash_account'}
			{@render choice(filter, 'cash_account_id', m.ledger_account(), options.accounts)}
		{:else if filter === 'tag'}
			{@render choice(filter, 'tag_id', m.ledger_tag(), options.tags)}
		{:else if filter === 'cost_center'}
			{@render choice(filter, 'cost_center_id', m.ledger_cost_center(), options.centers)}
		{:else if filter === 'source'}
			{@render choice(
				filter,
				'source',
				m.ledger_source(),
				sources.map(([id, name]) => ({ id, name: name() }))
			)}
		{:else if filter === 'period'}
			<Field.Field>
				<Field.FieldLabel for="lf-from">{label(m.ledger_from(), filter)}</Field.FieldLabel>
				<Input
					id="lf-from"
					type="date"
					value={params.from ?? ''}
					onchange={(e) => onchange({ from: e.currentTarget.value })}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="lf-to">{label(m.ledger_to(), filter)}</Field.FieldLabel>
				<Input
					id="lf-to"
					type="date"
					value={params.to ?? ''}
					onchange={(e) => onchange({ to: e.currentTarget.value })}
				/>
			</Field.Field>
		{:else if filter === 'relationship_type'}
			{@render choice(filter, 'relationship_type_id', m.rel_type(), options.relationshipTypes)}
		{:else if filter === 'volunteer_engagements'}
			<Field.Field orientation="horizontal" class="self-end">
				<Checkbox
					id="lf-volunteer-engagements"
					checked={params.volunteer_engagements === 'true'}
					onCheckedChange={(on) => onchange({ volunteer_engagements: on ? 'true' : '' })}
				/>
				<Field.FieldLabel for="lf-volunteer-engagements" class="font-normal">
					{m.exp_volunteer_engagements()}
				</Field.FieldLabel>
			</Field.Field>
		{:else if filter === 'year'}
			<Field.Field>
				<Field.FieldLabel for="lf-year">{m.exp_year()}</Field.FieldLabel>
				<Input
					id="lf-year"
					type="number"
					min="2000"
					max="2100"
					value={params.year ?? ''}
					onchange={(e) => onchange({ year: e.currentTarget.value })}
				/>
			</Field.Field>
		{/if}
	{/each}
	<Field.Field>
		<Field.FieldLabel for="lf-q">{m.ledger_search()}</Field.FieldLabel>
		<Input
			id="lf-q"
			type="search"
			value={params.q ?? ''}
			onchange={(e) => onchange({ q: e.currentTarget.value.trim() })}
		/>
	</Field.Field>
</div>
