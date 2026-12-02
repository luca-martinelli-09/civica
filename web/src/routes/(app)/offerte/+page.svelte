<script lang="ts">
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
	import OfferDialog from './offer-dialog.svelte';
	import { offerStatus } from './status.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	let open = $state(false);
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

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.offers_title()}</h1>
		<p class="max-w-2xl text-muted-foreground">{m.offers_description()}</p>
	</div>
	<div class="flex flex-wrap items-center gap-2">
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
			onclick={() => (open = true)}
			disabled={data.types.length === 0 || data.units.length === 0}
		>
			<PlusIcon data-icon="inline-start" />
			{m.offers_new()}
		</Button>
	</div>
</header>

{#if data.offers.length === 0}
	<Empty.Root>
		<Empty.Header>
			<Empty.Title>{m.offers_empty()}</Empty.Title>
		</Empty.Header>
	</Empty.Root>
{:else}
	<Card.Root class="py-0">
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
								class="font-medium hover:underline"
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
{/if}

<OfferDialog bind:open types={data.types} units={data.units} seasons={data.seasons} />
