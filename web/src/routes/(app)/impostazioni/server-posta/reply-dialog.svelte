<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** L'indirizzo a cui arrivano le risposte alle email dell'ente. */
	let open = $state(false);
	let address = $state('');

	export function edit(current: string | null | undefined) {
		address = current ?? '';
		open = true;
	}

	const save = () =>
		api('/mail-server/reply-to', {
			method: 'PUT',
			body: { address } satisfies Schemas['MailReplyToInput']
		});
</script>

<FormDialog
	bind:open
	title={m.mail_reply_title()}
	description={m.mail_reply_hint()}
	submitLabel={m.save()}
	onsubmit={save}
>
	<Field.Field>
		<Field.FieldLabel for="mr-address">{m.mail_reply_to()}</Field.FieldLabel>
		<Input
			id="mr-address"
			type="email"
			autocomplete="off"
			required
			placeholder="segreteria@esempio.it"
			bind:value={address}
		/>
	</Field.Field>
</FormDialog>
