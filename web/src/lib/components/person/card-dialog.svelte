<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Tessera di affiliazione per una persona da cercare o per un gruppo già scelto (azione in
	 * blocco dal libro soci): stessa tessera per tutti, chi ne ha già una sovrapposta è saltato.
	 */
	let {
		open = $bindable(false),
		bodies,
		personIds = null,
		body = '',
		title,
		ondone
	}: {
		open: boolean;
		bodies: Schemas['AffiliationBody'][];
		personIds?: string[] | null;
		body?: string;
		title: string;
		ondone?: (outcome: Schemas['CardsCreated']) => void;
	} = $props();

	const year = new Date().getFullYear();
	let person = $state<Schemas['PersonRow'] | null>(null);
	let form = $state({ body: '', type: '', from: '', to: '', insurance: '', number: '' });

	$effect(() => {
		if (!open) return;
		person = null;
		form = {
			body: body || bodies[0]?.id || '',
			type: '',
			from: `${year}-01-01`,
			to: `${year}-12-31`,
			insurance: '',
			number: ''
		};
	});

	async function save() {
		const ids = personIds ?? (person ? [person.id] : []);
		const outcome = await api<Schemas['CardsCreated']>('/cards', {
			method: 'POST',
			body: {
				person_ids: ids,
				affiliation_body_id: form.body,
				card_type: form.type || null,
				valid_from: form.from,
				valid_to: form.to,
				insurance: form.insurance || null,
				card_number: personIds ? null : form.number || null
			} satisfies Schemas['CardsInput']
		});
		ondone?.(outcome);
	}
</script>

<FormDialog bind:open {title} onsubmit={save}>
	<Field.FieldGroup>
		{#if !personIds}
			<PersonPicker id="card-person" label={m.members_person()} bind:person />
		{/if}
		<Field.Field>
			<Field.FieldLabel for="card-body">{m.cards_body()}</Field.FieldLabel>
			<Choice
				id="card-body"
				required
				items={bodies.map((b) => ({ value: b.id!, label: b.name }))}
				bind:value={form.body}
			/>
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="card-type">{m.cards_type()}</Field.FieldLabel>
				<Input id="card-type" bind:value={form.type} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="card-insurance">{m.cards_insurance()}</Field.FieldLabel>
				<Input id="card-insurance" bind:value={form.insurance} />
			</Field.Field>
		</div>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="card-from">{m.groups_from()}</Field.FieldLabel>
				<DatePicker id="card-from" required bind:value={form.from} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="card-to">{m.ms_rule_to()}</Field.FieldLabel>
				<DatePicker id="card-to" required bind:value={form.to} />
			</Field.Field>
		</div>
		{#if !personIds}
			<Field.Field>
				<Field.FieldLabel for="card-number">{m.cards_number()}</Field.FieldLabel>
				<Input id="card-number" bind:value={form.number} />
			</Field.Field>
		{/if}
	</Field.FieldGroup>
</FormDialog>
