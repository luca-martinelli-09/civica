<script lang="ts">
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { api, type Schemas } from '#lib/api.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { areaLabel, levelLabel, type Level } from '#lib/oauth-areas.js';

	let { apps }: { apps: Schemas['ConnectedApp'][] } = $props();

	const revoke = (id: string) => api(`/oauth/grants/${id}`, { method: 'DELETE' });

	const columns: Column<Schemas['ConnectedApp']>[] = [
		{ label: m.connected_apps_col_name(), cell: nameCell, primary: true },
		{ label: m.connected_apps_col_scope(), cell: scopeCell },
		{ label: m.passkeys_col_created(), cell: createdCell, from: 'lg' },
		{ label: m.passkeys_col_used(), cell: usedCell, from: 'lg', has: (a) => !!a.last_used_at }
	];
</script>

{#snippet nameCell(a: Schemas['ConnectedApp'])}<span class="font-medium">{a.client_name}</span
	>{/snippet}
{#snippet scopeCell(a: Schemas['ConnectedApp'])}
	{@const given = Object.entries(a.levels).filter(([, l]) => l !== 'none')}
	{@const same = new Set(Object.values(a.levels))}
	{#if given.length === 0}
		{m.connected_apps_none()}
	{:else if same.size === 1}
		{a.scope === 'write' ? m.connected_apps_scope_write() : m.connected_apps_scope_read()}
	{:else}
		<span class="flex flex-wrap gap-1">
			{#each given as [area, level] (area)}
				<Badge variant="outline">{areaLabel(area)}: {levelLabel(level as Level)}</Badge>
			{/each}
		</span>
	{/if}
{/snippet}
{#snippet createdCell(a: Schemas['ConnectedApp'])}{date(a.created_at)}{/snippet}
{#snippet usedCell(a: Schemas['ConnectedApp'])}{a.last_used_at
		? date(a.last_used_at)
		: '—'}{/snippet}
{#snippet menu(a: Schemas['ConnectedApp'])}
	<RowMenu
		name={a.client_name}
		remove={{ run: () => revoke(a.id), label: m.connected_apps_revoke() }}
	/>
{/snippet}

<PageSection bare title={m.connected_apps_title()}>
	{#snippet description()}{m.connected_apps_description()}{/snippet}
	<DataTable
		rows={apps}
		key={(a) => a.id}
		name={(a) => a.client_name}
		label={m.connected_apps_title()}
		{columns}
		{menu}
		empty={{ title: m.connected_apps_empty() }}
	/>
</PageSection>
