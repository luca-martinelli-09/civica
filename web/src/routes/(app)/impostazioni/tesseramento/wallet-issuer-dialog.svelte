<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** L'emittente Google Wallet proprio dell'entità: l'ID della console e la chiave JSON
	 * dell'account di servizio, che il server prova e salva cifrata. */
	let { entity }: { entity: string } = $props();

	let open = $state(false);
	let issuerId = $state('');
	let key = $state('');

	export function edit() {
		issuerId = '';
		key = '';
		open = true;
	}

	async function pick(event: Event) {
		const file = (event.currentTarget as HTMLInputElement).files?.[0];
		if (file) key = await file.text();
	}

	const save = () =>
		api(`/legal-entities/${entity}/wallet-pass/issuer`, {
			method: 'PUT',
			body: { issuer_id: issuerId, service_account: key } satisfies Schemas['WalletIssuerInput']
		});
</script>

<FormDialog
	bind:open
	title={m.wallet_issuer()}
	description={m.wallet_issuer_hint()}
	submitLabel={m.save()}
	onsubmit={save}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="wallet-issuer-id">{m.wallet_issuer_id()}</Field.FieldLabel>
			<Input
				id="wallet-issuer-id"
				inputmode="numeric"
				autocomplete="off"
				required
				placeholder="3388000000012345678"
				bind:value={issuerId}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="wallet-key-file">{m.wallet_issuer_key()}</Field.FieldLabel>
			<Input id="wallet-key-file" type="file" accept="application/json,.json" onchange={pick} />
			<Textarea
				aria-label={m.wallet_issuer_key()}
				autocomplete="off"
				spellcheck={false}
				rows={4}
				class="font-mono text-xs"
				required
				placeholder={'{"type": "service_account", …}'}
				bind:value={key}
			/>
			<Field.FieldDescription>{m.wallet_issuer_key_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
