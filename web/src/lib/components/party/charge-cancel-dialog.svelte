<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Annullo di un addebito a mano senza incassi, col motivo. */
	let { open = $bindable(false), charge }: { open?: boolean; charge: Schemas['Charge'] | null } =
		$props();

	let reason = $state('');
	// a ogni apertura il motivo riparte vuoto
	$effect(() => {
		if (open) reason = '';
	});
	const cancel = () =>
		api(`/charges/${charge?.id}/cancellation`, {
			method: 'POST',
			body: { reason } satisfies Schemas['ChargeCancellationInput']
		});
</script>

<FormDialog
	bind:open
	destructive
	title={m.charge_cancel_title({ name: charge?.description ?? '' })}
	description={m.charge_cancel_hint()}
	submitLabel={m.charge_cancel()}
	onsubmit={cancel}
>
	<Field.Field>
		<Field.FieldLabel for="cancel-reason">{m.members_reason()}</Field.FieldLabel>
		<Input id="cancel-reason" required maxlength={200} bind:value={reason} />
	</Field.Field>
</FormDialog>
