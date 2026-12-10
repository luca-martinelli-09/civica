<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const unitName = (id: string) => data.units.find((u) => u.id === id)?.name ?? '';
</script>

<svelte:head><title>{m.groups_title()} · {m.app_name()}</title></svelte:head>

<PageHeader
	title={m.groups_title()}
	count={data.groups.length}
	description={m.groups_description()}
>
	<Button size="sm" href={resolve('/(app)/gruppi/nuovo')} disabled={data.units.length === 0}>
		<PlusIcon data-icon="inline-start" />
		{m.groups_new()}
	</Button>
</PageHeader>

{#if data.groups.length === 0}
	<Empty.Root>
		<Empty.Header><Empty.Title>{m.groups_empty()}</Empty.Title></Empty.Header>
		{#if data.units.length > 0}
			<Empty.Content>
				<Button size="sm" href={resolve('/(app)/gruppi/nuovo')}>
					<PlusIcon data-icon="inline-start" />
					{m.groups_new()}
				</Button>
			</Empty.Content>
		{/if}
	</Empty.Root>
{:else}
	<Card.Root class="py-0">
		<Table.Root>
			<Table.Header>
				<Table.Row>
					<Table.Head>{m.org_name()}</Table.Head>
					<Table.Head>{m.offers_unit()}</Table.Head>
					<Table.Head>{m.groups_members()}</Table.Head>
				</Table.Row>
			</Table.Header>
			<Table.Body>
				{#each data.groups as g (g.id)}
					<Table.Row class={!g.active ? 'opacity-60' : undefined}>
						<Table.Cell>
							<a
								class="font-semibold underline-offset-4 hover:underline"
								href={resolve('/(app)/gruppi/[id]', { id: g.id })}>{g.name}</a
							>
						</Table.Cell>
						<Table.Cell>{unitName(g.section_id)}</Table.Cell>
						<Table.Cell class="tabular-nums">{g.members}</Table.Cell>
					</Table.Row>
				{/each}
			</Table.Body>
		</Table.Root>
	</Card.Root>
{/if}
