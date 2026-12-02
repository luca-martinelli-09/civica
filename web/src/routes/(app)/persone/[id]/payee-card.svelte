<script lang="ts">
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Il conto per i compensi di un collaboratore: vale per i bonifici dopo la verifica del tesoriere. */
	let { person }: { person: string } = $props();

	let account = $state<Schemas['PayeeAccount'] | null | undefined>(undefined);
	let open = $state(false);
	let form = $state({ iban: '', holder: '' });
	let error = $state<string | null>(null);
	const load = async () => {
		account = await api<Schemas['PayeeAccount'] | null>(`/persons/${person}/payee-account`);
	};
	$effect(() => {
		load().catch(() => (account = undefined));
	});
	const save = () =>
		api(`/persons/${person}/payee-account`, {
			method: 'POST',
			body: { iban: form.iban, holder_name: form.holder } satisfies Schemas['PayeeInput']
		}).then(load);
	async function verify() {
		error = null;
		try {
			await api(`/payee-accounts/${account!.id}/verify`, { method: 'POST' });
			await load();
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		}
	}
</script>

{#if account !== undefined}
	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.payee_title()}</h2></Card.Title>
			<Card.Description>{m.payee_hint()}</Card.Description>
		</Card.Header>
		<Card.Content class="flex flex-col gap-2 text-sm">
			{#if account}
				<p class="flex flex-wrap items-center gap-2">
					<span>{account.holder_name} · IBAN …{account.iban_last4}</span>
					{#if account.verified_at}
						<Badge variant="secondary">{m.payee_verified()}</Badge>
					{:else}
						<Badge variant="destructive">{m.payee_unverified()}</Badge>
						{#if !account.entered_by_me}
							<Button size="sm" variant="outline" onclick={verify}>{m.payee_verify()}</Button>
						{/if}
					{/if}
				</p>
			{:else}
				<p class="text-muted-foreground">{m.payee_none()}</p>
			{/if}
			{#if error}<ErrorAlert message={error} />{/if}
		</Card.Content>
		<Card.Footer>
			<Button variant="ghost" onclick={() => ((form = { iban: '', holder: '' }), (open = true))}>
				{m.payee_change()}
			</Button>
		</Card.Footer>
	</Card.Root>
{/if}

<FormDialog bind:open title={m.payee_change()} description={m.payee_change_hint()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="pa-iban">IBAN</Field.FieldLabel>
			<Input id="pa-iban" class="font-mono uppercase" required bind:value={form.iban} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="pa-holder">{m.payee_holder()}</Field.FieldLabel>
			<Input id="pa-holder" required bind:value={form.holder} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
