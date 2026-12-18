<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Il token del bot Telegram dell'ente: si prova con Telegram prima di salvarlo. */
	let open = $state(false);
	let token = $state('');

	export function edit() {
		token = '';
		open = true;
	}

	const save = () =>
		api('/telegram-bot', {
			method: 'PUT',
			body: { token } satisfies Schemas['TelegramBotInput']
		});
</script>

<FormDialog
	bind:open
	title={m.tg_title()}
	description={m.tg_token_hint()}
	submitLabel={m.save()}
	onsubmit={save}
>
	<Field.Field>
		<Field.FieldLabel for="tg-token">{m.tg_token()}</Field.FieldLabel>
		<Input
			id="tg-token"
			type="password"
			autocomplete="off"
			required
			placeholder="123456:ABC-DEF…"
			bind:value={token}
		/>
	</Field.Field>
</FormDialog>
