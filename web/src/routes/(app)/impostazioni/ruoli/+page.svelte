<script lang="ts">
	import { api } from '#lib/api.js';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { reachLabel } from '#lib/permissions.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	type R = PageProps['data']['roles']['roles'][number];
	const href = (id: string) => resolve('/(app)/impostazioni/ruoli/[id]', { id });
	const columns: Column<R>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.roles_col_reach(), cell: reachCell },
		{ label: m.roles_permissions(), cell: permsCell, from: 'lg' },
		{ label: m.roles_col_holders(), cell: holdersCell, right: true }
	];
</script>

{#snippet nameCell(r: R)}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
	<a class="font-medium hover:text-primary" href={href(r.id)}>{r.name}</a>
{/snippet}
{#snippet reachCell(r: R)}
	<Badge variant={r.reach === 'all' ? 'secondary' : 'outline'}>
		{reachLabel[r.reach]?.() ?? r.reach}
	</Badge>
{/snippet}
{#snippet permsCell(r: R)}
	{r.is_system
		? m.roles_all_permissions()
		: r.permissions.length > 0
			? m.role_permissions_count({ count: r.permissions.length })
			: m.roles_no_permissions()}
{/snippet}
{#snippet holdersCell(r: R)}{m.roles_holders({ count: r.holders })}{/snippet}
{#snippet menu(r: R)}
	<RowMenu
		name={r.name}
		actions={[{ label: r.is_system ? m.ledger_open() : m.edit(), href: href(r.id) }]}
		remove={r.is_system ? undefined : { run: () => api(`/roles/${r.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}

<svelte:head>
	<title>{m.nav_roles()} · {data.site.name}</title>
</svelte:head>

<PageHeader title={m.nav_roles()} description={m.roles_description()}>
	<Button href={resolve('/(app)/impostazioni/ruoli/[id]', { id: 'nuovo' })}>
		<PlusIcon data-icon="inline-start" />
		{m.roles_new()}
	</Button>
</PageHeader>

<DataTable
	rows={data.roles.roles}
	key={(r) => r.id}
	name={(r) => r.name}
	label={m.nav_roles()}
	{columns}
	{menu}
/>
