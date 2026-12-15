<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import SearchChoice from '#lib/components/app/search-choice.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { lineItems } from '#lib/statements.js';

	/** Un tag dei movimenti, nuovo o da modificare, con la voce del rendiconto dove finisce. */
	let { open = $bindable(false), editing }: { open?: boolean; editing?: Schemas['Tag'] | null } =
		$props();

	let tag = $state({ name: '', line: '' });
	let lines = $state<Schemas['ReportLine'][]>([]);
	// a ogni apertura il modulo riparte dal tag (o vuoto)
	$effect(() => {
		if (!open) return;
		tag = { name: editing?.name ?? '', line: editing?.report_line ?? '' };
		api<Schemas['ReportLine'][]>('/report-lines').then((l) => (lines = l));
	});
	// la voce scritta a mano sui tag di prima resta fra le scelte
	const items = $derived([
		...(tag.line && !lines.some((l) => l.code === tag.line)
			? [{ value: tag.line, label: tag.line }]
			: []),
		...lineItems(lines)
	]);
	const save = () =>
		api(editing ? `/tags/${editing.id}` : '/tags', {
			method: editing ? 'PUT' : 'POST',
			body: {
				name: tag.name,
				color: editing?.color ?? null,
				report_line: tag.line || null
			} satisfies Schemas['TagInput']
		});
</script>

<FormDialog bind:open title={editing ? m.st_edit_tag() : m.ledger_new_tag()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="tg-name">{m.ledger_tag_name()}</Field.FieldLabel>
			<Input id="tg-name" required bind:value={tag.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="tg-line">{m.ledger_report_line()}</Field.FieldLabel>
			<SearchChoice id="tg-line" {items} bind:value={tag.line} placeholder={m.st_pick_line()} />
			<Field.FieldDescription>{m.ledger_report_line_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
