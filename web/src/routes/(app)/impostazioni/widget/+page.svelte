<script lang="ts">
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { embedCode } from '#lib/widget.js';
	import WidgetCard from './widget-card.svelte';
	import type { PageProps } from './$types';

	/** I widget per i siti dell'ente, come in pretix: uno per spazio, evento, tag o elenco, con lo stile. */
	let { data }: PageProps = $props();

	let shown = $state<Schemas['Widget'] | null>(null);
	const kinds: Record<string, () => string> = {
		activities: m.widget_kind_activities,
		spaces: m.widget_kind_spaces
	};
	const targetName = (w: Schemas['Widget']) =>
		!w.target
			? m.widget_target_all()
			: w.target.startsWith('#')
				? w.target
				: (data.spaces.find((x) => x.code === w.target)?.name ?? w.target);

	async function remove(w: Schemas['Widget']) {
		await api(`/widgets/${w.id}`, { method: 'DELETE' });
		if (shown?.id === w.id) shown = null;
	}

	type W = Schemas['Widget'];
	const columns: Column<W>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.widget_kind(), cell: kindCell },
		{ label: m.widget_target(), cell: targetCell }
	];
</script>

{#snippet nameCell(w: W)}
	<span class="flex items-center gap-2">
		<span class="size-3 shrink-0 rounded-full border" style:background-color={w.style.primary}
		></span>
		<span class="font-medium">{w.name}</span>
	</span>
{/snippet}
{#snippet kindCell(w: W)}{kinds[w.kind]?.() ?? w.kind}{/snippet}
{#snippet targetCell(w: W)}{targetName(w)}{/snippet}
{#snippet menu(w: W)}
	<RowMenu
		name={w.name}
		actions={[
			{ label: m.widgets_snippet(), onselect: () => (shown = w) },
			{ label: m.edit(), href: resolve('/(app)/impostazioni/widget/[id]', { id: w.id }) }
		]}
		remove={{
			run: () => remove(w),
			label: m.widget_remove(),
			hint: m.widget_remove_confirm({ name: w.name })
		}}
	/>
{/snippet}

<svelte:head><title>{m.widget_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.widget_title()} description={m.widget_description()}>
	<Button href={resolve('/(app)/impostazioni/widget/[id]', { id: 'nuovo' })}>
		<PlusIcon data-icon="inline-start" />
		{m.widget_new()}
	</Button>
</PageHeader>

<DataTable
	rows={data.widgets}
	key={(w) => w.id}
	name={(w) => w.name}
	label={m.widget_title()}
	{columns}
	{menu}
	empty={{ title: m.widget_none() }}
/>

{#if shown}
	<Card.Root>
		<Card.Content>
			<Field.Field>
				<Field.FieldLabel for="widget-code-snippet">
					{m.widget_snippet_of({ name: shown.name })}
				</Field.FieldLabel>
				<Textarea
					id="widget-code-snippet"
					rows={3}
					readonly
					class="font-mono text-xs"
					value={embedCode(`/widget/w/${shown.code}`, shown.name)}
				/>
				<Field.FieldDescription>{m.widget_snippet_hint()}</Field.FieldDescription>
			</Field.Field>
		</Card.Content>
	</Card.Root>
{/if}

<WidgetCard origins={data.origins} />
