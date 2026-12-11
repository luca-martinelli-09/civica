<script lang="ts">
	import CardList from '#lib/components/app/card-list.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { offerStatus } from './status.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	// con più stagioni l'elenco parte da quella aperta più recente; le offerte senza stagione restano
	// svelte-ignore state_referenced_locally
	let season = $state(data.seasons.find((s) => s.status === 'open')?.id ?? '');
	const offers = $derived(
		season ? data.offers.filter((o) => o.season_id === season || !o.season_id) : data.offers
	);
	const date = (iso: string | null | undefined) =>
		iso ? new Date(iso).toLocaleDateString(getLocale()) : '';
</script>

<svelte:head><title>{m.offers_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.offers_title()} count={offers.length} description={m.offers_description()}>
	{#if data.seasons.length > 1}
		<Choice
			id="offers-season"
			aria-label={m.offers_season()}
			items={[
				{ value: '', label: m.offers_season_all() },
				...data.seasons.map((s) => ({ value: s.id, label: s.code }))
			]}
			bind:value={season}
		/>
	{/if}
	<Button
		size="sm"
		href={resolve('/(app)/offerte/nuova')}
		disabled={data.types.length === 0 || data.units.length === 0}
	>
		<PlusIcon data-icon="inline-start" />
		{m.offers_new()}
	</Button>
</PageHeader>

{#if data.offers.length === 0}
	<Empty.Root>
		<Empty.Header>
			<Empty.Title>{m.offers_empty()}</Empty.Title>
		</Empty.Header>
		{#if data.types.length > 0 && data.units.length > 0}
			<Empty.Content>
				<Button size="sm" href={resolve('/(app)/offerte/nuova')}>
					<PlusIcon data-icon="inline-start" />
					{m.offers_new()}
				</Button>
			</Empty.Content>
		{/if}
	</Empty.Root>
{:else}
	<Card.Root class="hidden py-0 md:block">
		<Table.Root>
			<Table.Header>
				<Table.Row>
					<Table.Head>{m.org_name()}</Table.Head>
					<Table.Head>{m.offers_type()}</Table.Head>
					<Table.Head>{m.offers_status()}</Table.Head>
					<Table.Head>{m.offers_capacity()}</Table.Head>
					<Table.Head>{m.offers_starts()}</Table.Head>
				</Table.Row>
			</Table.Header>
			<Table.Body>
				{#each offers as o (o.id)}
					<Table.Row>
						<Table.Cell>
							<a
								class="font-semibold underline-offset-4 hover:underline"
								href={resolve('/(app)/offerte/[id]', { id: o.id })}
							>
								{o.name}
							</a>
						</Table.Cell>
						<Table.Cell>{o.type_name ?? ''}</Table.Cell>
						<Table.Cell>
							<Badge variant={o.status === 'published' ? 'secondary' : 'outline'}>
								{offerStatus[o.status]?.() ?? o.status}
							</Badge>
						</Table.Cell>
						<Table.Cell>
							{o.capacity
								? m.offers_taken_of({ taken: o.taken, capacity: o.capacity })
								: m.offers_taken({ taken: o.taken })}
							{#if o.waitlisted > 0}
								<span class="text-xs text-muted-foreground">
									· {m.offers_waitlisted({ count: o.waitlisted })}
								</span>
							{/if}
						</Table.Cell>
						<Table.Cell>{date(o.starts_on)}</Table.Cell>
					</Table.Row>
				{/each}
			</Table.Body>
		</Table.Root>
	</Card.Root>
	<CardList items={offers} key={(o) => o.id} label={m.nav_offers()}>
		{#snippet item(o)}
			<div class="flex min-w-0 flex-1 flex-col gap-1">
				<span class="flex items-start gap-2">
					<a
						class="min-w-0 flex-1 font-semibold underline-offset-4 hover:underline"
						href={resolve('/(app)/offerte/[id]', { id: o.id })}>{o.name}</a
					>
					<Badge variant={o.status === 'published' ? 'secondary' : 'outline'}>
						{offerStatus[o.status]?.() ?? o.status}
					</Badge>
				</span>
				<span class="text-muted-foreground">
					{[o.type_name, o.starts_on ? date(o.starts_on) : null].filter(Boolean).join(' · ')}
				</span>
				<span>
					{o.capacity
						? m.offers_taken_of({ taken: o.taken, capacity: o.capacity })
						: m.offers_taken({ taken: o.taken })}
					{#if o.waitlisted > 0}
						<span class="text-muted-foreground">
							· {m.offers_waitlisted({ count: o.waitlisted })}</span
						>
					{/if}
				</span>
			</div>
		{/snippet}
	</CardList>
{/if}
