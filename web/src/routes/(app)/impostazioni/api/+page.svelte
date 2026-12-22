<script lang="ts">
	import { resolve } from '$app/paths';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import ExternalLinkIcon from '@lucide/svelte/icons/external-link';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { date, dateTime as when } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { AREAS, areaLabel, levelLabel } from '#lib/oauth-areas.js';
	import type { PageProps } from './$types';

	/** Chiavi dell'API pubblica per le integrazioni esterne. */
	let { data }: PageProps = $props();

	let ask = $state<Confirmation | null>(null);
	const revoke = (k: Schemas['ApiKey']) =>
		(ask = {
			title: m.apikey_revoke(),
			detail: k.name,
			run: () => api(`/api-keys/${k.id}/revocation`, { method: 'POST' })
		});

	type K = Schemas['ApiKey'];
	const expired = (k: K) => !!k.expires_at && new Date(k.expires_at) <= new Date();
	const columns: Column<K>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.apikey_col_key(), cell: prefixCell, from: 'lg' },
		{ label: m.apikey_col_scopes(), cell: levelsCell },
		{ label: m.apikey_col_expires(), cell: expiresCell },
		{ label: m.apikey_col_ips(), cell: ipsCell, from: 'lg' },
		{ label: m.apikey_col_created(), cell: createdCell, from: 'lg' },
		{ label: m.apikey_col_created_by(), cell: creatorCell, from: 'lg' },
		{ label: m.apikey_col_used(), cell: usedCell, from: 'lg' },
		{
			label: m.set_col_status(),
			cell: statusCell,
			end: true,
			has: (k) => !!k.revoked_at || expired(k)
		}
	];
</script>

{#snippet nameCell(k: K)}
	<span class="flex flex-col">
		<span class="font-medium">{k.name}</span>
		{#if k.description}<span class="text-xs text-muted-foreground">{k.description}</span>{/if}
	</span>
{/snippet}
{#snippet prefixCell(k: K)}<span class="font-mono text-xs">{k.prefix}…</span>{/snippet}
{#snippet levelsCell(k: K)}
	<span class="flex flex-wrap gap-1">
		{#each AREAS.filter((a) => k.levels[a] && k.levels[a] !== 'none') as a (a)}
			<Badge variant={k.levels[a] === 'write' ? 'secondary' : 'outline'}>
				{areaLabel(a)} · {levelLabel(k.levels[a])}
			</Badge>
		{/each}
	</span>
{/snippet}
{#snippet creatorCell(k: K)}{k.created_by ?? '—'}{/snippet}
{#snippet expiresCell(k: K)}{k.expires_at ? date(k.expires_at) : m.apikey_never_expires()}{/snippet}
{#snippet ipsCell(k: K)}
	{#if k.allowed_ips.length}
		<span class="font-mono text-xs">{k.allowed_ips.join(', ')}</span>
	{:else}{m.apikey_any_ip()}{/if}
{/snippet}
{#snippet createdCell(k: K)}{date(k.created_at)}{/snippet}
{#snippet usedCell(k: K)}
	{k.last_used_at ? when(k.last_used_at) : m.apikey_never_used()}
{/snippet}
{#snippet statusCell(k: K)}
	{#if k.revoked_at}<Badge variant="destructive">{m.apikey_revoked()}</Badge>
	{:else if expired(k)}<Badge variant="outline">{m.apikey_expired()}</Badge>
	{:else}—{/if}
{/snippet}
{#snippet menu(k: K)}
	{#if !k.revoked_at}
		<RowMenu name={k.name} actions={[{ label: m.apikey_revoke(), onselect: () => revoke(k) }]} />
	{/if}
{/snippet}

<svelte:head><title>{m.apikey_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.apikey_title()} description={m.apikey_description()}>
	<Button variant="outline" href="/api/docs" target="_blank">
		<ExternalLinkIcon data-icon="inline-start" />
		{m.apikey_docs()}
	</Button>
	<Button href={resolve('/(app)/impostazioni/api/nuova')}>
		<PlusIcon data-icon="inline-start" />
		{m.apikey_new()}
	</Button>
</PageHeader>

<DataTable
	rows={data.keys}
	key={(k) => k.id}
	name={(k) => k.name}
	label={m.apikey_title()}
	{columns}
	{menu}
	muted={(k) => !!k.revoked_at || expired(k)}
	empty={{ title: m.apikey_none() }}
/>

<ConfirmDialog bind:confirmation={ask} />
