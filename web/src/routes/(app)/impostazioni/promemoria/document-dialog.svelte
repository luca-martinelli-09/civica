<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { parseDays, splitDays } from '#lib/reminders.js';
	import DraftPreview from './draft-preview.svelte';

	/** Avvisi di un tipo di documento: spenti vuol dire nessun giorno. */
	let open = $state(false);
	let type = $state<Schemas['DocumentType'] | null>(null);
	let form = $state({ on: false, before: '', after: '' });

	export function edit(t: Schemas['DocumentType']) {
		const on = t.reminder_days.length > 0;
		const { before, after } = splitDays(t.reminder_days);
		type = t;
		form = on
			? { on, before: before.join(', '), after: after.join(', ') }
			: { on, before: '30, 15, 0', after: '7' };
		open = true;
	}

	// i giorni dopo la scadenza sono negativi; 0 è il giorno stesso, già fra quelli prima
	const days = () =>
		form.on
			? [
					...parseDays(form.before),
					...parseDays(form.after)
						.filter((d) => d > 0)
						.map((d) => -d)
				]
			: [];

	const save = () =>
		api(`/document-types/${type?.id}`, {
			method: 'PUT',
			body: { ...type, reminder_days: days() }
		});
</script>

<FormDialog bind:open title={type?.name ?? ''} onsubmit={save}>
	<Field.FieldGroup>
		<SwitchField
			id="doc-on"
			label={m.rem_on()}
			description={m.rem_documents_to()}
			bind:checked={form.on}
		/>
		{#if form.on}
			<Field.Field>
				<Field.FieldLabel for="doc-before">{m.doctypes_days()}</Field.FieldLabel>
				<Input id="doc-before" placeholder="30, 15, 0" bind:value={form.before} />
				<Field.FieldDescription>{m.due_reminders_hint()}</Field.FieldDescription>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="doc-after">{m.rem_document_after()}</Field.FieldLabel>
				<Input id="doc-after" placeholder="7, 30" bind:value={form.after} />
				<Field.FieldDescription>{m.rem_document_after_hint()}</Field.FieldDescription>
			</Field.Field>
			{#key open}
				<DraftPreview draft={() => ({ document_type_id: type?.id, reminder_days: days() })} />
			{/key}
		{/if}
	</Field.FieldGroup>
</FormDialog>
