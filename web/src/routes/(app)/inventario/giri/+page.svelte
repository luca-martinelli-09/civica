<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** I giri di inventario: un armadio alla volta, col telefono. */
	let { data }: PageProps = $props();
	let open = $state(false);
	let location = $state('');
	let editing = $state<Schemas['Session'] | null>(null);
	const start = async () => {
		if (editing) {
			await api(`/inventory-sessions/${editing.id}`, {
				method: 'PUT',
				body: { location, note: editing.note ?? null } satisfies Schemas['SessionInput']
			});
			return;
		}
		const { id } = await api<Schemas['Saved']>('/inventory-sessions', {
			method: 'POST',
			body: { location, note: null } satisfies Schemas['SessionInput']
		});
		await goto(resolve('/(app)/inventario/giri/[id]', { id }));
	};
	const columns: Column<Schemas['Session']>[] = [
		{
			label: m.inventory_location(),
			cell: where,
			primary: true,
			sort: 'luogo',
			value: (s) => s.location
		},
		{
			label: m.loan_requests_col_date(),
			cell: startedAt,
			sort: 'data',
			value: (s) => s.started_at
		},
		{ label: m.stocktake_title(), cell: checked, noMobile: true },
		{
			label: m.inventory_status(),
			cell: state,
			end: true,
			sort: 'stato',
			value: (s) => (s.closed_at ? 1 : 0)
		}
	];
</script>

<svelte:head><title>{m.stocktake_title()} · {data.site.name}</title></svelte:head>

<PageHeader
	title={m.stocktake_title()}
	description={m.stocktake_description()}
	crumbs={[{ label: m.inventory_title(), href: resolve('/(app)/inventario') }]}
>
	<Button onclick={() => ((editing = null), (location = data.locations[0] ?? ''), (open = true))}>
		<PlusIcon data-icon="inline-start" />
		{m.stocktake_start()}
	</Button>
</PageHeader>

<DataTable
	rows={data.sessions}
	key={(s) => s.id}
	name={(s) => s.location}
	label={m.stocktake_title()}
	{columns}
	menu={rowMenu}
	empty={{ title: m.stocktake_none() }}
/>

{#snippet where(s: Schemas['Session'])}<span class="font-medium">{s.location}</span>{/snippet}
{#snippet startedAt(s: Schemas['Session'])}{dateTime(s.started_at)}{/snippet}
{#snippet checked(s: Schemas['Session'])}{m.stocktake_checked({ count: s.checked })}{/snippet}
{#snippet state(s: Schemas['Session'])}
	<Badge variant={s.closed_at ? 'outline' : 'secondary'}>
		{s.closed_at ? m.stocktake_closed() : m.stocktake_open()}
	</Badge>
{/snippet}
{#snippet rowMenu(s: Schemas['Session'])}
	<RowMenu
		name={s.location}
		actions={[
			{ label: m.row_open(), href: resolve('/(app)/inventario/giri/[id]', { id: s.id }) },
			...(s.closed_at
				? []
				: [
						{
							label: m.edit(),
							onselect: () => ((editing = s), (location = s.location), (open = true))
						}
					])
		]}
		remove={s.closed_at
			? undefined
			: { run: () => api(`/inventory-sessions/${s.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}

<FormDialog bind:open title={editing ? m.stocktake_edit() : m.stocktake_start()} onsubmit={start}>
	<Field.Field>
		<Field.FieldLabel for="st-loc">{m.inventory_location()}</Field.FieldLabel>
		<Input id="st-loc" list="st-locations" required bind:value={location} />
		<datalist id="st-locations">
			{#each data.locations as l (l)}<option value={l}></option>{/each}
		</datalist>
	</Field.Field>
</FormDialog>
