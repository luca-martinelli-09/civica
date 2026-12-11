<script lang="ts">
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { createPasskey, isCancelled, passkeysSupported } from '#lib/passkey.js';

	let { passkeys }: { passkeys: Schemas['PasskeyInfo'][] } = $props();

	let name = $state('');
	let pending = $state(false);
	let error = $state<string | null>(null);
	const supported = passkeysSupported();

	async function run(action: () => Promise<void>) {
		pending = true;
		error = null;
		try {
			await action();
			await invalidateAll();
		} catch (e) {
			if (!isCancelled(e)) error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			pending = false;
		}
	}

	function add(event: SubmitEvent) {
		event.preventDefault();
		run(async () => {
			await createPasskey(name);
			name = '';
		});
	}

	const remove = (id: string) => api(`/auth/passkeys/${id}`, { method: 'DELETE' });

	const date = (iso: string) =>
		new Date(iso).toLocaleDateString(getLocale(), {
			day: 'numeric',
			month: 'short',
			year: 'numeric'
		});
	const columns: Column<Schemas['PasskeyInfo']>[] = [
		{ label: m.passkeys_col_name(), cell: nameCell, primary: true },
		{ label: m.passkeys_col_created(), cell: createdCell },
		{ label: m.passkeys_col_used(), cell: usedCell, has: (p) => !!p.last_used_at }
	];
</script>

{#snippet nameCell(p: Schemas['PasskeyInfo'])}<span class="font-medium">{p.name}</span>{/snippet}
{#snippet createdCell(p: Schemas['PasskeyInfo'])}{date(p.created_at)}{/snippet}
{#snippet usedCell(p: Schemas['PasskeyInfo'])}{p.last_used_at
		? date(p.last_used_at)
		: '—'}{/snippet}
{#snippet menu(p: Schemas['PasskeyInfo'])}
	<RowMenu
		name={p.name}
		remove={{ run: () => remove(p.id), label: m.passkeys_remove({ name: p.name }) }}
	/>
{/snippet}

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.passkeys_title()}</h2></Card.Title>
		<Card.Description>{m.passkeys_description()}</Card.Description>
	</Card.Header>
	<Card.Content class="flex flex-col gap-4">
		{#if error}<ErrorAlert message={error} />{/if}

		{#if passkeys.length > 0}
			<DataTable
				rows={passkeys}
				key={(p) => p.id}
				name={(p) => p.name}
				label={m.passkeys_title()}
				{columns}
				{menu}
			/>
		{/if}

		{#if supported}
			<form id="passkey" onsubmit={add}>
				<Field.Field>
					<Field.FieldLabel for="passkey-name">{m.passkeys_name_label()}</Field.FieldLabel>
					<Input
						id="passkey-name"
						maxlength={60}
						placeholder={m.passkeys_name_placeholder()}
						bind:value={name}
					/>
				</Field.Field>
			</form>
			<Button type="submit" form="passkey" class="self-start" disabled={pending}>
				{#if pending}<Spinner data-icon="inline-start" />{/if}
				{m.passkeys_add()}
			</Button>
		{:else}
			<p class="text-sm text-muted-foreground">{m.passkeys_unsupported()}</p>
		{/if}
	</Card.Content>
</Card.Root>
