<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import PriceListDialog from './price-list-dialog.svelte';
	import type { PageProps } from './$types';

	/** I tariffari degli spazi: più tariffe a scelta per chi prenota, come i biglietti di un museo. */
	let { data }: PageProps = $props();

	let open = $state(false);
	let editing = $state<Schemas['PriceList'] | null>(null);
	let error = $state<string | null>(null);

	function edit(l: Schemas['PriceList'] | null) {
		editing = l;
		open = true;
	}
	async function remove(l: Schemas['PriceList']) {
		if (!confirm(m.price_list_remove_confirm({ name: l.name }))) return;
		error = null;
		try {
			await api(`/price-lists/${l.id}`, { method: 'DELETE' });
			await invalidateAll();
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		}
	}
	const who = (c: unknown) => {
		const x = c as { field?: string; value?: unknown } | null;
		if (!x) return null;
		if (x.field === 'person.is_member') return m.price_list_who_members();
		if (x.field === 'person.standing_groups')
			return data.groups.find((g) => g.code === x.value)?.name ?? String(x.value);
		if (x.field === 'person.enrolled_offers')
			return data.offers.find((o) => o.code === x.value)?.name ?? String(x.value);
		return m.price_list_who_other();
	};
</script>

<svelte:head><title>{m.price_list_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.price_list_title()}</h1>
		<p class="max-w-2xl text-muted-foreground">{m.price_list_description()}</p>
	</div>
	<Button onclick={() => edit(null)}>
		<PlusIcon data-icon="inline-start" />
		{m.price_list_new()}
	</Button>
</header>

{#if error}<ErrorAlert message={error} />{/if}
{#if data.lists.length === 0}
	<Card.Root class="max-w-5xl">
		<Card.Content><p class="text-sm text-muted-foreground">{m.price_list_none()}</p></Card.Content>
	</Card.Root>
{:else}
	<div class="grid max-w-5xl gap-4 md:grid-cols-2">
		{#each data.lists as l (l.id)}
			<Card.Root>
				<Card.Header>
					<Card.Title><h2>{l.name}</h2></Card.Title>
					<Card.Description>{m.price_list_used({ count: l.spaces })}</Card.Description>
				</Card.Header>
				<Card.Content>
					<ul class="flex flex-col divide-y text-sm">
						{#each l.items as i (i.code)}
							<li class="flex flex-wrap items-center gap-2 py-1.5">
								<span class="flex-1">
									{i.label}{i.capacity
										? ` · ${m.price_list_capacity_n({ count: i.capacity })}`
										: ''}
								</span>
								{#if who(i.condition)}<Badge variant="outline">{who(i.condition)}</Badge>{/if}
								<span class="tabular-nums">{money(i.amount_cents)}</span>
							</li>
						{/each}
					</ul>
				</Card.Content>
				<Card.Footer class="flex gap-2">
					<Button variant="outline" size="sm" onclick={() => edit(l)}>{m.edit()}</Button>
					<Button variant="ghost" size="sm" disabled={l.spaces > 0} onclick={() => remove(l)}>
						{m.widget_remove()}
					</Button>
				</Card.Footer>
			</Card.Root>
		{/each}
	</div>
{/if}

<PriceListDialog bind:open list={editing} groups={data.groups} offers={data.offers} />
