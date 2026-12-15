<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le chiavi dell'app PayPal dell'entità: si provano su PayPal prima di salvarle. */
	type Entity = Schemas['EntityPaymentMethods'];
	let open = $state(false);
	let entity = $state<Entity | null>(null);
	let form = $state({ environment: 'sandbox', client_id: '', secret: '' });

	export function edit(e: Entity) {
		entity = e;
		form = {
			environment: e.paypal?.environment ?? 'sandbox',
			client_id: e.paypal?.client_id ?? '',
			secret: ''
		};
		open = true;
	}

	const save = () =>
		api(`/legal-entities/${entity!.legal_entity_id}/paypal`, {
			method: 'PUT',
			body: { ...form, secret: form.secret || null } satisfies Schemas['PaypalAccountInput']
		});
</script>

<FormDialog
	bind:open
	title={m.pm_paypal_connect_button()}
	description={entity?.name}
	submitLabel={m.pm_paypal_save()}
	onsubmit={save}
>
	<Field.FieldGroup>
		<p class="text-sm text-muted-foreground">
			{m.pm_paypal_where()}
			<a
				class="underline underline-offset-4"
				href="https://developer.paypal.com/dashboard/applications"
				target="_blank"
				rel="noopener noreferrer">developer.paypal.com</a
			>
		</p>
		<Field.Field>
			<Field.FieldLabel for="pp-env">{m.pm_paypal_env()}</Field.FieldLabel>
			<Choice
				id="pp-env"
				items={[
					{ value: 'sandbox', label: m.pm_paypal_env_sandbox() },
					{ value: 'live', label: m.pm_paypal_env_live() }
				]}
				bind:value={form.environment}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="pp-client">Client ID</Field.FieldLabel>
			<Input
				id="pp-client"
				class="font-mono"
				autocomplete="off"
				required
				bind:value={form.client_id}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="pp-secret">Secret</Field.FieldLabel>
			<Input
				id="pp-secret"
				type="password"
				autocomplete="new-password"
				required={!entity?.paypal}
				bind:value={form.secret}
			/>
			<Field.FieldDescription>
				{entity?.paypal ? m.pm_paypal_secret_keep() : m.pm_paypal_secret_hint()}
			</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
