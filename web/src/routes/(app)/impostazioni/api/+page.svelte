<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { invalidateAll } from '$app/navigation';
	import ExternalLinkIcon from '@lucide/svelte/icons/external-link';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Chiavi dell'API pubblica per le integrazioni esterne. */
	let { data }: PageProps = $props();

	let error = $state<string | null>(null);
	let token = $state<string | null>(null);
	const when = (d: string) =>
		new Date(d).toLocaleString(getLocale(), { dateStyle: 'medium', timeStyle: 'short' });
	const scopes: [string, () => string][] = [
		['enrollments.read', m.apikey_scope_enrollments],
		['offers.read', m.apikey_scope_offers]
	];
	const scopeLabel = (s: string) => scopes.find(([k]) => k === s)?.[1]() ?? s;

	let open = $state(false);
	let form = $state({ name: '', scopes: ['enrollments.read'] as string[] });
	async function create() {
		const created = await api<Schemas['CreatedApiKey']>('/api-keys', {
			method: 'POST',
			body: { name: form.name, scopes: form.scopes } satisfies Schemas['ApiKeyInput']
		});
		token = created.token;
	}
	async function revoke(id: string) {
		error = null;
		try {
			await api(`/api-keys/${id}/revoke`, { method: 'POST' });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	type K = Schemas['ApiKey'];
	const columns: Column<K>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.apikey_col_key(), cell: prefixCell, from: 'lg' },
		{ label: m.apikey_col_used(), cell: usedCell, from: 'lg' },
		{ label: m.apikey_col_scopes(), cell: scopesCell },
		{ label: m.set_col_status(), cell: statusCell, end: true, has: (k) => !!k.revoked_at }
	];
</script>

{#snippet nameCell(k: K)}<span class="font-medium">{k.name}</span>{/snippet}
{#snippet prefixCell(k: K)}<span class="font-mono text-xs">{k.prefix}…</span>{/snippet}
{#snippet usedCell(k: K)}
	{k.last_used_at ? when(k.last_used_at) : m.apikey_never_used()}
{/snippet}
{#snippet scopesCell(k: K)}
	<span class="flex flex-wrap gap-1">
		{#each k.scopes as s (s)}<Badge variant="outline">{scopeLabel(s)}</Badge>{/each}
	</span>
{/snippet}
{#snippet statusCell(k: K)}
	{#if k.revoked_at}<Badge variant="destructive">{m.apikey_revoked()}</Badge>{:else}—{/if}
{/snippet}
{#snippet menu(k: K)}
	{#if !k.revoked_at}
		<RowMenu name={k.name} actions={[{ label: m.apikey_revoke(), onselect: () => revoke(k.id) }]} />
	{/if}
{/snippet}

<svelte:head><title>{m.apikey_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.apikey_title()} description={m.apikey_description()}>
	<Button variant="outline" href="/api/docs" target="_blank">
		<ExternalLinkIcon data-icon="inline-start" />
		{m.apikey_docs()}
	</Button>
	<Button onclick={() => ((form = { name: '', scopes: ['enrollments.read'] }), (open = true))}>
		<PlusIcon data-icon="inline-start" />
		{m.apikey_new()}
	</Button>
</PageHeader>

{#if error}<ErrorAlert message={error} />{/if}
{#if token}
	<Alert.Root>
		<Alert.Title>{m.apikey_token_title()}</Alert.Title>
		<Alert.Description>
			<p>{m.apikey_token_hint()}</p>
			<code class="mt-1 block font-mono text-xs break-all">{token}</code>
			<code class="mt-2 block font-mono text-xs break-all text-muted-foreground"
				>curl -H "Authorization: Bearer {token.slice(0, 12)}…" {location.origin}/api/v1/enrollments</code
			>
		</Alert.Description>
	</Alert.Root>
{/if}

{#if data.keys.length === 0}
	<p class="text-sm text-muted-foreground">{m.apikey_none()}</p>
{:else}
	<DataTable
		rows={data.keys}
		key={(k) => k.id}
		name={(k) => k.name}
		label={m.apikey_title()}
		{columns}
		{menu}
		muted={(k) => !!k.revoked_at}
	/>
{/if}

<FormDialog bind:open title={m.apikey_new()} description={m.apikey_new_hint()} onsubmit={create}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="ak-name">{m.apikey_name()}</Field.FieldLabel>
			<Input id="ak-name" required bind:value={form.name} />
		</Field.Field>
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.apikey_scopes()}</Field.FieldLegend>
			{#each scopes as [code, label] (code)}
				<label class="flex min-h-11 items-center gap-3 text-sm">
					<Checkbox
						checked={form.scopes.includes(code)}
						onCheckedChange={(on) =>
							(form.scopes = on ? [...form.scopes, code] : form.scopes.filter((s) => s !== code))}
					/>
					{label()}
				</label>
			{/each}
		</Field.FieldSet>
	</Field.FieldGroup>
</FormDialog>
