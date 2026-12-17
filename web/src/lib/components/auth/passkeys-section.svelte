<script lang="ts">
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { createPasskey, isCancelled, passkeysSupported, type PasskeyBase } from '#lib/passkey.js';

	/** Le proprie passkey, dell'account dell'ente o dell'operatore della console (`base`). */
	let {
		passkeys,
		base,
		description: intro
	}: { passkeys: Schemas['PasskeyInfo'][]; base: PasskeyBase; description: string } = $props();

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
			await createPasskey(base, name);
			name = '';
		});
	}

	const remove = (id: string) => api(`${base}/${id}`, { method: 'DELETE' });

	let renaming = $state(false);
	let renamed = $state({ id: '', name: '' });
	const rename = () =>
		api(`${base}/${renamed.id}`, {
			method: 'PUT',
			body: { name: renamed.name } satisfies Schemas['PasskeyRename']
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
		actions={[
			{
				label: m.passkeys_rename(),
				onselect: () => ((renamed = { id: p.id, name: p.name }), (renaming = true))
			}
		]}
		remove={{ run: () => remove(p.id), label: m.passkeys_remove({ name: p.name }) }}
	/>
{/snippet}

<PageSection bare title={m.passkeys_title()}>
	{#snippet description()}{intro}{/snippet}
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
			<Field.Field class="max-w-sm">
				<Field.FieldLabel for="passkey-name">{m.passkeys_name_label()}</Field.FieldLabel>
				<Input
					id="passkey-name"
					maxlength={60}
					placeholder={m.passkeys_name_placeholder()}
					bind:value={name}
				/>
			</Field.Field>
		</form>
		<Button type="submit" form="passkey" variant="outline" class="self-start" disabled={pending}>
			{#if pending}<Spinner data-icon="inline-start" />{/if}
			{m.passkeys_add()}
		</Button>
	{:else}
		<p class="text-sm text-muted-foreground">{m.passkeys_unsupported()}</p>
	{/if}
</PageSection>

<FormDialog bind:open={renaming} title={m.passkeys_rename()} onsubmit={rename}>
	<Field.Field>
		<Field.FieldLabel for="passkey-rename">{m.passkeys_name_label()}</Field.FieldLabel>
		<Input id="passkey-rename" name="name" required maxlength={60} bind:value={renamed.name} />
	</Field.Field>
</FormDialog>
