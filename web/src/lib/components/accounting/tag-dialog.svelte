<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Un tag nuovo per i movimenti, con la riga del rendiconto dove finisce. */
	let { open = $bindable(false) }: { open?: boolean } = $props();

	let tag = $state({ name: '', line: '' });
	// a ogni apertura il modulo riparte vuoto
	$effect(() => {
		if (open) tag = { name: '', line: '' };
	});
	const save = () =>
		api('/tags', {
			method: 'POST',
			body: {
				name: tag.name,
				color: null,
				report_line: tag.line || null
			} satisfies Schemas['TagInput']
		});
</script>

<FormDialog bind:open title={m.ledger_new_tag()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="tg-name">{m.ledger_tag_name()}</Field.FieldLabel>
			<Input id="tg-name" required bind:value={tag.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="tg-line">{m.ledger_report_line()}</Field.FieldLabel>
			<Input id="tg-line" bind:value={tag.line} />
			<Field.FieldDescription>{m.ledger_report_line_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
