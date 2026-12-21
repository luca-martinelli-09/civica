<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { dayOf, today } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Una voce dello storico degli stati di un socio, nuova (`entry` vuota) o da correggere. */
	let {
		open = $bindable(false),
		membershipId,
		entry,
		rules,
		onsaved
	}: {
		open?: boolean;
		membershipId: string;
		entry: Schemas['HistoryItem'] | null;
		rules: Schemas['StatusRule'][];
		onsaved: () => Promise<unknown>;
	} = $props();

	// '' = nessuno stato (l'ingresso o l'uscita dal calcolo)
	const items = $derived([
		{ value: '', label: m.ms_history_no_status() },
		...rules.map((r) => ({ value: r.code, label: r.label }))
	]);
	let form = $state({ on: today(), from: '', to: '', reason: '', ref: '' });
	$effect(() => {
		if (!open) return;
		form = entry
			? {
					on: dayOf(entry.changed_at),
					from: entry.from_code ?? '',
					to: entry.to_code ?? '',
					reason: entry.reason,
					ref: entry.ref ?? ''
				}
			: { on: today(), from: '', to: rules[0]?.code ?? '', reason: '', ref: '' };
	});
	const path = $derived(
		`/memberships/${membershipId}/status-changes${entry ? `/${entry.id}` : ''}`
	);
	const save = () =>
		api(path, {
			method: entry ? 'PUT' : 'POST',
			body: {
				changed_on: form.on,
				from_code: form.from || null,
				to_code: form.to || null,
				reason: form.reason,
				ref: form.ref || null
			} satisfies Schemas['StatusChangeInput']
		}).then(onsaved);
</script>

<FormDialog
	bind:open
	title={entry ? m.ms_history_edit() : m.ms_history_add()}
	description={m.ms_history_hint()}
	onsubmit={save}
>
	<Field.Field class="max-w-48">
		<Field.FieldLabel for="history-on-{membershipId}">{m.ms_history_on()}</Field.FieldLabel>
		<DatePicker id="history-on-{membershipId}" bind:value={form.on} />
	</Field.Field>
	<div class="grid gap-4 sm:grid-cols-2">
		<Field.Field>
			<Field.FieldLabel for="history-from-{membershipId}">{m.ms_history_from()}</Field.FieldLabel>
			<Choice id="history-from-{membershipId}" {items} bind:value={form.from} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="history-to-{membershipId}">{m.ms_history_to()}</Field.FieldLabel>
			<Choice id="history-to-{membershipId}" {items} bind:value={form.to} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="history-reason-{membershipId}">{m.members_reason()}</Field.FieldLabel>
			<Input id="history-reason-{membershipId}" required bind:value={form.reason} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="history-ref-{membershipId}">{m.members_ref()}</Field.FieldLabel>
			<Input id="history-ref-{membershipId}" bind:value={form.ref} />
		</Field.Field>
	</div>
</FormDialog>
