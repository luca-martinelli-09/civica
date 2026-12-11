<script lang="ts">
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { api, type Schemas } from '#lib/api.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	let { apps }: { apps: Schemas['ConnectedApp'][] } = $props();

	const revoke = (id: string) => api(`/oauth/grants/${id}`, { method: 'DELETE' });

	const date = (iso: string) =>
		new Date(iso).toLocaleDateString(getLocale(), {
			day: 'numeric',
			month: 'short',
			year: 'numeric'
		});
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
	{a.scope === 'write' ? m.connected_apps_scope_write() : m.connected_apps_scope_read()}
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

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.connected_apps_title()}</h2></Card.Title>
		<Card.Description>{m.connected_apps_description()}</Card.Description>
	</Card.Header>
	<Card.Content class="flex flex-col gap-4">
		{#if apps.length === 0}
			<p class="text-sm text-muted-foreground">{m.connected_apps_empty()}</p>
		{:else}
			<DataTable
				rows={apps}
				key={(a) => a.id}
				name={(a) => a.client_name}
				label={m.connected_apps_title()}
				{columns}
				{menu}
			/>
		{/if}
	</Card.Content>
</Card.Root>
