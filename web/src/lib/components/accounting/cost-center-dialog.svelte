<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Un centro di costo nuovo: sezione, evento, progetto o raccolta fondi. */
	let { open = $bindable(false) }: { open?: boolean } = $props();

	const kinds: [string, () => string][] = [
		['section', m.ledger_center_section],
		['event', m.ledger_center_event],
		['project', m.ledger_center_project],
		['fundraising', m.ledger_center_fundraising]
	];
	let center = $state({ kind: 'project', name: '' });
	// a ogni apertura il modulo riparte da «progetto», senza nome
	$effect(() => {
		if (open) center = { kind: 'project', name: '' };
	});
	const save = () =>
		api('/cost-centers', {
			method: 'POST',
			body: { kind: center.kind, name: center.name } satisfies Schemas['CostCenterInput']
		});
</script>

<FormDialog bind:open title={m.ledger_new_center()} onsubmit={save}>
	<div class="grid gap-4 sm:grid-cols-2">
		<Field.Field>
			<Field.FieldLabel for="cc-name">{m.ledger_center_name()}</Field.FieldLabel>
			<Input id="cc-name" required bind:value={center.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="cc-kind">{m.ledger_center_kind()}</Field.FieldLabel>
			<Choice
				id="cc-kind"
				items={kinds.map(([code, label]) => ({ value: code, label: label() }))}
				bind:value={center.kind}
			/>
		</Field.Field>
	</div>
</FormDialog>
