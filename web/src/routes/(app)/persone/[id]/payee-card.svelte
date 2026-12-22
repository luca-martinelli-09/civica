<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import { Skeleton } from '#lib/components/ui/skeleton/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Il conto per i compensi di un collaboratore: vale per i bonifici dopo la verifica del tesoriere. */
	let { person }: { person: string } = $props();

	let account = $state<Schemas['PayeeAccount'] | null | undefined>(undefined);
	let open = $state(false);
	let form = $state({ iban: '', holder: '' });
	const load = async () => {
		account = await api<Schemas['PayeeAccount'] | null>(`/persons/${person}/payee-account`);
	};
	let loadError = $state<string | null>(null);
	$effect(() => {
		loadError = null;
		load().catch((e) => (loadError = e instanceof ApiError ? e.message : m.error_internal()));
	});
	const save = () =>
		api(`/persons/${person}/payee-account`, {
			method: 'POST',
			body: { iban: form.iban, holder_name: form.holder } satisfies Schemas['PayeeInput']
		}).then(load);
	let confirmation = $state<Confirmation | null>(null);
	const verify = () =>
		(confirmation = {
			title: m.payee_verify(),
			detail: `${account!.holder_name} · IBAN …${account!.iban_last4}`,
			action: m.payee_verify(),
			run: async () => {
				await api(`/payee-accounts/${account!.id}/verification`, { method: 'POST' });
				await load();
			}
		});
</script>

<PageSection title={m.payee_title()}>
	{#snippet description()}{m.payee_hint()}{/snippet}
	{#snippet action()}
		{#if account !== undefined}
			<Button
				size="sm"
				variant="outline"
				onclick={() => ((form = { iban: '', holder: '' }), (open = true))}
			>
				{m.payee_change()}
			</Button>
		{/if}
	{/snippet}
	{#if loadError}
		<ErrorAlert message={loadError} />
	{:else if account === undefined}
		<Skeleton class="h-6 w-full" />
	{:else if account}
		<p class="flex flex-wrap items-center gap-2 text-sm">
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
		<EmptyState compact title={m.payee_none()} />
	{/if}
</PageSection>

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

<ConfirmDialog bind:confirmation />
