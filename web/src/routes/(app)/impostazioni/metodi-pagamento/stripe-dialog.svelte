<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** La chiave Stripe dell'entità: si prova su Stripe prima di salvarla. */
	type Entity = Schemas['EntityPaymentMethods'];
	let open = $state(false);
	let entity = $state<Entity | null>(null);
	let secret = $state('');

	export function edit(e: Entity) {
		entity = e;
		secret = '';
		open = true;
	}

	const save = () =>
		api(`/legal-entities/${entity!.legal_entity_id}/stripe`, {
			method: 'PUT',
			body: { secret } satisfies Schemas['StripeAccountInput']
		});
</script>

<FormDialog
	bind:open
	title={m.pm_stripe_connect_button()}
	description={entity?.name}
	submitLabel={m.pm_paypal_save()}
	onsubmit={save}
>
	<Field.FieldGroup>
		<p class="text-sm text-muted-foreground">
			{m.pm_stripe_where()}
			<a
				class="underline underline-offset-4"
				href="https://dashboard.stripe.com/apikeys"
				target="_blank"
				rel="noopener noreferrer">dashboard.stripe.com</a
			>
		</p>
		<Field.Field>
			<Field.FieldLabel for="st-key">{m.pm_stripe_key()}</Field.FieldLabel>
			<Input id="st-key" type="password" autocomplete="new-password" required bind:value={secret} />
			<Field.FieldDescription>{m.pm_stripe_key_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
